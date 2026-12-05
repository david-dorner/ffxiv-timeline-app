//! Where the open timeline is stored, and everything the home screen does with the
//! library.
//!
//! A timeline is either a **library timeline** (`timelines/<id>.fftl` in the app-data
//! folder, auto-saved while it is open) or an **external file** the user opened with
//! Open File… (written only by Save / Save As…; unsaved changes are tracked so they can
//! never be dropped silently). With no timeline open the app shows the home screen, or
//! the setup wizard after New Timeline.
//!
//! This is a child module of `state`, so it works on `AppState`'s private fields.

use std::{collections::HashMap, path::Path, path::PathBuf, sync::Arc};

use gpui::Context;

use ffxiv_timeline_core::{
    domain::types::{JobOrUnset, TimelineFile},
    logic::{home_screen::duplicate_name, number_format::to_locale_time_string},
    persistence::{
        auto_save::AutoSaveStatus,
        import_error_message::{storage_error_message, ExpectedKind},
        library::{
            create_library_timeline, delete_library_timeline, duplicate_library_timeline,
            rename_library_timeline, save_library_index, write_library_timeline, Library,
        },
    },
    util::now_iso,
};

use super::AppState;

/// Where the open timeline is stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocSource {
    /// `timelines/<id>.fftl`; every change is auto-saved.
    Library(String),
    /// A file chosen by the user; written by Save / Save As… only.
    External(PathBuf),
}

/// What the user was about to do when the unsaved-changes question came up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LeaveAction {
    Home,
    NewTimeline,
    OpenFile,
    Exit,
}

/// The document-location part of [`AppState`].
#[derive(Default)]
pub(super) struct DocumentState {
    pub(super) library: Library,
    /// Problems found while loading the library (shown on the home screen).
    pub(super) notices: Vec<String>,
    pub(super) source: Option<DocSource>,
    /// The setup wizard is showing (only while no timeline is open).
    pub(super) wizard_open: bool,
    /// Whether each recent file still exists, as of the last check.
    pub(super) recent_exists: HashMap<String, bool>,
    /// The document of an external file as it was last read or written.
    pub(super) external_saved: Option<Arc<TimelineFile>>,
    pub(super) pending_leave: Option<LeaveAction>,
    /// The lines of the notice about an older file that was upgraded on opening.
    pub(super) upgrade_notice: Option<Vec<String>>,
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

impl AppState {
    // ── reads ─────────────────────────────────────────────────────────────

    pub fn library(&self) -> &Library {
        &self.docs.library
    }

    pub fn library_notices(&self) -> &[String] {
        &self.docs.notices
    }

    pub fn doc_source(&self) -> Option<&DocSource> {
        self.docs.source.as_ref()
    }

    /// The folder that holds the library, when the system has one.
    pub fn app_data_dir(&self) -> Option<&Path> {
        self.app_data_dir.as_deref()
    }

    /// The path of the open external file.
    pub fn external_path(&self) -> Option<PathBuf> {
        match &self.docs.source {
            Some(DocSource::External(path)) => Some(path.clone()),
            _ => None,
        }
    }

    /// The file name of the open external file (with extension).
    pub fn external_file_name(&self) -> Option<String> {
        self.external_path()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
    }

    /// The setup wizard is showing instead of the home screen.
    pub fn wizard_open(&self) -> bool {
        self.docs.wizard_open
    }

    /// An external file is open and the document differs from what the file holds.
    pub fn has_unsaved_changes(&self) -> bool {
        match (
            &self.docs.source,
            self.store.timeline(),
            &self.docs.external_saved,
        ) {
            (Some(DocSource::External(_)), Some(current), Some(saved)) => {
                !Arc::ptr_eq(current, saved)
            }
            _ => false,
        }
    }

    /// The recent file was found missing when the files were last checked.
    pub fn recent_missing(&self, path: &str) -> bool {
        self.docs.recent_exists.get(path) == Some(&false)
    }

    /// The notice shown over the editor after an older file was upgraded on opening.
    pub fn upgrade_notice(&self) -> Option<&[String]> {
        self.docs.upgrade_notice.as_deref()
    }

