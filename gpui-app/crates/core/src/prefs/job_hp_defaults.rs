//! App-global Job HP defaults. A sparse per-job baseline the user configures
//! once so newly assigned slots adopt a realistic L100 pool instead of the 100k
//! fallback. NOT part of any TimelineFile -- persisted to its own AppData file
//! (`job-hp-defaults.json`). See CONTEXT.md -> "Job HP default".
//!
//! The map type, clamp range and resolution rule live in
//! [`crate::domain::job_hp`]; this module adds the store actions and the
//! forgiving parse / serializer.

use crate::domain::job_hp::{clamp_slot_hp, JobHpDefaults};
use crate::domain::types::{Job, ALL_JOBS};
use crate::js_json::Json;

/// File name in the AppData directory.
pub const JOB_HP_DEFAULTS_FILE: &str = "job-hp-defaults.json";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct JobHpDefaultsStore {
    pub defaults: JobHpDefaults,
}

impl JobHpDefaultsStore {
    /// Set or clear one job's default. `None` (blank field) removes the key,
    /// reverting that job to the 100k baseline. A concrete value is clamped to
    /// [`SLOT_HP_MIN`](crate::domain::job_hp::SLOT_HP_MIN)..=
    /// [`SLOT_HP_MAX`](crate::domain::job_hp::SLOT_HP_MAX).
    pub fn set_job_hp(&mut self, job: Job, hp: Option<f64>) {
        match hp {
            None => {
                self.defaults.remove(&job);
            }
            Some(hp) => {
                self.defaults.insert(job, clamp_slot_hp(hp));
            }
        }
    }

    /// Replace the whole map (the modal's Save/Apply commit, and load-time
    /// hydration). Each value is clamped; absent jobs stay absent.
    pub fn set_all(&mut self, map: &JobHpDefaults) {
        self.defaults = map
            .iter()
            .map(|(job, hp)| (*job, clamp_slot_hp(*hp)))
            .collect();
    }
}

/// Forgiving parse: keep only known jobs with a finite positive number, clamped
/// to the slot-HP range. A corrupt or hand-edited file degrades to a partial map
/// rather than failing -- Job HP defaults are a convenience, not load-blocking.
pub fn parse_job_hp_defaults(json: &str) -> JobHpDefaults {
    let mut out = JobHpDefaults::new();
    let Some(obj) = super::parse_object(json) else {
        return out;
    };
    for (key, value) in &obj {
        let Some(job) = Job::parse(key) else { continue };
        let Some(n) = value
            .as_f64()
            .filter(|n| value.is_number() && n.is_finite() && *n > 0.0)
        else {
            continue;
        };
        out.insert(job, clamp_slot_hp(n));
    }
    out
}

/// Two-space-indented JSON. Keys are written in job order
/// ([`ALL_JOBS`]).
pub fn serialize_job_hp_defaults(defaults: &JobHpDefaults) -> String {
    Json::Obj(
        ALL_JOBS
            .iter()
            .filter_map(|j| {
                defaults
                    .get(j)
                    .map(|hp| (j.as_str().to_string(), Json::Num(*hp)))
            })
            .collect(),
    )
    .to_pretty_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::job_hp::{resolve_default_hp, SLOT_HP_MAX, SLOT_HP_MIN};

    fn defaults(pairs: &[(Job, f64)]) -> JobHpDefaults {
        pairs.iter().copied().collect()
    }

    // ─── resolve_default_hp ─────────────────────────────────────────────────

    #[test]
    fn returns_the_configured_value() {
        assert_eq!(
            resolve_default_hp(Job::WAR, &defaults(&[(Job::WAR, 200_000.0)])),
            200_000.0
        );
    }

    #[test]
    fn falls_back_to_the_100k_baseline_when_unconfigured() {
        assert_eq!(
            resolve_default_hp(Job::WAR, &JobHpDefaults::new()),
            100_000.0
        );
    }

    // ─── Store actions ──────────────────────────────────────────────────────

    #[test]
    fn clamps_a_set_value_into_the_slot_hp_range() {
        let mut s = JobHpDefaultsStore::default();
        s.set_job_hp(Job::WAR, Some(5_000_000.0));
        assert_eq!(s.defaults.get(&Job::WAR), Some(&SLOT_HP_MAX));
        s.set_job_hp(Job::WAR, Some(1.0));
        assert_eq!(s.defaults.get(&Job::WAR), Some(&SLOT_HP_MIN));
    }

    #[test]
    fn clearing_a_job_removes_its_key_blank_is_100k_baseline() {
        let mut s = JobHpDefaultsStore::default();
        s.set_job_hp(Job::WAR, Some(200_000.0));
        s.set_job_hp(Job::WAR, None);
        assert!(!s.defaults.contains_key(&Job::WAR));
    }

    #[test]
    fn set_all_clamps_every_value() {
        let mut s = JobHpDefaultsStore::default();
        s.set_all(&defaults(&[(Job::WAR, 200_000.0), (Job::PLD, 9_999_999.0)]));
        assert_eq!(
            s.defaults,
            defaults(&[(Job::WAR, 200_000.0), (Job::PLD, SLOT_HP_MAX)])
        );
    }

    // ─── parse_job_hp_defaults ──────────────────────────────────────────────

    #[test]
    fn parse_keeps_known_jobs_with_positive_finite_numbers_clamped() {
        let m = parse_job_hp_defaults(
            r#"{"WAR": 148000, "PLD": 5000000, "DRK": 1, "BOGUS": 100000, "GNB": 0, "WHM": -5, "SCH": "x", "AST": null}"#,
        );
        assert_eq!(
            m,
            defaults(&[
                (Job::WAR, 148_000.0),
                (Job::PLD, SLOT_HP_MAX),
                (Job::DRK, SLOT_HP_MIN)
            ])
        );
    }

    #[test]
    fn parse_degrades_to_empty_for_non_json_and_non_objects() {
        assert!(parse_job_hp_defaults("not json {").is_empty());
        assert!(parse_job_hp_defaults("[1,2,3]").is_empty());
        assert!(parse_job_hp_defaults("42").is_empty());
        assert!(parse_job_hp_defaults("null").is_empty());
    }

    #[test]
    fn serialize_round_trips_in_job_order_with_whole_numbers() {
        let d = defaults(&[(Job::WAR, 148_000.0), (Job::PLD, 145_000.0)]);
        let json = serialize_job_hp_defaults(&d);
        assert_eq!(json, "{\n  \"PLD\": 145000,\n  \"WAR\": 148000\n}");
        assert_eq!(parse_job_hp_defaults(&json), d);
        assert_eq!(serialize_job_hp_defaults(&JobHpDefaults::new()), "{}");
    }
}
