//! The timeline library: every timeline the user created lives in the app-data
//! folder as `timelines/<id>.fftl` (the same file format Save writes), described by
//! a small index (`library-index.json`: id, name, fight length, roster jobs,
//! created / modified / last-opened times) plus the list of recently opened
//! external files.
//!
//! The `.fftl` files are the source of truth. The index only speeds up the home
//! screen, so a missing or unreadable index is rebuilt by scanning the folder (see
//! [`load_library`]), and an indexed entry whose file is gone is dropped. Every
//! write (timeline files and the index) goes through [`write_atomic`]: the bytes
//! land in a temporary file next to the target, which then replaces it, so a crash
//! or a full disk never leaves a half-written file behind.
//!
//! The single working file of earlier versions is adopted once into the library by
//! [`adopt_working_timeline`].

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

use crate::domain::job_hp::JobHpDefaults;
use crate::domain::types::{Job, JobOrUnset, TimelineFile, MAX_NAME_LEN};
use crate::json::Json;
use crate::util::{new_id, now_iso, trim_whitespace, truncate_utf16};

use super::serialize::{deserialize, deserialize_with_summary, serialize};
use super::storage::{
    ensure_app_data_dir, load_working_timeline, read_text_file, StorageError, TIMELINE_EXTENSION,
    WORKING_FILE,
};
use super::upgrade::UpgradeSummary;

/// Folder (inside the app-data directory) holding one `<id>.fftl` per library timeline.
pub const LIBRARY_DIR: &str = "timelines";
/// The index file in the app-data directory.
pub const LIBRARY_INDEX_FILE: &str = "library-index.json";
/// What the working file of earlier versions is renamed to once it is in the library.
pub const ADOPTED_WORKING_FILE: &str = "working-timeline.adopted.json";
/// What an unreadable working file is renamed to (kept for manual recovery).
pub const UNREADABLE_WORKING_FILE: &str = "working-timeline.unreadable.json";
/// How many external files the recent list keeps.
pub const MAX_RECENT_FILES: usize = 10;

const INDEX_VERSION: f64 = 1.0;

// ─── The index ──────────────────────────────────────────────────────────────

/// One library timeline as the home screen lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryEntry {
    /// File stem of `timelines/<id>.fftl`.
    pub id: String,
    pub name: String,
    pub fight_duration_sec: f64,
    /// The jobs of the roster, in slot order, without the unset slots.
    pub jobs: Vec<Job>,
    pub created_at: String,
    pub updated_at: String,
    pub last_opened_at: String,
}

impl LibraryEntry {
    /// The summary of `timeline`; `last_opened_at` is given by the caller.
    pub fn from_timeline(id: &str, timeline: &TimelineFile, last_opened_at: &str) -> Self {
        Self {
            id: id.to_string(),
            name: timeline.metadata.name.clone(),
            fight_duration_sec: timeline.metadata.fight_duration_sec,
            jobs: timeline
                .roster
                .iter()
                .filter_map(|slot| match slot.job {
                    JobOrUnset::Job(job) => Some(job),
                    JobOrUnset::Unset => None,
                })
                .collect(),
            created_at: timeline.metadata.created_at.clone(),
            updated_at: timeline.metadata.updated_at.clone(),
            last_opened_at: last_opened_at.to_string(),
        }
    }
}

/// An external file the user opened: shown on the home screen until it is removed
/// or pushed out by newer ones.
#[derive(Clone, Debug, PartialEq)]
pub struct RecentFile {
    pub path: String,
    pub name: String,
    pub last_opened_at: String,
}

/// The whole index.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    pub timelines: Vec<LibraryEntry>,
    /// Most recently opened first.
    pub recent_files: Vec<RecentFile>,
}