    /// Shows (or, with `None`, hides) the upgrade notice. It also goes away when the
    /// document is replaced or closed.
    pub fn set_upgrade_notice(&mut self, lines: Option<Vec<String>>, cx: &mut Context<Self>) {
        self.docs.upgrade_notice = lines;
        cx.notify();
    }

    pub fn set_pending_leave(&mut self, action: Option<LeaveAction>) {
        self.docs.pending_leave = action;
    }

    pub fn take_pending_leave(&mut self) -> Option<LeaveAction> {
        self.docs.pending_leave.take()
    }

    // ── load ──────────────────────────────────────────────────────────────

    pub(super) fn load_library_state(&mut self, library: Library, notices: Vec<String>) {
        self.docs.library = library;
        self.docs.notices = notices;
    }

    /// Development aid (`FFXIV_TIMELINE_OPEN`): the file becomes a new library timeline
    /// of the data folder in use, so the original file is never written.
    pub(super) fn open_dev_timeline(&mut self, timeline: TimelineFile, cx: &mut Context<Self>) {
        let mut source = None;
        if let Some(dir) = self.app_data_dir.clone() {
            match create_library_timeline(&dir, &mut self.docs.library, &timeline, &now_iso()) {
                Ok(id) => {
                    source = Some(DocSource::Library(id));
                    self.persist_library();
                }
                Err(e) => eprintln!("FFXIV_TIMELINE_OPEN: could not store the copy: {e}"),
            }
        }
        self.install_document(source, timeline, cx);
    }

    fn persist_library(&self) {
        if let Some(dir) = &self.app_data_dir {
            if let Err(e) = save_library_index(dir, &self.docs.library) {
                eprintln!("Library index save failed: {e}");
            }
        }
    }

