//! On-launch load of the preferences and the auto-saved working file.
//!
//! The UI withholds the editor (and arms auto-save, see [`super::auto_save`])
//! until [`hydrate`] returns -- that order is what prevents auto-save from echoing
//! the load back to disk. `hydrated` is always true once this returns, so it has no
//! field.

use std::path::Path;

use crate::domain::job_hp::JobHpDefaults;
use crate::domain::types::TimelineFile;
use crate::prefs::ability_colors::AbilityColorsStore;
use crate::prefs::image_export_options::ImageExportOptionsStore;
use crate::prefs::job_hp_defaults::JobHpDefaultsStore;
use crate::prefs::mit_lane_layout::MitLaneLayoutStore;
use crate::prefs::share_options::ShareOptionsStore;

use super::storage::{
    load_ability_colors, load_image_export_options, load_job_hp_defaults, load_mit_lane_layout,
    load_share_options, load_working_timeline, StorageError,
};

/// Everything loaded at launch. Steps run in this order (Job HP defaults, Ability
/// colors, Mit lane layout, Share options, Image export options, working timeline)
/// and the first failure stops the sequence: stores for steps that already ran are
/// populated, the rest are left at their defaults, and `error` is set. A corrupt
/// or schema-mismatched working file is such a failure (the preferences have
/// already loaded; `timeline` is `None`, so the UI falls back to the wizard and
/// should tell the user their auto-save is unreadable).
#[derive(Debug)]
pub struct HydrateResult {
    pub job_hp_defaults: JobHpDefaultsStore,
    pub ability_colors: AbilityColorsStore,
    pub mit_lane_layout: MitLaneLayoutStore,
    pub share_options: ShareOptionsStore,
    pub image_export_options: ImageExportOptionsStore,
    /// The restored working timeline; `None` when there is no working file or the
    /// load failed.
    pub timeline: Option<TimelineFile>,
    /// `None` on a clean load. Show with
    /// [`super::import_error_message::storage_error_message`] or `Display`.
    pub error: Option<StorageError>,
}

pub fn hydrate(app_data_dir: &Path) -> HydrateResult {
    let mut r = HydrateResult {
        job_hp_defaults: JobHpDefaultsStore::default(),
        ability_colors: AbilityColorsStore::default(),
        mit_lane_layout: MitLaneLayoutStore::default(),
        share_options: ShareOptionsStore::default(),
        image_export_options: ImageExportOptionsStore::default(),
        timeline: None,
        error: None,
    };
    if let Err(e) = hydrate_into(app_data_dir, &mut r) {
        r.error = Some(e);
    }
    r
}