/// Paths are compared as typed, except on Windows where they ignore case.
fn same_path(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

impl Library {
    pub fn entry(&self, id: &str) -> Option<&LibraryEntry> {
        self.timelines.iter().find(|e| e.id == id)
    }

    /// The timelines, most recently opened first (ties: most recently modified, then id).
    pub fn by_recency(&self) -> Vec<&LibraryEntry> {
        let mut list: Vec<&LibraryEntry> = self.timelines.iter().collect();
        list.sort_by(|a, b| {
            b.last_opened_at
                .cmp(&a.last_opened_at)
                .then_with(|| b.updated_at.cmp(&a.updated_at))
                .then_with(|| a.id.cmp(&b.id))
        });
        list
    }

    /// Adds an entry, replacing any entry with the same id.
    pub fn insert(&mut self, entry: LibraryEntry) {
        self.timelines.retain(|e| e.id != entry.id);
        self.timelines.push(entry);
    }

    /// Refreshes the summary of an entry from its timeline (name, length, jobs,
    /// times); the last-opened time is kept. Adds the entry when it is missing.
    pub fn sync_entry(&mut self, id: &str, timeline: &TimelineFile) {
        let last_opened = self
            .entry(id)
            .map_or_else(now_iso, |e| e.last_opened_at.clone());
        self.insert(LibraryEntry::from_timeline(id, timeline, &last_opened));
    }

    pub fn mark_opened(&mut self, id: &str, at: &str) {
        if let Some(e) = self.timelines.iter_mut().find(|e| e.id == id) {
            e.last_opened_at = at.to_string();
        }
    }

    /// Removes an entry from the index (the file is [`delete_library_timeline`]'s job).
    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.timelines.len();
        self.timelines.retain(|e| e.id != id);
        self.timelines.len() != before
    }

    /// An id that neither the index nor the folder uses yet.
    pub fn allocate_id(&self, app_data_dir: &Path) -> String {
        self.allocate_id_with(app_data_dir, new_id)
    }

    /// [`Library::allocate_id`] with a custom id source (tests force collisions).
    pub fn allocate_id_with(
        &self,
        app_data_dir: &Path,
        mut next: impl FnMut() -> String,
    ) -> String {
        loop {
            let id = next();
            let usable = !id.is_empty()
                && !id.contains(['/', '\\'])
                && self.entry(&id).is_none()
                && !library_timeline_path(app_data_dir, &id).exists();
            if usable {
                return id;
            }
        }
    }

    /// Puts `path` at the front of the recent list (an existing entry for the same
    /// file moves up and takes the new name); the list keeps [`MAX_RECENT_FILES`].
    pub fn add_recent(&mut self, path: &str, name: &str, at: &str) {
        self.recent_files.retain(|r| !same_path(&r.path, path));
        self.recent_files.insert(
            0,
            RecentFile {
                path: path.to_string(),
                name: name.to_string(),
                last_opened_at: at.to_string(),
            },
        );
        self.recent_files.truncate(MAX_RECENT_FILES);
    }

    pub fn remove_recent(&mut self, path: &str) -> bool {
        let before = self.recent_files.len();
        self.recent_files.retain(|r| !same_path(&r.path, path));
        self.recent_files.len() != before
    }
}

// ─── Names ──────────────────────────────────────────────────────────────────

/// A name typed by the user as stored: trimmed and cut to [`MAX_NAME_LEN`]
/// UTF-16 units; `None` when nothing is left.
pub fn clean_timeline_name(raw: &str) -> Option<String> {
    let trimmed = trim_whitespace(raw);
    let cut = trim_whitespace(truncate_utf16(trimmed, MAX_NAME_LEN));
    (!cut.is_empty()).then(|| cut.to_string())
}

// ─── Index (de)serialization ────────────────────────────────────────────────

fn job_codes(jobs: &[Job]) -> Json {
    Json::Arr(jobs.iter().map(|j| Json::str(j.as_str())).collect())
}

