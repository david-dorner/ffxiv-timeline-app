//! The pure parts of the start-up update check: the release endpoints, the update manifest
//! (`latest.json`, attached to every published release) and version comparison.
//!
//! The manifest carries the version, the release notes and, per platform, the installer URL
//! with its minisign signature (see `update_install` for the verification).

use serde::Deserialize;

/// The update manifest of the latest published release.
pub const UPDATE_MANIFEST_URL: &str =
    "https://github.com/david-dorner/ffxiv-timeline-reborn/releases/latest/download/latest.json";

/// Where the user can download the installer by hand (failure fallback, portable copies).
pub const LATEST_RELEASE_PAGE_URL: &str =
    "https://github.com/david-dorner/ffxiv-timeline-reborn/releases/latest";

/// Only installers hosted by the project repository are downloaded.
pub const UPDATE_DOWNLOAD_PREFIX: &str =
    "https://github.com/david-dorner/ffxiv-timeline-reborn/releases/download/";

/// The platform entry of the manifest this build looks for.
pub const UPDATE_PLATFORM: &str = "windows-x86_64";

/// minisign public key (key id 3205FF86716E6F4E): the second line of the `.pub` file.
pub const UPDATER_PUBLIC_KEY: &str = "RWROb25xhv8FMqFQ3XbSNwgGNJ//FwJXGGPT+tcamcNGNLDTaYBXEzf2";

/// A manifest larger than this is not read.
pub const MAX_MANIFEST_BYTES: usize = 256 * 1024;

/// What the update check needs from the manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// The version without a leading `v` ("1.3.0").
    pub version: String,
    /// The release notes (may be empty).
    pub body: String,
    /// Where the installer is downloaded from.
    pub download_url: String,
    /// The base64 of the installer's `.minisig` file.
    pub signature: String,
}

#[derive(Deserialize)]
struct RawManifest {
    version: String,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    platforms: std::collections::HashMap<String, RawPlatform>,
}

#[derive(Deserialize)]
struct RawPlatform {
    #[serde(default)]
    signature: String,
    #[serde(default)]
    url: String,
}

/// True for an installer URL hosted by the project repository.
pub fn is_release_download_url(url: &str) -> bool {
    url.starts_with(UPDATE_DOWNLOAD_PREFIX)
}

/// Parses the update manifest, accepting only installers hosted by the project repository.
/// `None` for anything unusable: not JSON, no entry for [`UPDATE_PLATFORM`], an empty
/// signature, a URL outside the repository or not ending in `.exe`, a manifest over
/// [`MAX_MANIFEST_BYTES`], or a version that does not parse.
pub fn parse_manifest(json: &str) -> Option<Release> {
    parse_manifest_with(json, is_release_download_url)
}

/// [`parse_manifest`] with the rule for acceptable installer URLs supplied by the caller (the
/// local test setup serves installers from elsewhere).
pub fn parse_manifest_with(json: &str, url_allowed: impl Fn(&str) -> bool) -> Option<Release> {
    if json.len() > MAX_MANIFEST_BYTES {
        return None;
    }
    let raw: RawManifest = serde_json::from_str(json).ok()?;
    let version = raw
        .version
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    parse_version(&version)?;
    let platform = raw.platforms.get(UPDATE_PLATFORM)?;
    let signature = platform.signature.trim();
    let url = platform.url.trim();
    if signature.is_empty() || !url_allowed(url) || !url.to_ascii_lowercase().ends_with(".exe") {
        return None;
    }
    Some(Release {
        version,
        body: raw.notes.unwrap_or_default(),
        download_url: url.to_string(),
        signature: signature.to_string(),
    })
}

/// The release a development file stands in for (`FFXIV_TIMELINE_FAKE_RELEASE`): a manifest
/// whose installer URL is not restricted, or a bare `{"tag_name": .., "body": ..}` document,
/// which has no installer to download.
pub fn parse_fake_release(json: &str) -> Option<Release> {
    if let Some(release) = parse_manifest_with(json, |_| true) {
        return Some(release);
    }
    let raw: RawFakeRelease = serde_json::from_str(json).ok()?;
    let version = raw
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    parse_version(&version)?;
    Some(Release {
        version,
        body: raw.body.unwrap_or_default(),
        download_url: String::new(),
        signature: String::new(),
    })
}

#[derive(Deserialize)]
struct RawFakeRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
}