fn hydrate_into(dir: &Path, r: &mut HydrateResult) -> Result<(), StorageError> {
    // Load Job HP defaults first so the timeline's load-time HP normalization
    // (pre-feature files) sees the user's current config.
    let defaults: JobHpDefaults = load_job_hp_defaults(dir)?;
    r.job_hp_defaults.set_all(&defaults);
    // App-global ability colors load alongside Job HP defaults (independent of the
    // working timeline -- derived at render time, never serialized).
    r.ability_colors.set_config(load_ability_colors(dir)?);
    // App-global Mit lane layout loads alongside the other Canvas-only config
    // (reconciled against the live library at the render seam, never serialized).
    r.mit_lane_layout.set_all(load_mit_lane_layout(dir)?);
    // App-global Share options (content toggles for the Discord digest).
    r.share_options.set_all(load_share_options(dir)?);
    // App-global Image Export options (auto-hide-empty toggle for the Image Share).
    r.image_export_options
        .set_all(load_image_export_options(dir)?);
    r.timeline = load_working_timeline(dir, &defaults)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::Job;
    use crate::persistence::serialize::{new_timeline, serialize};
    use crate::persistence::storage::{
        save_ability_colors, save_job_hp_defaults, save_share_options, save_working_timeline,
        WORKING_FILE,
    };
    use crate::prefs::ability_colors::{AbilityColorConfig, SurfacedScheme};
    use crate::prefs::job_hp_defaults::JOB_HP_DEFAULTS_FILE;
    use crate::prefs::share_options::{ShareAttribution, ShareOptions, DEFAULT_SHARE_OPTIONS};

    // These cover the load decisions.

    #[test]
    fn a_fresh_install_hydrates_to_defaults_with_no_timeline_and_no_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let r = hydrate(dir.path());
        assert!(r.error.is_none());
        assert!(r.timeline.is_none());
        assert!(r.job_hp_defaults.defaults.is_empty());
        assert_eq!(r.share_options.options, DEFAULT_SHARE_OPTIONS);
        // Hydration never writes.
        assert_eq!(std::fs::read_dir(dir.path()).expect("ls").count(), 0);
    }

    #[test]
    fn loads_every_preference_and_the_working_timeline() {
        let dir = tempfile::tempdir().expect("tempdir");
        let hp: JobHpDefaults = [(Job::WAR, 148_000.0)].into_iter().collect();
        save_job_hp_defaults(dir.path(), &hp).expect("save");
        save_ability_colors(
            dir.path(),
            &AbilityColorConfig {
                surfaced_scheme: SurfacedScheme::TargetPattern,
                ..AbilityColorConfig::default()
            },
        )
        .expect("save");
        save_share_options(
            dir.path(),
            &ShareOptions {
                attribution: ShareAttribution::Name,
                ..DEFAULT_SHARE_OPTIONS
            },
        )
        .expect("save");
        let tl = new_timeline("restored");
        save_working_timeline(dir.path(), &tl).expect("save");

        let r = hydrate(dir.path());
        assert!(r.error.is_none());
        assert_eq!(r.job_hp_defaults.defaults, hp);
        assert_eq!(
            r.ability_colors.config.surfaced_scheme,
            SurfacedScheme::TargetPattern
        );
        assert_eq!(r.share_options.options.attribution, ShareAttribution::Name);
        assert_eq!(r.timeline, Some(tl));
    }

    #[test]
    fn a_corrupt_working_file_keeps_the_preferences_and_reports_the_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let hp: JobHpDefaults = [(Job::PLD, 145_000.0)].into_iter().collect();
        save_job_hp_defaults(dir.path(), &hp).expect("save");
        std::fs::write(dir.path().join(WORKING_FILE), "{ broken").expect("write");

        let r = hydrate(dir.path());
        assert!(r.timeline.is_none());
        assert!(matches!(r.error, Some(StorageError::File(_))));
        assert_eq!(r.job_hp_defaults.defaults, hp);
    }

    #[test]
    fn the_first_failing_step_stops_the_sequence() {
        let dir = tempfile::tempdir().expect("tempdir");
        // A directory where the Job HP file should be: exists() is true, the read
        // fails, so nothing after it loads (even a valid working file).
        std::fs::create_dir(dir.path().join(JOB_HP_DEFAULTS_FILE)).expect("mkdir");
        save_working_timeline(dir.path(), &new_timeline("unreached")).expect("save");

        let r = hydrate(dir.path());
        assert!(matches!(r.error, Some(StorageError::Io(_))));
        assert!(r.timeline.is_none());
    }

    #[test]
    fn job_hp_defaults_reach_legacy_slots_of_the_working_timeline() {
        let dir = tempfile::tempdir().expect("tempdir");
        let hp: JobHpDefaults = [(Job::WAR, 200_000.0)].into_iter().collect();
        save_job_hp_defaults(dir.path(), &hp).expect("save");
        let tl = new_timeline("legacy");
        let mut v: serde_json::Value = serde_json::from_str(&serialize(&tl)).expect("json");
        v["roster"][0]["job"] = "WAR".into();
        std::fs::write(dir.path().join(WORKING_FILE), v.to_string()).expect("write");

        let r = hydrate(dir.path());
        let loaded = r.timeline.expect("timeline");
        assert_eq!(loaded.roster[0].hp, Some(200_000.0));
        assert_eq!(loaded.roster[0].hp_manual, Some(false));
    }
}