/// The index as pretty-printed JSON.
pub fn serialize_library(library: &Library) -> String {
    let timelines = library.timelines.iter().map(|e| {
        Json::obj([
            ("id", Json::str(&e.id)),
            ("name", Json::str(&e.name)),
            ("fight_duration_sec", Json::Num(e.fight_duration_sec)),
            ("jobs", job_codes(&e.jobs)),
            ("created_at", Json::str(&e.created_at)),
            ("updated_at", Json::str(&e.updated_at)),
            ("last_opened_at", Json::str(&e.last_opened_at)),
        ])
    });
    let recents = library.recent_files.iter().map(|r| {
        Json::obj([
            ("path", Json::str(&r.path)),
            ("name", Json::str(&r.name)),
            ("last_opened_at", Json::str(&r.last_opened_at)),
        ])
    });
    Json::obj([
        ("version", Json::Num(INDEX_VERSION)),
        ("timelines", Json::Arr(timelines.collect())),
        ("recent_files", Json::Arr(recents.collect())),
    ])
    .to_pretty_string()
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

/// Parses an index. `None` when the text is not an index at all (not JSON, not an
/// object, no `timelines` array); single malformed entries are skipped, so a
/// partly damaged index keeps what is readable.
pub fn parse_library(json: &str) -> Option<Library> {
    let root: Value = serde_json::from_str(json).ok()?;
    let timelines = root.get("timelines")?.as_array()?;
    let mut library = Library::default();
    for v in timelines {
        let (Some(id), Some(name)) = (text(v, "id"), text(v, "name")) else {
            continue;
        };
        if id.is_empty() || library.entry(id).is_some() {
            continue;
        }
        library.timelines.push(LibraryEntry {
            id: id.to_string(),
            name: name.to_string(),
            fight_duration_sec: v
                .get("fight_duration_sec")
                .and_then(Value::as_f64)
                .filter(|s| s.is_finite())
                .unwrap_or(0.0),
            jobs: v
                .get("jobs")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|j| j.as_str().and_then(Job::parse))
                        .collect()
                })
                .unwrap_or_default(),
            created_at: text(v, "created_at").unwrap_or_default().to_string(),
            updated_at: text(v, "updated_at").unwrap_or_default().to_string(),
            last_opened_at: text(v, "last_opened_at")
                .or_else(|| text(v, "updated_at"))
                .unwrap_or_default()
                .to_string(),
        });
    }
    for v in root
        .get("recent_files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(path) = text(v, "path").filter(|p| !p.is_empty()) else {
            continue;
        };
        if library
            .recent_files
            .iter()
            .any(|r| same_path(&r.path, path))
        {
            continue;
        }
        library.recent_files.push(RecentFile {
            path: path.to_string(),
            name: text(v, "name").unwrap_or_default().to_string(),
            last_opened_at: text(v, "last_opened_at").unwrap_or_default().to_string(),
        });
    }
    library.recent_files.truncate(MAX_RECENT_FILES);
    Some(library)
}

// ─── Atomic file writes ─────────────────────────────────────────────────────

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Writes `contents` to `path` all-or-nothing: the bytes go to a uniquely named
/// temporary file in the same folder, are flushed to disk and then renamed over
/// `path`. On failure the temporary file is removed and `path` keeps its old content.
pub fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut temp_name = path.as_os_str().to_owned();
    temp_name.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let temp = PathBuf::from(temp_name);
    let result = (|| {
        let mut file = fs::File::create(&temp)?;
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

// ─── Files ──────────────────────────────────────────────────────────────────

pub fn library_dir(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(LIBRARY_DIR)
}

pub fn library_timeline_path(app_data_dir: &Path, id: &str) -> PathBuf {
    library_dir(app_data_dir).join(format!("{id}.{TIMELINE_EXTENSION}"))
}

/// Writes the index (creating the app-data folder if needed).
pub fn save_library_index(app_data_dir: &Path, library: &Library) -> io::Result<()> {
    ensure_app_data_dir(app_data_dir)?;
    write_atomic(
        &app_data_dir.join(LIBRARY_INDEX_FILE),
        serialize_library(library).as_bytes(),
    )
}

/// Writes `timelines/<id>.fftl` (creating the folders if needed). Does not touch the index.
pub fn write_library_timeline(
    app_data_dir: &Path,
    id: &str,
    timeline: &TimelineFile,
) -> io::Result<()> {
    fs::create_dir_all(library_dir(app_data_dir))?;
    write_atomic(
        &library_timeline_path(app_data_dir, id),
        serialize(timeline).as_bytes(),
    )
}

/// Reads and validates `timelines/<id>.fftl`.
pub fn read_library_timeline(
    app_data_dir: &Path,
    id: &str,
    defaults: &JobHpDefaults,
) -> Result<TimelineFile, StorageError> {
    read_library_timeline_with_summary(app_data_dir, id, defaults).map(|(timeline, _)| timeline)
}

/// [`read_library_timeline`] that also reports what the upgrade of an older file changed.
pub fn read_library_timeline_with_summary(
    app_data_dir: &Path,
    id: &str,
    defaults: &JobHpDefaults,
) -> Result<(TimelineFile, UpgradeSummary), StorageError> {
    let text = read_text_file(&library_timeline_path(app_data_dir, id))?;
    Ok(deserialize_with_summary(&text, defaults)?)
}

/// Deletes `timelines/<id>.fftl` (a missing file is not an error) and drops the entry.
pub fn delete_library_timeline(
    app_data_dir: &Path,
    library: &mut Library,
    id: &str,
) -> io::Result<()> {
    match fs::remove_file(library_timeline_path(app_data_dir, id)) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    library.remove(id);
    Ok(())
}

/// Stores `timeline` as a new library timeline (fresh id, file written, entry added
/// with `now` as its last-opened time) and returns the id.
pub fn create_library_timeline(
    app_data_dir: &Path,
    library: &mut Library,
    timeline: &TimelineFile,
    now: &str,
) -> io::Result<String> {
    let id = library.allocate_id(app_data_dir);
    write_library_timeline(app_data_dir, &id, timeline)?;
    library.insert(LibraryEntry::from_timeline(&id, timeline, now));
    Ok(id)
}

/// Copies a library timeline under a new name (the copy gets fresh created / modified
/// times and counts as just opened) and returns the new id.
pub fn duplicate_library_timeline(
    app_data_dir: &Path,
    library: &mut Library,
    id: &str,
    new_name: &str,
    defaults: &JobHpDefaults,
    now: &str,
) -> Result<String, StorageError> {
    let mut copy = read_library_timeline(app_data_dir, id, defaults)?;
    copy.metadata.name =
        clean_timeline_name(new_name).unwrap_or_else(|| copy.metadata.name.clone());
    copy.metadata.created_at = now.to_string();
    copy.metadata.updated_at = now.to_string();
    Ok(create_library_timeline(app_data_dir, library, &copy, now)?)
}

/// Renames a library timeline that is not open: the name is rewritten in the file
/// (and its modified time stamped) and refreshed in the index. A blank name is refused
/// with `InvalidInput`.
pub fn rename_library_timeline(
    app_data_dir: &Path,
    library: &mut Library,
    id: &str,
    new_name: &str,
    defaults: &JobHpDefaults,
    now: &str,
) -> Result<(), StorageError> {
    let Some(name) = clean_timeline_name(new_name) else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the name is blank").into());
    };
    let mut timeline = read_library_timeline(app_data_dir, id, defaults)?;
    timeline.metadata.name = name;
    timeline.metadata.updated_at = now.to_string();
    write_library_timeline(app_data_dir, id, &timeline)?;
    library.sync_entry(id, &timeline);
    Ok(())
}

// ─── Loading and recovery ───────────────────────────────────────────────────

/// The result of [`load_library`].
#[derive(Debug, Default)]
pub struct LibraryLoad {
    pub library: Library,
    /// The index existed but could not be used, so it was rebuilt from the folder.
    pub index_rebuilt: bool,
    /// File names in `timelines/` that are not valid timelines (left untouched).
    pub unreadable: Vec<String>,
    /// The loaded library differs from the index on disk: save it.
    pub changed: bool,
}

fn is_timeline_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(TIMELINE_EXTENSION))
}

