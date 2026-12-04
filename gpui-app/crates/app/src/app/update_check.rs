//! The start-up check for a newer release.
//!
//! On a background thread it asks the GitHub releases API of the project repository for
//! the latest release (tag = version, body = release notes) and hands a newer version to
//! `AppState::found_update`, which opens the Update Notice unless that version was
//! declined (the once-per-version rule) and otherwise leaves the menu-bar "Update
//! available" button (the Deferred Update). Every failure is silent: offline start-ups
//! just show no Notice.
//!
//! The check never touches the network when a development switch is set
//! (`FFXIV_TIMELINE_OFFSCREEN`, `FFXIV_TIMELINE_DATA_DIR`), so test runs cannot hit it by
//! accident. `FFXIV_TIMELINE_FAKE_RELEASE=<path>` reads a GitHub release JSON from a file
//! instead (always allowed).

use std::{path::PathBuf, time::Duration};

use gpui::App;

use ffxiv_timeline_core::logic::{
    modal_state::PendingUpdate,
    update_check::{is_newer, parse_release_json, Release, LATEST_RELEASE_API_URL},
};

use crate::app::state::AppState;

/// The running version (the workspace package version).
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// How long the release request may take before the check is abandoned.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

/// How long to wait for the app data (the declined version) to finish loading.
const HYDRATE_WAIT: Duration = Duration::from_secs(10);

/// Where the release document comes from.
enum Source {
    File(PathBuf),
    Network,
}

fn source() -> Option<Source> {
    if let Some(path) = std::env::var_os("FFXIV_TIMELINE_FAKE_RELEASE") {
        return Some(Source::File(PathBuf::from(path)));
    }
    let dev_switch = std::env::var_os("FFXIV_TIMELINE_OFFSCREEN").is_some()
        || std::env::var_os("FFXIV_TIMELINE_DATA_DIR").is_some();
    (!dev_switch).then_some(Source::Network)
}

/// The latest release document as text, `None` on any failure.
fn fetch(source: &Source) -> Option<String> {
    match source {
        Source::File(path) => std::fs::read_to_string(path).ok(),
        Source::Network => {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .tls_config(
                    ureq::tls::TlsConfig::builder()
                        .provider(ureq::tls::TlsProvider::NativeTls)
                        .build(),
                )
                .timeout_global(Some(REQUEST_TIMEOUT))
                .user_agent(format!("ffxiv-timeline/{CURRENT_VERSION}"))
                .build()
                .into();
            agent
                .get(LATEST_RELEASE_API_URL)
                .header("Accept", "application/vnd.github+json")
                .call()
                .ok()?
                .body_mut()
                .read_to_string()
                .ok()
        }
    }
}

/// The release to announce: the latest one, when it is newer than this build.
fn newer_release(json: &str) -> Option<Release> {
    parse_release_json(json).filter(|release| is_newer(&release.version, CURRENT_VERSION))
}

/// Called once from `main` after `AppState::init`. Fire-and-forget.
pub fn start(cx: &mut App) {
    let Some(source) = source() else {
        return;
    };
    cx.spawn(async move |cx| {
        let release = cx
            .background_executor()
            .spawn(async move { fetch(&source).and_then(|json| newer_release(&json)) })
            .await;
        let Some(release) = release else {
            return;
        };
        let state = cx.update(|cx| AppState::get(cx));
        // The declined version is loaded as part of the hydration, so wait for it.
        let start = std::time::Instant::now();
        while !cx.update(|cx| state.read(cx).hydrated()) {
            if start.elapsed() > HYDRATE_WAIT {
                return;
            }
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
        }
        let pending = PendingUpdate {
            version: release.version,
            body: release.body,
        };
        state.update(cx, |s, cx| s.found_update(pending, cx));
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_newer_release_is_announced() {
        let json = |tag: &str| format!(r#"{{"tag_name":"{tag}","body":"notes"}}"#);
        assert!(newer_release(&json("v99.0.0")).is_some());
        assert_eq!(newer_release(&json("v99.0.0")).unwrap().body, "notes");
        assert!(newer_release(&json(&format!("v{CURRENT_VERSION}"))).is_none());
        assert!(newer_release(&json("v0.0.1")).is_none());
        assert!(newer_release("not json").is_none());
    }

    /// Network smoke test (`cargo test -p ffxiv-timeline -- --ignored live_release`): the
    /// releases endpoint answers over TLS with a document `parse_release_json` accepts.
    #[test]
    #[ignore = "needs network access"]
    fn live_release_endpoint_answers() {
        let json = fetch(&Source::Network).expect("the releases API answered");
        let release = parse_release_json(&json).expect("a release document");
        eprintln!(
            "latest release: {} ({} chars of notes)",
            release.version,
            release.body.len()
        );
    }
}