    /// Checks (off the UI thread) which recent files still exist.
    pub fn refresh_recent_status(&mut self, cx: &mut Context<Self>) {
        let paths: Vec<String> = self
            .docs
            .library
            .recent_files
            .iter()
            .map(|r| r.path.clone())
            .collect();
        if paths.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let status = cx
                .background_executor()
                .spawn(async move {
                    paths
                        .into_iter()
                        .map(|p| {
                            let exists = Path::new(&p).is_file();
                            (p, exists)
                        })
                        .collect::<HashMap<_, _>>()
                })
                .await;
            this.update(cx, |s, cx| {
                s.docs.recent_exists = status;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // ── opening, creating, closing ────────────────────────────────────────

    /// Replaces the document: the previous one's pending save is written first, the
    /// history restarts and auto-save takes the loaded document as its baseline, so
    /// opening never rewrites a file.
    fn install_document(
        &mut self,
        source: Option<DocSource>,
        timeline: TimelineFile,
        cx: &mut Context<Self>,
    ) {
        self.flush_document_save();
        self.store.load_timeline(timeline);
        self.docs.upgrade_notice = None;
        self.docs.source = source;
        self.docs.wizard_open = false;
        self.save_status = AutoSaveStatus::default();
        self.timeline_save = None;
        self.pending_timeline = None;
        self.history.sync(self.store.timeline());
        self.autosave_active = true;
        self.autosave_baseline = self.store.timeline().cloned();
        self.docs.external_saved = match self.docs.source {
            Some(DocSource::External(_)) => self.store.timeline().cloned(),
            _ => None,
        };
        cx.notify();
    }

    /// Opens a library timeline that was read from its file.
    pub fn open_library_document(
        &mut self,
        id: &str,
        timeline: TimelineFile,
        cx: &mut Context<Self>,
    ) {
        self.docs.library.sync_entry(id, &timeline);
        self.docs.library.mark_opened(id, &now_iso());
        self.persist_library();
        self.install_document(Some(DocSource::Library(id.to_string())), timeline, cx);
    }

    /// Opens an external file that was read from `path`; it joins the recent files.
    pub fn open_external_document(
        &mut self,
        path: PathBuf,
        timeline: TimelineFile,
        cx: &mut Context<Self>,
    ) {
        self.docs
            .library
            .add_recent(&path_text(&path), &timeline.metadata.name, &now_iso());
        self.persist_library();
        self.install_document(Some(DocSource::External(path)), timeline, cx);
        self.refresh_recent_status(cx);
    }

    /// A write of the open external file finished (`snapshot` is what was written).
    pub fn mark_external_saved(
        &mut self,
        snapshot: Arc<TimelineFile>,
        result: &std::io::Result<()>,
        cx: &mut Context<Self>,
    ) {
        self.save_status.record_save_result(result);
        if result.is_ok() {
            if let Some(path) = self.external_path() {
                self.docs.library.add_recent(
                    &path_text(&path),
                    &snapshot.metadata.name,
                    &now_iso(),
                );
                self.persist_library();
            }
            self.docs.external_saved = Some(snapshot);
        }
        cx.notify();
    }

    /// Save As… of an external file finished: the open timeline now belongs to `path`.
    pub fn rebind_external(
        &mut self,
        path: PathBuf,
        snapshot: Arc<TimelineFile>,
        cx: &mut Context<Self>,
    ) {
        self.docs.source = Some(DocSource::External(path));
        self.mark_external_saved(snapshot, &Ok(()), cx);
    }

    /// Back to the home screen (the setup wizard when `wizard`): the open timeline is
    /// saved first, so it is in the library (or in its file) as the user left it.
    fn close_document(&mut self, wizard: bool, cx: &mut Context<Self>) {
        self.flush_document_save();
        self.store.close_timeline();
        self.docs.upgrade_notice = None;
        self.docs.source = None;
        self.docs.external_saved = None;
        self.docs.wizard_open = wizard;
        self.save_status = AutoSaveStatus::default();
        self.after_document_change(cx);
        self.refresh_recent_status(cx);
    }

    /// File > Home / the header Home button.
    pub fn go_home(&mut self, cx: &mut Context<Self>) {
        self.close_document(false, cx);
    }

    /// File > New Timeline… / the home screen's New Timeline: the setup wizard.
    pub fn begin_new_timeline(&mut self, cx: &mut Context<Self>) {
        self.close_document(true, cx);
    }

    /// Leaves the setup wizard for the home screen.
    pub fn leave_wizard(&mut self, cx: &mut Context<Self>) {
        if self.docs.wizard_open && !self.has_timeline() {
            self.docs.wizard_open = false;
            cx.notify();
        }
    }

    /// The wizard's Create: a new timeline, then `set_slot_job` for every roster slot
    /// (each a separate store action, so each is its own history step), stored at
    /// once as a new library timeline so a quick close does not lose the wizard input.
    pub fn create_timeline(&mut self, name: &str, jobs: &[JobOrUnset; 8], cx: &mut Context<Self>) {
        self.flush_document_save();
        self.store.new_timeline(name);
        self.history.sync(self.store.timeline());
        for (i, job) in jobs.iter().enumerate() {
            self.store
                .set_slot_job(i, *job, &self.job_hp_defaults.defaults);
            self.history.sync(self.store.timeline());
        }
        self.docs.wizard_open = false;
        self.docs.upgrade_notice = None;
        self.docs.source = None;
        self.docs.external_saved = None;
        self.save_status = AutoSaveStatus::default();
        self.autosave_active = false;
        self.timeline_save = None;
        self.pending_timeline = None;
        if let (Some(dir), Some(timeline)) =
            (self.app_data_dir.clone(), self.store.timeline().cloned())
        {
            match create_library_timeline(&dir, &mut self.docs.library, &timeline, &now_iso()) {
                Ok(id) => {
                    self.docs.source = Some(DocSource::Library(id));
                    self.persist_library();
                }
                Err(e) => {
                    eprintln!("Initial save failed: {e}");
                    self.save_status.error = Some(e.to_string());
                }
            }
        }
        // Auto-save starts with this document as its baseline.
        self.after_document_change(cx);
    }

    // ── saving ────────────────────────────────────────────────────────────

    /// Writes a pending (debounced) save of the library timeline right away.
    pub(super) fn flush_document_save(&mut self) {
        if self.timeline_save.take().is_none() {
            return;
        }
        self.pending_timeline = None;
        self.write_library_document();
    }

    /// Save for a library timeline: cancels the debounce and writes now.
    pub fn save_library_document_now(&mut self, cx: &mut Context<Self>) {
        self.timeline_save = None;
        self.pending_timeline = None;
        self.write_library_document();
        cx.notify();
    }

    fn write_library_document(&mut self) {
        let (Some(dir), Some(DocSource::Library(id)), Some(timeline)) = (
            self.app_data_dir.clone(),
            self.docs.source.clone(),
            self.store.timeline().cloned(),
        ) else {
            return;
        };
        let result = write_library_timeline(&dir, &id, &timeline);
        if let Err(e) = &result {
            eprintln!("Auto-save failed: {e}");
        }
        self.save_status.record_save_result(&result);
        if result.is_ok() {
            self.sync_library_entry(&id, &timeline);
        }
    }

    /// The library entry follows the saved document (name, jobs, length, times).
    pub(super) fn sync_library_entry(&mut self, id: &str, timeline: &TimelineFile) {
        if self.docs.library.entry(id).is_some() {
            self.docs.library.sync_entry(id, timeline);
            self.persist_library();
        }
    }

    /// The header subtitle: `saved <time>` / `updated <time>` / `save failed — see
    /// console`; for an external file the file name leads and unsaved changes are named.
    pub(super) fn document_label(&self) -> String {
        let when = if self.save_status.error.is_some() {
            "save failed \u{2014} see console".to_string()
        } else if self.has_unsaved_changes() {
            "unsaved changes".to_string()
        } else if let Some(at) = &self.save_status.last_saved_at {
            format!("saved {}", to_locale_time_string(at))
        } else {
            match self.store.timeline() {
                Some(tl) => format!("updated {}", to_locale_time_string(&tl.metadata.updated_at)),
                None => String::new(),
            }
        };
        match self.external_file_name() {
            Some(file) => format!("{file} \u{2014} {when}"),
            None => when,
        }
    }

    // ── library actions of the home screen ────────────────────────────────

    fn data_dir_or_err(&self) -> Result<PathBuf, String> {
        self.app_data_dir
            .clone()
            .ok_or_else(|| "The app has no data folder on this system.".to_string())
    }

    /// Copies a library timeline as `<name> (copy)`.
    pub fn duplicate_library_timeline(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let dir = self.data_dir_or_err()?;
        let name = {
            let names: Vec<&str> = self
                .docs
                .library
                .timelines
                .iter()
                .map(|e| e.name.as_str())
                .collect();
            let source = self
                .docs
                .library
                .entry(id)
                .ok_or("This timeline is no longer in the library.")?;
            duplicate_name(&source.name, &names)
        };
        let copy = duplicate_library_timeline(
            &dir,
            &mut self.docs.library,
            id,
            &name,
            &self.job_hp_defaults.defaults,
            &now_iso(),
        )
        .map_err(|e| storage_error_message(&e, ExpectedKind::Timeline))?;
        self.persist_library();
        cx.notify();
        Ok(copy)
    }

    /// Renames a library timeline that is not open.
    pub fn rename_library_timeline(
        &mut self,
        id: &str,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let dir = self.data_dir_or_err()?;
        rename_library_timeline(
            &dir,
            &mut self.docs.library,
            id,
            name,
            &self.job_hp_defaults.defaults,
            &now_iso(),
        )
        .map_err(|e| storage_error_message(&e, ExpectedKind::Timeline))?;
        self.persist_library();
        cx.notify();
        Ok(())
    }

    /// Deletes a library timeline for good.
    pub fn delete_library_timeline(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let dir = self.data_dir_or_err()?;
        if self.docs.source == Some(DocSource::Library(id.to_string())) {
            return Err("This timeline is open.".to_string());
        }
        delete_library_timeline(&dir, &mut self.docs.library, id).map_err(|e| e.to_string())?;
        self.persist_library();
        cx.notify();
        Ok(())
    }

    /// Takes an external file off the recent list (the file itself is not touched).
    pub fn remove_recent_file(&mut self, path: &str, cx: &mut Context<Self>) {
        if self.docs.library.remove_recent(path) {
            self.persist_library();
            cx.notify();
        }
    }
}