/// The last path segment of an installer URL (query and fragment dropped): the name the
/// download is saved under.
pub fn installer_file_name(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next()?;
    let name = path.rsplit('/').next()?;
    let safe = !name.is_empty() && name != ".." && !name.contains(['\\', ':', '\0']);
    safe.then(|| name.to_string())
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

    fn manifest(version: &str, signature: &str, url: &str) -> String {
        format!(
            r#"{{"version":"{version}","notes":"- fixed things","pub_date":"2026-12-04T14:53:46Z","platforms":{{"windows-x86_64":{{"signature":"{signature}","url":"{url}"}}}}}}"#
        )
    }

    const GOOD_URL: &str = "https://github.com/david-dorner/ffxiv-timeline-reborn/releases/download/v1.3.0/FFXIV-Timeline_1.3.0_x64-setup.exe";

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
    fn parses_a_manifest() {
        let r = parse_manifest(&manifest("1.3.0", "c2ln", GOOD_URL)).unwrap();
        assert_eq!(r.version, "1.3.0");
        assert_eq!(r.body, "- fixed things");
        assert_eq!(r.signature, "c2ln");
        assert_eq!(r.download_url, GOOD_URL);
    }

    #[test]
    fn a_leading_v_is_dropped_and_extra_fields_are_ignored() {
        let json = format!(
            r#"{{"version":"v1.3.0","extra":[1,2],"platforms":{{"windows-x86_64":{{"signature":"c2ln","url":"{GOOD_URL}","size":5}},"linux-x86_64":{{"url":"x"}}}}}}"#
        );
        let r = parse_manifest(&json).unwrap();
        assert_eq!(r.version, "1.3.0");
        assert_eq!(r.body, "", "missing notes are empty notes");
    }

    #[test]
    fn a_null_notes_field_is_empty_notes() {
        let json = format!(
            r#"{{"version":"1.3.0","notes":null,"platforms":{{"windows-x86_64":{{"signature":"c2ln","url":"{GOOD_URL}"}}}}}}"#
        );
        assert_eq!(parse_manifest(&json).unwrap().body, "");
    }

    #[test]
    fn rejects_manifests_that_are_not_usable() {
        assert!(parse_manifest("").is_none());
        assert!(parse_manifest("not json").is_none());
        assert!(parse_manifest(r#"{"message":"Not Found"}"#).is_none());
        assert!(
            parse_manifest(&manifest("nightly", "c2ln", GOOD_URL)).is_none(),
            "unparsable version"
        );
        assert!(
            parse_manifest(&manifest("1.3.0", "  ", GOOD_URL)).is_none(),
            "empty signature"
        );
        let elsewhere =
            "https://example.com/releases/download/v1.3.0/FFXIV-Timeline_1.3.0_x64-setup.exe";
        assert!(
            parse_manifest(&manifest("1.3.0", "c2ln", elsewhere)).is_none(),
            "installer outside the repository"
        );
        let lookalike =
            "https://github.com/david-dorner/ffxiv-timeline-reborn/releases/downloadx/a.exe";
        assert!(parse_manifest(&manifest("1.3.0", "c2ln", lookalike)).is_none());
        let not_exe = format!("{UPDATE_DOWNLOAD_PREFIX}v1.3.0/setup.zip");
        assert!(
            parse_manifest(&manifest("1.3.0", "c2ln", &not_exe)).is_none(),
            "not an .exe"
        );
        assert!(
            parse_manifest(
                r#"{"version":"1.3.0","platforms":{"linux-x86_64":{"signature":"s","url":"u"}}}"#
            )
            .is_none(),
            "no entry for this platform"
        );
        assert!(
            parse_manifest(r#"{"version":"1.3.0"}"#).is_none(),
            "no platforms at all"
        );
    }

    #[test]
    fn rejects_an_oversized_manifest() {
        let mut json = manifest("1.3.0", "c2ln", GOOD_URL);
        assert!(parse_manifest(&json).is_some());
        json.push_str(&" ".repeat(MAX_MANIFEST_BYTES));
        assert!(parse_manifest(&json).is_none());
    }

    #[test]
    fn the_url_rule_can_be_replaced() {
        let local = manifest("1.3.0", "c2ln", "stand-in.exe");
        assert!(parse_manifest(&local).is_none());
        assert!(parse_manifest_with(&local, |_| true).is_some());
    }

    #[test]
    fn a_fake_release_may_be_a_manifest_or_a_bare_release_document() {
        let manifest = parse_fake_release(&manifest("9.9.9", "c2ln", "x.exe")).unwrap();
        assert_eq!(
            (manifest.version.as_str(), manifest.download_url.as_str()),
            ("9.9.9", "x.exe")
        );
        let bare = parse_fake_release(r#"{"tag_name":"v9.9.9","body":"notes"}"#).unwrap();
        assert_eq!(
            (bare.version.as_str(), bare.body.as_str()),
            ("9.9.9", "notes")
        );
        assert_eq!(bare.download_url, "");
        assert!(parse_fake_release("nope").is_none());
        assert!(parse_fake_release(r#"{"tag_name":"nightly"}"#).is_none());
    }

    #[test]
    fn the_installer_name_is_the_last_url_segment() {
        assert_eq!(
            installer_file_name(GOOD_URL).as_deref(),
            Some("FFXIV-Timeline_1.3.0_x64-setup.exe")
        );
        assert_eq!(
            installer_file_name("a/b.exe?x=1#y").as_deref(),
            Some("b.exe")
        );
        assert_eq!(installer_file_name("https://h/dir/"), None);
        // Nothing that could leave the download directory.
        assert_eq!(installer_file_name(r"https://h/..\..\evil.exe"), None);
        assert_eq!(installer_file_name("https://h/C:evil.exe"), None);
        assert_eq!(installer_file_name("https://h/.."), None);
    }
}