/// Reads the index, then makes it agree with the folder: entries whose file is gone
/// are dropped, `.fftl` files the index does not know are read and added. A missing
/// index is just an empty one; an unreadable or corrupt index is rebuilt entirely
/// from the folder (the recent-file list is lost with it). Never writes.
pub fn load_library(app_data_dir: &Path, defaults: &JobHpDefaults) -> LibraryLoad {
    let index_path = app_data_dir.join(LIBRARY_INDEX_FILE);
    let mut out = LibraryLoad::default();
    match read_text_file(&index_path) {
        Ok(text) => match parse_library(&text) {
            Some(library) => out.library = library,
            None => out.index_rebuilt = true,
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(_) => out.index_rebuilt = true,
    }
    let known = out.library.timelines.len();
    out.library
        .timelines
        .retain(|e| library_timeline_path(app_data_dir, &e.id).is_file());
    let mut changed = out.library.timelines.len() != known || out.index_rebuilt;

    let files = fs::read_dir(library_dir(app_data_dir))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_timeline_file(p) && p.is_file());
    for path in files {
        let Some(id) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::to_string)
        else {
            continue;
        };
        if out.library.entry(&id).is_some() {
            continue;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match read_text_file(&path)
            .map_err(StorageError::from)
            .and_then(|t| deserialize(&t, defaults).map_err(StorageError::from))
        {
            Ok(tl) => {
                let opened = tl.metadata.updated_at.clone();
                out.library
                    .insert(LibraryEntry::from_timeline(&id, &tl, &opened));
                changed = true;
            }
            Err(_) => out.unreadable.push(name),
        }
    }
    out.unreadable.sort();
    out.changed = changed;
    out
}

// ─── Adoption of the earlier working file ───────────────────────────────────

/// What [`adopt_working_timeline`] found.
#[derive(Debug, PartialEq, Eq)]
pub enum Adoption {
    /// There is no working file (a fresh install, or it was adopted before).
    NoWorkingFile,
    /// The working timeline is now the library timeline with this id.
    Adopted { id: String },
    /// The working file is not a valid timeline; it was kept as
    /// [`UNREADABLE_WORKING_FILE`].
    Unreadable { message: String },
}

