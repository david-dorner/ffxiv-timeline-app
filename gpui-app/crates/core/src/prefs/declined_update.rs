//! The declined Update Notice version: the one release whose Notice the user
//! dismissed, remembered so each release interrupts at most once (the update
//! stays reachable as the menu-bar button -- the Deferred Update, see
//! CONTEXT.md). Personal config, never part of any timeline file. Persisted to
//! `declined-update-version.json`.

use crate::js_json::Json;

/// File name in the AppData directory.
pub const DECLINED_UPDATE_FILE: &str = "declined-update-version.json";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeclinedUpdate {
    /// `None` = nothing declined.
    pub version: Option<String>,
}

/// Forgiving, shape-only parse: anything but `{ version: string }` degrades to
/// "nothing declined" rather than failing -- worst case the user sees one extra
/// Update Notice.
pub fn parse_declined_update(json: &str) -> DeclinedUpdate {
    let version = super::parse_object(json).and_then(|o| {
        o.get("version")
            .and_then(|v| v.as_str())
            .map(str::to_string)
    });
    DeclinedUpdate { version }
}

/// Two-space-indented JSON (`{"version": null}` when none).
pub fn serialize_declined_update(d: &DeclinedUpdate) -> String {
    Json::obj([(
        "version",
        match &d.version {
            Some(v) => Json::str(v),
            None => Json::Null,
        },
    )])
    .to_pretty_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> DeclinedUpdate {
        DeclinedUpdate { version: None }
    }

    #[test]
    fn returns_no_declined_version_for_non_json() {
        assert_eq!(parse_declined_update("not json {"), none());
    }

    #[test]
    fn returns_no_declined_version_for_a_non_object_json_value() {
        assert_eq!(parse_declined_update("[1,2,3]"), none());
        assert_eq!(parse_declined_update("42"), none());
        assert_eq!(parse_declined_update("\"1.0.2\""), none());
    }

    #[test]
    fn keeps_a_valid_version_and_drops_unknown_keys() {
        let parsed = parse_declined_update(r#"{"version": "1.0.2", "bogus": 5}"#);
        assert_eq!(parsed.version.as_deref(), Some("1.0.2"));
        assert!(!serialize_declined_update(&parsed).contains("bogus"));
    }

    #[test]
    fn coerces_a_non_string_version_to_no_declined_version() {
        assert_eq!(parse_declined_update(r#"{"version": 102}"#), none());
        assert_eq!(parse_declined_update(r#"{"version": null}"#), none());
    }

    #[test]
    fn round_trips_a_declined_version() {
        let cfg = DeclinedUpdate {
            version: Some("1.0.2".to_string()),
        };
        assert_eq!(parse_declined_update(&serialize_declined_update(&cfg)), cfg);
        assert_eq!(
            serialize_declined_update(&cfg),
            "{\n  \"version\": \"1.0.2\"\n}"
        );
    }
}
