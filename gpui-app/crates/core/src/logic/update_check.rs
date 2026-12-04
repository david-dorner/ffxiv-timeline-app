//! The pure parts of the start-up update check: the release endpoints, version
//! comparison and parsing of a GitHub release.
//!
//! The latest release is read from the GitHub "latest release" document (the tag is
//! the version, the body is the notes).

use serde::Deserialize;

/// `GET` this for the latest published (non-draft, non-prerelease) release.
pub const LATEST_RELEASE_API_URL: &str =
    "https://api.github.com/repos/rmoskwa/ffxiv-timeline-app/releases/latest";

/// The release page the "Install and restart" button opens.
pub const LATEST_RELEASE_PAGE_URL: &str =
    "https://github.com/rmoskwa/ffxiv-timeline-app/releases/latest";

/// What the update check needs from a GitHub release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// The tag without a leading `v` ("1.3.0").
    pub version: String,
    /// The release notes (may be empty).
    pub body: String,
    /// The release's own page, when the document carries one.
    pub html_url: Option<String>,
}

#[derive(Deserialize)]
struct RawRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
}

/// Parses a GitHub release document. `None` for anything that is not one (no `tag_name`, or a
/// tag with no parsable version).
pub fn parse_release_json(json: &str) -> Option<Release> {
    let raw: RawRelease = serde_json::from_str(json).ok()?;
    let version = raw
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    parse_version(&version)?;
    Some(Release {
        version,
        body: raw.body.unwrap_or_default(),
        html_url: raw.html_url.filter(|u| !u.is_empty()),
    })
}

/// `major.minor.patch` (missing parts are 0). A pre-release suffix (`-rc.1`) or build metadata
/// (`+abc`) is ignored for ordering, except that a pre-release sorts before its release
/// (reported through the second tuple field).
fn parse_version(v: &str) -> Option<([u64; 3], bool)> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let core = v.split('+').next()?;
    let (nums, pre) = match core.split_once('-') {
        Some((n, _)) => (n, true),
        None => (core, false),
    };
    let mut out = [0u64; 3];
    let mut count = 0;
    for part in nums.split('.') {
        if count == 3 {
            return None;
        }
        out[count] = part.parse().ok()?;
        count += 1;
    }
    (count > 0).then_some((out, pre))
}

/// True when `latest` is a strictly newer version than `current`. Unparsable input is "not
/// newer" so a malformed document never raises an Update Notice.
pub fn is_newer(latest: &str, current: &str) -> bool {
    let (Some((l, l_pre)), Some((c, c_pre))) = (parse_version(latest), parse_version(current))
    else {
        return false;
    };
    // Tuple order: numbers first, then a release (false) sorts after its pre-release (true).
    (l, !l_pre) > (c, !c_pre)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_versions_compare_numerically() {
        assert!(is_newer("1.3.0", "1.2.0"));
        assert!(is_newer("v1.2.1", "1.2.0"));
        assert!(is_newer("2.0.0", "1.9.9"));
        assert!(is_newer("1.10.0", "1.9.0"), "numeric, not lexical");
        assert!(!is_newer("1.2.0", "1.2.0"));
        assert!(!is_newer("1.1.9", "1.2.0"));
        assert!(!is_newer("1.2", "1.2.0"));
    }

    #[test]
    fn prerelease_sorts_before_its_release() {
        assert!(is_newer("1.3.0", "1.3.0-rc.1"));
        assert!(!is_newer("1.3.0-rc.1", "1.3.0"));
        assert!(is_newer("1.3.0-rc.1", "1.2.0"));
    }

    #[test]
    fn unparsable_versions_are_never_newer() {
        assert!(!is_newer("nightly", "1.2.0"));
        assert!(!is_newer("1.3.0", "dev"));
        assert!(!is_newer("1.2.3.4", "1.2.0"));
        assert!(!is_newer("", ""));
    }

    #[test]
    fn parses_a_github_release() {
        let r = parse_release_json(
            r#"{"tag_name":"v1.3.0","name":"x","body":"- fixed things","html_url":"https://github.com/o/r/releases/tag/v1.3.0","draft":false}"#,
        )
        .unwrap();
        assert_eq!(r.version, "1.3.0");
        assert_eq!(r.body, "- fixed things");
        assert_eq!(
            r.html_url.as_deref(),
            Some("https://github.com/o/r/releases/tag/v1.3.0")
        );
    }

    #[test]
    fn a_null_or_missing_body_is_empty_notes() {
        let r = parse_release_json(r#"{"tag_name":"1.3.0","body":null}"#).unwrap();
        assert_eq!(r.body, "");
        assert_eq!(r.html_url, None);
        let r = parse_release_json(r#"{"tag_name":"1.3.0"}"#).unwrap();
        assert_eq!(r.body, "");
    }

    #[test]
    fn rejects_documents_that_are_not_releases() {
        assert!(parse_release_json("").is_none());
        assert!(parse_release_json("not json").is_none());
        assert!(parse_release_json(r#"{"message":"Not Found"}"#).is_none());
        assert!(parse_release_json(r#"{"tag_name":"nightly"}"#).is_none());
    }
}
