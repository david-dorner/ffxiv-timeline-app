//! One app-global preference's AppData-file persistence: a forgiving load, a
//! pretty-printed save, and the AppData mkdir. The per-preference specifics --
//! file name, absent-file fallback, the forgiving parse and the serializer -- are
//! parameters; the load/save/ensure-dir shell, identical across Job HP defaults,
//! Ability colors, Mit lane layout, Share options, Image export options and the
//! declined update version, lives here once.
//!
//! Pure I/O -- the forgiving parse stays a caller-supplied, independently-tested
//! function so storage carries no schema/library knowledge. Never the working
//! timeline: these are personal config, never serialized into a TimelineFile.

use std::io;
use std::path::Path;

use super::storage::{ensure_app_data_dir, read_text_file};

pub struct PersistedPreference<T> {
    /// File name in the AppData directory, e.g. "job-hp-defaults.json".
    pub file: &'static str,
    /// Fresh value used when the file is absent. A factory (not a shared value) so
    /// each load hands back its own object.
    pub fallback: fn() -> T,
    /// Forgiving parse: never fails; a corrupt file degrades to a partial/fallback
    /// value. The only genuinely per-preference behavior.
    pub parse: fn(&str) -> T,
    /// Pretty-printed JSON (two-space indent) for the preference.
    pub serialize: fn(&T) -> String,
}

impl<T> PersistedPreference<T> {
    /// Read the AppData file; an absent or unparseable file yields a fresh
    /// fallback. `Err` only when the file exists but cannot be read.
    pub fn load(&self, app_data_dir: &Path) -> io::Result<T> {
        let path = app_data_dir.join(self.file);
        if !path.exists() {
            return Ok((self.fallback)());
        }
        let text = read_text_file(&path)?;
        Ok((self.parse)(&text))
    }

    /// Pretty-print to the AppData file (creating the folder if missing).
    pub fn save(&self, app_data_dir: &Path, value: &T) -> io::Result<()> {
        ensure_app_data_dir(app_data_dir)?;
        std::fs::write(app_data_dir.join(self.file), (self.serialize)(value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js_json::Json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Debug, PartialEq)]
    struct Pref {
        n: i64,
    }

    fn serialize_pref(p: &Pref) -> String {
        Json::obj([("n", Json::Num(p.n as f64))]).to_pretty_string()
    }

    fn parse_pref(json: &str) -> Pref {
        let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
        Pref {
            n: v["n"].as_i64().unwrap_or(-1),
        }
    }

    #[test]
    fn returns_a_fresh_fallback_when_the_file_is_absent_without_reading() {
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        fn fallback() -> Pref {
            CALLS.fetch_add(1, Ordering::SeqCst);
            Pref { n: 0 }
        }
        fn parse_must_not_run(_: &str) -> Pref {
            Pref { n: -1 }
        }
        let dir = tempfile::tempdir().expect("tempdir");
        let pp = PersistedPreference {
            file: "pref.json",
            fallback,
            parse: parse_must_not_run,
            serialize: serialize_pref,
        };

        let a = pp.load(dir.path()).expect("load");
        let b = pp.load(dir.path()).expect("load");

        assert_eq!(a, Pref { n: 0 });
        assert_eq!(b, Pref { n: 0 });
        // A factory, not a shared value: the fallback ran once per load (and the
        // parse, which would have produced n = -1, never ran).
        assert_eq!(CALLS.load(Ordering::SeqCst), 2);
        // Loading never creates the file or the directory contents.
        assert!(!dir.path().join("pref.json").exists());
    }

    #[test]
    fn parses_the_file_contents_when_the_file_is_present() {
        static PARSED: AtomicUsize = AtomicUsize::new(0);
        fn parse(json: &str) -> Pref {
            assert_eq!(json, r#"{"n":42}"#);
            PARSED.fetch_add(1, Ordering::SeqCst);
            parse_pref(json)
        }
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("pref.json"), r#"{"n":42}"#).expect("write");
        let pp = PersistedPreference {
            file: "pref.json",
            fallback: || Pref { n: 0 },
            parse,
            serialize: serialize_pref,
        };

        assert_eq!(pp.load(dir.path()).expect("load"), Pref { n: 42 });
        assert_eq!(PARSED.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn saves_pretty_printed_json_to_the_named_app_data_file_ensuring_the_dir_first() {
        let root = tempfile::tempdir().expect("tempdir");
        // The AppData folder does not exist yet (fresh machine).
        let dir = root.path().join("app.ffxivtimeline").join("nested");
        let pp = PersistedPreference {
            file: "pref.json",
            fallback: || Pref { n: 0 },
            parse: parse_pref,
            serialize: serialize_pref,
        };

        pp.save(&dir, &Pref { n: 7 }).expect("save");

        let written = std::fs::read_to_string(dir.join("pref.json")).expect("read");
        assert_eq!(written, "{\n  \"n\": 7\n}");
        assert_eq!(pp.load(&dir).expect("load"), Pref { n: 7 });
    }
}
