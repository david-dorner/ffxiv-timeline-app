//! App-global Image Export options. Today just the opt-in auto-hide of
//! mitigation-free rows in an Image Share. A personal authoring preference -- NOT
//! part of any TimelineFile, persisted to its own AppData file
//! (`image-export-options.json`). Mirrors the Share-options store. The image
//! title is fight-specific and stays modal-local, never here.

use crate::js_json::Json;

/// File name in the AppData directory.
pub const IMAGE_EXPORT_OPTIONS_FILE: &str = "image-export-options.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageExportOptions {
    /// default false
    pub auto_hide_empty_rows: bool,
}

pub const DEFAULT_IMAGE_EXPORT_OPTIONS: ImageExportOptions = ImageExportOptions {
    auto_hide_empty_rows: false,
};

impl Default for ImageExportOptions {
    fn default() -> Self {
        DEFAULT_IMAGE_EXPORT_OPTIONS
    }
}

/// One `(key, value)` pair for [`ImageExportOptionsStore::set_option`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageExportOption {
    AutoHideEmptyRows(bool),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImageExportOptionsStore {
    pub options: ImageExportOptions,
}

impl ImageExportOptionsStore {
    /// Set one option.
    pub fn set_option(&mut self, option: ImageExportOption) {
        match option {
            ImageExportOption::AutoHideEmptyRows(v) => self.options.auto_hide_empty_rows = v,
        }
    }

    /// Replace the whole config (load-time hydration).
    pub fn set_all(&mut self, options: ImageExportOptions) {
        self.options = options;
    }
}

/// Forgiving, shape-only parse: unknown keys dropped, a non-boolean
/// `autoHideEmptyRows` coerced to its default. A corrupt or hand-edited file
/// degrades to defaults rather than failing -- Image Export options are a
/// convenience, never load-blocking.
pub fn parse_image_export_options(json: &str) -> ImageExportOptions {
    let d = DEFAULT_IMAGE_EXPORT_OPTIONS;
    let Some(o) = super::parse_object(json) else {
        return d;
    };
    ImageExportOptions {
        auto_hide_empty_rows: super::bool_or(o.get("autoHideEmptyRows"), d.auto_hide_empty_rows),
    }
}

/// Two-space-indented JSON (camelCase keys).
pub fn serialize_image_export_options(options: &ImageExportOptions) -> String {
    Json::obj([(
        "autoHideEmptyRows",
        Json::Bool(options.auto_hide_empty_rows),
    )])
    .to_pretty_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    // ─── Storage ────────────────────────────────────────────────────────────

    #[test]
    fn returns_defaults_for_non_json() {
        assert_eq!(
            parse_image_export_options("not json {"),
            DEFAULT_IMAGE_EXPORT_OPTIONS
        );
    }

    #[test]
    fn returns_defaults_for_a_non_object_json_value() {
        assert_eq!(
            parse_image_export_options("[1,2,3]"),
            DEFAULT_IMAGE_EXPORT_OPTIONS
        );
        assert_eq!(
            parse_image_export_options("42"),
            DEFAULT_IMAGE_EXPORT_OPTIONS
        );
    }

    #[test]
    fn keeps_a_valid_auto_hide_empty_rows_and_drops_unknown_keys() {
        let parsed = parse_image_export_options(r#"{"autoHideEmptyRows": true, "bogus": 5}"#);
        assert!(parsed.auto_hide_empty_rows);
        // Unknown keys cannot survive: the type has no room for them, and the
        // serialized form carries only the known key.
        assert!(!serialize_image_export_options(&parsed).contains("bogus"));
    }

    #[test]
    fn coerces_a_non_boolean_auto_hide_empty_rows_to_its_default() {
        assert_eq!(
            parse_image_export_options(r#"{"autoHideEmptyRows": "yes"}"#),
            DEFAULT_IMAGE_EXPORT_OPTIONS
        );
    }

    #[test]
    fn round_trips_a_fully_specified_config() {
        let cfg = ImageExportOptions {
            auto_hide_empty_rows: true,
        };
        assert_eq!(
            parse_image_export_options(&serialize_image_export_options(&cfg)),
            cfg
        );
        assert_eq!(
            serialize_image_export_options(&cfg),
            "{\n  \"autoHideEmptyRows\": true\n}"
        );
    }

    // ─── Store actions ──────────────────────────────────────────────────────

    #[test]
    fn starts_at_the_defaults() {
        let mut s = ImageExportOptionsStore::default();
        s.set_all(DEFAULT_IMAGE_EXPORT_OPTIONS);
        assert_eq!(s.options, DEFAULT_IMAGE_EXPORT_OPTIONS);
    }

    #[test]
    fn set_option_updates_one_key() {
        // A Rust value has no identity, so the contract is "every mutating call
        // counts as a change" (see the auto-save rules).
        let mut s = ImageExportOptionsStore::default();
        s.set_all(DEFAULT_IMAGE_EXPORT_OPTIONS);
        s.set_option(ImageExportOption::AutoHideEmptyRows(true));
        assert!(s.options.auto_hide_empty_rows);
    }

    #[test]
    fn set_all_replaces_the_whole_config() {
        let next = ImageExportOptions {
            auto_hide_empty_rows: true,
        };
        let mut s = ImageExportOptionsStore::default();
        s.set_all(next);
        assert_eq!(s.options, next);
    }
}