/// Renames `from` to `to`, replacing `to`; when that fails the file is removed so
/// it cannot be adopted a second time.
fn retire_file(from: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, to).or_else(|_| fs::remove_file(from))
}

/// Moves the single working timeline of earlier versions into the library, once:
/// the timeline becomes a library entry (file and index written first), then the
/// working file is renamed to [`ADOPTED_WORKING_FILE`], so nothing is lost and the
/// next start finds nothing to adopt. Returns `Err` only for an unreadable (locked)
/// working file or a failed write; the working file is then left in place and the
/// next start retries.
pub fn adopt_working_timeline(
    app_data_dir: &Path,
    library: &mut Library,
    defaults: &JobHpDefaults,
) -> io::Result<Adoption> {
    let working = app_data_dir.join(WORKING_FILE);
    match load_working_timeline(app_data_dir, defaults) {
        Ok(None) => Ok(Adoption::NoWorkingFile),
        Ok(Some(timeline)) => {
            let opened = timeline.metadata.updated_at.clone();
            let id = create_library_timeline(app_data_dir, library, &timeline, &opened)?;
            save_library_index(app_data_dir, library)?;
            retire_file(&working, &app_data_dir.join(ADOPTED_WORKING_FILE))?;
            Ok(Adoption::Adopted { id })
        }
        Err(StorageError::File(e)) => {
            retire_file(&working, &app_data_dir.join(UNREADABLE_WORKING_FILE))?;
            Ok(Adoption::Unreadable {
                message: e.to_string(),
            })
        }
        Err(StorageError::Io(e)) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::{Job, JobOrUnset};
    use crate::persistence::serialize::new_timeline;
    use crate::persistence::storage::save_working_timeline;

    fn temp() -> tempfile::TempDir {
        tempfile::tempdir().expect("tempdir")
    }

    fn no_defaults() -> JobHpDefaults {
        JobHpDefaults::new()
    }

    fn timeline(name: &str, jobs: &[Job]) -> TimelineFile {
        let mut tl = new_timeline(name);
        for (slot, job) in tl.roster.iter_mut().zip(jobs) {
            slot.job = JobOrUnset::Job(*job);
            // What loading fills in for a filled slot, so a read-back compares equal.
            slot.hp = Some(100_000.0);
            slot.hp_manual = Some(false);
        }
        tl
    }

    fn add(dir: &Path, lib: &mut Library, name: &str, opened: &str) -> String {
        create_library_timeline(dir, lib, &timeline(name, &[Job::WAR]), opened).expect("create")
    }

    #[test]
    fn summary_lists_filled_slots_in_order() {
        let tl = timeline("P9S", &[Job::PLD, Job::WHM]);
        let e = LibraryEntry::from_timeline("a", &tl, "t");
        assert_eq!(e.jobs, vec![Job::PLD, Job::WHM]);
        assert_eq!(e.name, "P9S");
        assert_eq!(e.fight_duration_sec, tl.metadata.fight_duration_sec);
        assert_eq!(e.last_opened_at, "t");
    }

    #[test]
    fn index_round_trips() {
        let mut lib = Library::default();
        lib.insert(LibraryEntry::from_timeline(
            "one",
            &timeline("One", &[Job::WAR, Job::SGE]),
            "2026-01-02T00:00:00.000Z",
        ));
        lib.add_recent("C:\\plans\\a.fftl", "A", "2026-01-03T00:00:00.000Z");
        let back = parse_library(&serialize_library(&lib)).expect("parse");
        assert_eq!(back, lib);
    }

    #[test]
    fn parse_rejects_non_indexes_and_skips_bad_entries() {
        assert_eq!(parse_library("{ nope"), None);
        assert_eq!(parse_library("[]"), None);
        assert_eq!(parse_library(r#"{"version":1}"#), None);
        let lib = parse_library(
            r#"{"timelines":[{"id":"a","name":"A","jobs":["WAR","???"]},{"id":5},{"name":"x"},
                {"id":"a","name":"dup"}],
               "recent_files":[{"path":""},{"path":"p","name":"P"},{"path":"p","name":"again"}]}"#,
        )
        .expect("index");
        assert_eq!(lib.timelines.len(), 1);
        assert_eq!(lib.timelines[0].jobs, vec![Job::WAR]);
        assert_eq!(lib.recent_files.len(), 1);
        assert_eq!(lib.recent_files[0].name, "P");
    }

    #[test]
    fn by_recency_sorts_by_last_opened_then_modified() {
        let mut lib = Library::default();
        for (id, opened, updated) in [("a", "2", "1"), ("b", "3", "1"), ("c", "2", "5")] {
            lib.insert(LibraryEntry {
                id: id.into(),
                name: id.into(),
                fight_duration_sec: 600.0,
                jobs: vec![],
                created_at: String::new(),
                updated_at: updated.into(),
                last_opened_at: opened.into(),
            });
        }
        let ids: Vec<&str> = lib.by_recency().iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["b", "c", "a"]);
    }

    #[test]
    fn sync_entry_keeps_last_opened_and_mark_opened_updates_it() {
        let mut lib = Library::default();
        lib.insert(LibraryEntry::from_timeline(
            "a",
            &timeline("Old", &[]),
            "opened",
        ));
        lib.sync_entry("a", &timeline("New", &[Job::DRK]));
        let e = lib.entry("a").expect("entry");
        assert_eq!(
            (e.name.as_str(), e.last_opened_at.as_str()),
            ("New", "opened")
        );
        assert_eq!(e.jobs, vec![Job::DRK]);
        lib.mark_opened("a", "later");
        assert_eq!(lib.entry("a").expect("entry").last_opened_at, "later");
        assert!(lib.remove("a"));
        assert!(!lib.remove("a"));
    }

    #[test]
    fn recent_files_dedupe_move_up_and_cap() {
        let mut lib = Library::default();
        lib.add_recent("p1", "one", "1");
        lib.add_recent("p2", "two", "2");
        lib.add_recent("p1", "uno", "3");
        let paths: Vec<&str> = lib.recent_files.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, ["p1", "p2"]);
        assert_eq!(lib.recent_files[0].name, "uno");
        for i in 0..20 {
            lib.add_recent(&format!("x{i}"), "x", "9");
        }
        assert_eq!(lib.recent_files.len(), MAX_RECENT_FILES);
        assert_eq!(lib.recent_files[0].path, "x19");
        assert!(lib.remove_recent("x19"));
        assert!(!lib.remove_recent("x19"));
    }

    #[test]
    fn names_are_trimmed_and_cut() {
        assert_eq!(clean_timeline_name("  P9S  ").as_deref(), Some("P9S"));
        assert_eq!(clean_timeline_name("   "), None);
        let long = "a".repeat(MAX_NAME_LEN + 20);
        assert_eq!(
            clean_timeline_name(&long).map(|n| n.len()),
            Some(MAX_NAME_LEN)
        );
    }

    #[test]
    fn id_collisions_are_skipped() {
        let dir = temp();
        let mut lib = Library::default();
        let first = add(dir.path(), &mut lib, "A", "1");
        // The source returns the taken id (index) and a taken file name (folder
        // only) before a free one.
        let orphan = "orphan";
        write_library_timeline(dir.path(), orphan, &timeline("O", &[])).expect("write");
        let mut candidates = vec![
            String::new(),
            first.clone(),
            orphan.to_string(),
            "free".to_string(),
        ]
        .into_iter();
        let id = lib.allocate_id_with(dir.path(), || candidates.next().expect("candidate"));
        assert_eq!(id, "free");
        // Real ids never collide with existing ones.
        let second = add(dir.path(), &mut lib, "B", "2");
        assert_ne!(first, second);
    }

    #[test]
    fn fresh_install_loads_empty_and_writes_nothing() {
        let dir = temp();
        let load = load_library(dir.path(), &no_defaults());
        assert_eq!(load.library, Library::default());
        assert!(!load.index_rebuilt && !load.changed && load.unreadable.is_empty());
        assert_eq!(fs::read_dir(dir.path()).expect("ls").count(), 0);
    }

    #[test]
    fn saved_index_loads_back_unchanged() {
        let dir = temp();
        let mut lib = Library::default();
        let id = add(dir.path(), &mut lib, "Kept", "2026-02-01T00:00:00.000Z");
        lib.add_recent("somewhere.fftl", "S", "2026-02-02T00:00:00.000Z");
        save_library_index(dir.path(), &lib).expect("index");
        let load = load_library(dir.path(), &no_defaults());
        assert!(!load.changed && !load.index_rebuilt);
        assert_eq!(load.library, lib);
        assert_eq!(load.library.entry(&id).expect("entry").name, "Kept");
    }

    #[test]
    fn corrupt_index_is_rebuilt_by_scanning_the_folder() {
        let dir = temp();
        let mut lib = Library::default();
        let a = add(dir.path(), &mut lib, "Alpha", "1");
        let b = add(dir.path(), &mut lib, "Beta", "2");
        fs::write(dir.path().join(LIBRARY_INDEX_FILE), "{ truncated").expect("write");
        fs::write(
            library_dir(dir.path()).join("broken.fftl"),
            "{ not a timeline",
        )
        .expect("write");
        fs::write(library_dir(dir.path()).join("notes.txt"), "ignored").expect("write");

        let load = load_library(dir.path(), &no_defaults());
        assert!(load.index_rebuilt && load.changed);
        let mut names: Vec<&str> = load
            .library
            .timelines
            .iter()
            .map(|e| e.name.as_str())
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["Alpha", "Beta"]);
        assert!(load.library.entry(&a).is_some() && load.library.entry(&b).is_some());
        assert_eq!(load.unreadable, ["broken.fftl"]);
        // Nothing was deleted, and loading wrote nothing.
        assert!(library_dir(dir.path()).join("broken.fftl").is_file());
        assert_eq!(
            fs::read_to_string(dir.path().join(LIBRARY_INDEX_FILE)).expect("read"),
            "{ truncated"
        );
    }

    #[test]
    fn missing_index_with_files_is_rescanned() {
        let dir = temp();
        write_library_timeline(dir.path(), "solo", &timeline("Solo", &[Job::WHM])).expect("write");
        let load = load_library(dir.path(), &no_defaults());
        assert!(load.changed && !load.index_rebuilt);
        let e = load.library.entry("solo").expect("entry");
        assert_eq!((e.name.as_str(), e.jobs.clone()), ("Solo", vec![Job::WHM]));
        // The last-opened time starts at the modified time.
        assert_eq!(e.last_opened_at, e.updated_at);
    }

    #[test]
    fn index_is_reconciled_with_the_folder() {
        let dir = temp();
        let mut lib = Library::default();
        let gone = add(dir.path(), &mut lib, "Gone", "1");
        let kept = add(dir.path(), &mut lib, "Kept", "2");
        lib.add_recent("r.fftl", "R", "3");
        save_library_index(dir.path(), &lib).expect("index");
        fs::remove_file(library_timeline_path(dir.path(), &gone)).expect("rm");
        write_library_timeline(dir.path(), "late", &timeline("Late", &[])).expect("write");

        let load = load_library(dir.path(), &no_defaults());
        assert!(load.changed);
        assert!(load.library.entry(&gone).is_none());
        assert!(load.library.entry(&kept).is_some());
        assert!(load.library.entry("late").is_some());
        // Reconciling keeps the recent list.
        assert_eq!(load.library.recent_files.len(), 1);
    }

    #[test]
    fn atomic_write_replaces_content_and_leaves_no_temp_files() {
        let dir = temp();
        let path = dir.path().join("f.json");
        write_atomic(&path, b"one").expect("first");
        write_atomic(&path, b"two").expect("second");
        assert_eq!(fs::read(&path).expect("read"), b"two");
        let names: Vec<String> = fs::read_dir(dir.path())
            .expect("ls")
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["f.json"]);
    }

    #[test]
    fn failed_atomic_write_keeps_the_old_target_and_cleans_up() {
        let dir = temp();
        // A directory at the target makes the final rename fail.
        let target = dir.path().join("taken");
        fs::create_dir(&target).expect("mkdir");
        assert!(write_atomic(&target, b"data").is_err());
        assert!(target.is_dir());
        assert_eq!(fs::read_dir(dir.path()).expect("ls").count(), 1);
        // A missing folder fails without creating anything.
        assert!(write_atomic(&dir.path().join("no").join("f"), b"x").is_err());
    }

    #[test]
    fn library_files_round_trip_and_delete() {
        let dir = temp();
        let mut lib = Library::default();
        let tl = timeline("Round", &[Job::PLD]);
        let id = create_library_timeline(dir.path(), &mut lib, &tl, "now").expect("create");
        assert_eq!(
            read_library_timeline(dir.path(), &id, &no_defaults()).expect("read"),
            tl
        );
        assert_eq!(lib.entry(&id).expect("entry").last_opened_at, "now");
        delete_library_timeline(dir.path(), &mut lib, &id).expect("delete");
        assert!(lib.entry(&id).is_none());
        assert!(!library_timeline_path(dir.path(), &id).exists());
        delete_library_timeline(dir.path(), &mut lib, &id).expect("absent is fine");
        assert!(matches!(
            read_library_timeline(dir.path(), &id, &no_defaults()),
            Err(StorageError::Io(_))
        ));
    }

    #[test]
    fn duplicate_makes_an_independent_copy() {
        let dir = temp();
        let mut lib = Library::default();
        let id = add(dir.path(), &mut lib, "Plan", "1");
        let copy = duplicate_library_timeline(
            dir.path(),
            &mut lib,
            &id,
            "Plan (copy)",
            &no_defaults(),
            "2026-05-05T00:00:00.000Z",
        )
        .expect("duplicate");
        assert_ne!(copy, id);
        let tl = read_library_timeline(dir.path(), &copy, &no_defaults()).expect("read");
        assert_eq!(tl.metadata.name, "Plan (copy)");
        assert_eq!(tl.metadata.created_at, "2026-05-05T00:00:00.000Z");
        let original = read_library_timeline(dir.path(), &id, &no_defaults()).expect("read");
        assert_eq!(original.metadata.name, "Plan");
        assert_eq!(lib.entry(&copy).expect("entry").name, "Plan (copy)");
    }

    #[test]
    fn rename_rewrites_the_file_and_the_entry() {
        let dir = temp();
        let mut lib = Library::default();
        let id = add(dir.path(), &mut lib, "Old", "opened");
        rename_library_timeline(
            dir.path(),
            &mut lib,
            &id,
            "  New name ",
            &no_defaults(),
            "stamp",
        )
        .expect("rename");
        let tl = read_library_timeline(dir.path(), &id, &no_defaults()).expect("read");
        assert_eq!(tl.metadata.name, "New name");
        assert_eq!(tl.metadata.updated_at, "stamp");
        let e = lib.entry(&id).expect("entry");
        assert_eq!(
            (e.name.as_str(), e.last_opened_at.as_str()),
            ("New name", "opened")
        );
        let blank = rename_library_timeline(dir.path(), &mut lib, &id, "  ", &no_defaults(), "x");
        assert!(matches!(blank, Err(StorageError::Io(_))));
        assert_eq!(lib.entry(&id).expect("entry").name, "New name");
    }

    #[test]
    fn the_working_file_is_adopted_once_and_kept() {
        let dir = temp();
        let tl = timeline("Working", &[Job::WAR, Job::SCH]);
        save_working_timeline(dir.path(), &tl).expect("save");
        let mut lib = Library::default();

        let id = match adopt_working_timeline(dir.path(), &mut lib, &no_defaults()).expect("adopt")
        {
            Adoption::Adopted { id } => id,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            read_library_timeline(dir.path(), &id, &no_defaults()).expect("read"),
            tl
        );
        assert_eq!(
            lib.entry(&id).expect("entry").jobs,
            vec![Job::WAR, Job::SCH]
        );
        assert!(!dir.path().join(WORKING_FILE).exists());
        assert!(dir.path().join(ADOPTED_WORKING_FILE).is_file());
        // The index on disk already has it.
        let on_disk = load_library(dir.path(), &no_defaults());
        assert!(on_disk.library.entry(&id).is_some() && !on_disk.changed);
        // A second start finds nothing to adopt.
        assert_eq!(
            adopt_working_timeline(dir.path(), &mut lib, &no_defaults()).expect("again"),
            Adoption::NoWorkingFile
        );
        assert_eq!(lib.timelines.len(), 1);
    }

    #[test]
    fn an_unreadable_working_file_is_kept_aside() {
        let dir = temp();
        fs::write(dir.path().join(WORKING_FILE), "{ broken").expect("write");
        let mut lib = Library::default();
        let r = adopt_working_timeline(dir.path(), &mut lib, &no_defaults()).expect("adopt");
        assert!(matches!(r, Adoption::Unreadable { .. }));
        assert!(lib.timelines.is_empty());
        assert!(!dir.path().join(WORKING_FILE).exists());
        assert_eq!(
            fs::read_to_string(dir.path().join(UNREADABLE_WORKING_FILE)).expect("read"),
            "{ broken"
        );
        assert_eq!(
            adopt_working_timeline(dir.path(), &mut lib, &no_defaults()).expect("again"),
            Adoption::NoWorkingFile
        );
    }

    #[test]
    fn file_names_are_stable() {
        assert_eq!(LIBRARY_DIR, "timelines");
        assert_eq!(LIBRARY_INDEX_FILE, "library-index.json");
        assert_eq!(ADOPTED_WORKING_FILE, "working-timeline.adopted.json");
    }
}
