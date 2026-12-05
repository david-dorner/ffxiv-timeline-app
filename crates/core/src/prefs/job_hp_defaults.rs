//! App-global Job HP defaults. A sparse per-job baseline the user configures
//! once so newly assigned slots adopt a realistic L100 pool instead of the 100k
//! fallback. NOT part of any TimelineFile -- persisted to its own AppData file
//! (`job-hp-defaults.json`). See CONTEXT.md -> "Job HP default".
//!
//! The file also carries a per-healer default Mind and a per-tank default Strength:
//! the HP map stays at the top level (so a file written before they existed reads
//! unchanged, and an older reader skips the extra keys) and the maps sit under a
//! `"mind"` and a `"strength"` key.
//!
//! The map type, clamp range and resolution rule live in
//! [`crate::domain::job_hp`]; this module adds the store actions and the
//! forgiving parse / serializer.

use serde_json::Value;

use crate::domain::barrier_size::{clamp_mind, clamp_strength};
use crate::domain::job_hp::{clamp_slot_hp, job_has_mind, job_has_strength, JobHpDefaults};
use crate::domain::types::{Job, ALL_JOBS};
use crate::json::Json;

/// File name in the AppData directory.
pub const JOB_HP_DEFAULTS_FILE: &str = "job-hp-defaults.json";

/// The key of the Mind map in the file. Not a job code, so it never collides with an HP key.
const MIND_KEY: &str = "mind";
/// The key of the Strength map in the file; like `MIND_KEY`, not a job code.
const STRENGTH_KEY: &str = "strength";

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
                self.defaults.hp.remove(&job);
            }
            Some(hp) => {
                self.defaults.hp.insert(job, clamp_slot_hp(hp));
            }
        }
    }

    /// Set or clear one healer's default Mind. `None` (blank field) removes the
    /// key, reverting that job to `MIND_DEFAULT`. A concrete value is clamped like
    /// a slot's Mind. A job without a Mind is ignored.
    pub fn set_job_mind(&mut self, job: Job, mind: Option<f64>) {
        if !job_has_mind(job) {
            return;
        }
        match mind.filter(|m| m.is_finite()) {
            None => {
                self.defaults.mind.remove(&job);
            }
            Some(mind) => {
                self.defaults.mind.insert(job, clamp_mind(mind));
            }
        }
    }

    /// Set or clear one tank's default Strength. `None` (blank field) removes the
    /// key, so that job has no default Strength. A concrete value is clamped like a
    /// slot's Strength. A job without a Strength is ignored.
    pub fn set_job_strength(&mut self, job: Job, strength: Option<f64>) {
        if !job_has_strength(job) {
            return;
        }
        match strength.filter(|s| s.is_finite()) {
            None => {
                self.defaults.strength.remove(&job);
            }
            Some(strength) => {
                self.defaults.strength.insert(job, clamp_strength(strength));
            }
        }
    }

    /// Replace the whole config (the modal's Save/Apply commit, and the load at
    /// launch). Each value is clamped; absent jobs stay absent; a Mind or Strength
    /// entry of a job without one is dropped.
    pub fn set_all(&mut self, map: &JobHpDefaults) {
        self.defaults = JobHpDefaults {
            hp: map
                .hp
                .iter()
                .map(|(job, hp)| (*job, clamp_slot_hp(*hp)))
                .collect(),
            mind: map
                .mind
                .iter()
                .filter(|(job, mind)| job_has_mind(**job) && mind.is_finite())
                .map(|(job, mind)| (*job, clamp_mind(*mind)))
                .collect(),
            strength: map
                .strength
                .iter()
                .filter(|(job, strength)| job_has_strength(**job) && strength.is_finite())
                .map(|(job, strength)| (*job, clamp_strength(*strength)))
                .collect(),
        };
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
        if key == MIND_KEY {
            if let Value::Object(minds) = value {
                for (key, value) in minds {
                    let Some(job) = Job::parse(key).filter(|j| job_has_mind(*j)) else {
                        continue;
                    };
                    if let Some(n) = positive_number(value) {
                        out.mind.insert(job, clamp_mind(n));
                    }
                }
            }
            continue;
        }
        if key == STRENGTH_KEY {
            if let Value::Object(strengths) = value {
                for (key, value) in strengths {
                    let Some(job) = Job::parse(key).filter(|j| job_has_strength(*j)) else {
                        continue;
                    };
                    if let Some(n) = positive_number(value) {
                        out.strength.insert(job, clamp_strength(n));
                    }
                }
            }
            continue;
        }
        let Some(job) = Job::parse(key) else { continue };
        if let Some(n) = positive_number(value) {
            out.hp.insert(job, clamp_slot_hp(n));
        }
    }
    out
}

/// The value when it is a JSON number that is finite and positive.
fn positive_number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .filter(|n| value.is_number() && n.is_finite() && *n > 0.0)
}

/// Two-space-indented JSON. Keys are written in job order
/// ([`ALL_JOBS`]); the `"mind"` and `"strength"` objects come last, each only when
/// one is configured.
pub fn serialize_job_hp_defaults(defaults: &JobHpDefaults) -> String {
    let per_job = |map: &std::collections::HashMap<Job, f64>| -> Vec<(String, Json)> {
        ALL_JOBS
            .iter()
            .filter_map(|j| map.get(j).map(|n| (j.as_str().to_string(), Json::Num(*n))))
            .collect()
    };
    let mut fields = per_job(&defaults.hp);
    if !defaults.mind.is_empty() {
        fields.push((MIND_KEY.to_string(), Json::Obj(per_job(&defaults.mind))));
    }
    if !defaults.strength.is_empty() {
        fields.push((
            STRENGTH_KEY.to_string(),
            Json::Obj(per_job(&defaults.strength)),
        ));
    }
    Json::Obj(fields).to_pretty_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::job_hp::{resolve_default_hp, SLOT_HP_MAX, SLOT_HP_MIN};

    fn defaults(pairs: &[(Job, f64)]) -> JobHpDefaults {
        pairs.iter().copied().collect()
    }

    fn with_mind(mut d: JobHpDefaults, pairs: &[(Job, f64)]) -> JobHpDefaults {
        d.mind = pairs.iter().copied().collect();
        d
    }

    fn with_strength(mut d: JobHpDefaults, pairs: &[(Job, f64)]) -> JobHpDefaults {
        d.strength = pairs.iter().copied().collect();
        d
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
        assert_eq!(s.defaults.hp.get(&Job::WAR), Some(&SLOT_HP_MAX));
        s.set_job_hp(Job::WAR, Some(1.0));
        assert_eq!(s.defaults.hp.get(&Job::WAR), Some(&SLOT_HP_MIN));
    }

    #[test]
    fn clearing_a_job_removes_its_key_blank_is_100k_baseline() {
        let mut s = JobHpDefaultsStore::default();
        s.set_job_hp(Job::WAR, Some(200_000.0));
        s.set_job_hp(Job::WAR, None);
        assert!(!s.defaults.hp.contains_key(&Job::WAR));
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

    #[test]
    fn a_set_mind_is_clamped_and_blank_clears_it() {
        let mut s = JobHpDefaultsStore::default();
        s.set_job_mind(Job::WHM, Some(7_000.4));
        assert_eq!(s.defaults.mind.get(&Job::WHM), Some(&7_000.0));
        s.set_job_mind(Job::WHM, Some(5.0));
        assert_eq!(s.defaults.mind.get(&Job::WHM), Some(&100.0));
        s.set_job_mind(Job::WHM, Some(1e9));
        assert_eq!(s.defaults.mind.get(&Job::WHM), Some(&20_000.0));
        s.set_job_mind(Job::WHM, None);
        assert!(s.defaults.mind.is_empty());
        s.set_job_mind(Job::WHM, Some(f64::NAN));
        assert!(s.defaults.mind.is_empty());
    }

    #[test]
    fn a_mind_default_of_a_non_healer_is_ignored() {
        let mut s = JobHpDefaultsStore::default();
        s.set_job_mind(Job::WAR, Some(7_000.0));
        assert!(s.defaults.mind.is_empty());
        s.set_all(&with_mind(
            JobHpDefaults::new(),
            &[(Job::WAR, 7_000.0), (Job::SGE, 9_999_999.0)],
        ));
        assert_eq!(s.defaults.mind.len(), 1);
        assert_eq!(s.defaults.mind.get(&Job::SGE), Some(&20_000.0));
    }

    #[test]
    fn mind_and_hp_are_set_independently() {
        let mut s = JobHpDefaultsStore::default();
        s.set_job_hp(Job::WHM, Some(110_000.0));
        s.set_job_mind(Job::WHM, Some(7_000.0));
        s.set_job_hp(Job::WHM, None);
        assert!(s.defaults.hp.is_empty());
        assert_eq!(s.defaults.mind.get(&Job::WHM), Some(&7_000.0));
    }

    #[test]
    fn a_set_strength_is_clamped_and_blank_clears_it() {
        let mut s = JobHpDefaultsStore::default();
        s.set_job_strength(Job::WAR, Some(6_127.4));
        assert_eq!(s.defaults.strength.get(&Job::WAR), Some(&6_127.0));
        s.set_job_strength(Job::WAR, Some(5.0));
        assert_eq!(s.defaults.strength.get(&Job::WAR), Some(&100.0));
        s.set_job_strength(Job::WAR, Some(1e9));
        assert_eq!(s.defaults.strength.get(&Job::WAR), Some(&20_000.0));
        s.set_job_strength(Job::WAR, None);
        assert!(s.defaults.strength.is_empty());
        s.set_job_strength(Job::WAR, Some(f64::NAN));
        assert!(s.defaults.strength.is_empty());
    }

    #[test]
    fn a_strength_default_of_a_non_tank_is_ignored() {
        let mut s = JobHpDefaultsStore::default();
        s.set_job_strength(Job::WHM, Some(6_000.0));
        assert!(s.defaults.strength.is_empty());
        s.set_all(&with_strength(
            JobHpDefaults::new(),
            &[(Job::WHM, 6_000.0), (Job::GNB, 9_999_999.0)],
        ));
        assert_eq!(s.defaults.strength.len(), 1);
        assert_eq!(s.defaults.strength.get(&Job::GNB), Some(&20_000.0));
    }

    #[test]
    fn strength_is_empty_by_default_and_apart_from_hp_and_mind() {
        assert!(JobHpDefaultsStore::default().defaults.strength.is_empty());
        let mut s = JobHpDefaultsStore::default();
        s.set_job_hp(Job::WAR, Some(148_000.0));
        s.set_job_strength(Job::WAR, Some(6_000.0));
        s.set_job_hp(Job::WAR, None);
        assert!(s.defaults.hp.is_empty() && s.defaults.mind.is_empty());
        assert_eq!(s.defaults.strength.get(&Job::WAR), Some(&6_000.0));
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
    fn a_file_from_before_mind_existed_reads_with_no_mind() {
        let m = parse_job_hp_defaults("{\n  \"PLD\": 145000,\n  \"WAR\": 148000\n}");
        assert_eq!(m, defaults(&[(Job::WAR, 148_000.0), (Job::PLD, 145_000.0)]));
        assert!(m.mind.is_empty());
    }

    #[test]
    fn parse_reads_the_mind_object_for_healers_only_clamped() {
        let m = parse_job_hp_defaults(
            r#"{"WAR": 148000, "mind": {"WHM": 7000, "SCH": 5, "AST": 99999, "SGE": "x", "WAR": 7000, "BOGUS": 7000, "BLM": 7000}}"#,
        );
        assert_eq!(m.hp, defaults(&[(Job::WAR, 148_000.0)]).hp);
        assert_eq!(
            m.mind,
            [(Job::WHM, 7_000.0), (Job::SCH, 100.0), (Job::AST, 20_000.0)]
                .into_iter()
                .collect()
        );
    }

    #[test]
    fn parse_skips_a_mind_key_that_is_not_an_object() {
        for json in [
            r#"{"mind": 7000}"#,
            r#"{"mind": [7000]}"#,
            r#"{"mind": null}"#,
        ] {
            assert!(parse_job_hp_defaults(json).is_empty(), "{json}");
        }
    }

    #[test]
    fn serialize_writes_mind_last_in_job_order_and_round_trips() {
        let d = with_mind(
            defaults(&[(Job::WAR, 148_000.0)]),
            &[(Job::SGE, 7_100.0), (Job::WHM, 7_000.0)],
        );
        let json = serialize_job_hp_defaults(&d);
        assert_eq!(
            json,
            "{\n  \"WAR\": 148000,\n  \"mind\": {\n    \"WHM\": 7000,\n    \"SGE\": 7100\n  }\n}"
        );
        assert_eq!(parse_job_hp_defaults(&json), d);
        let only_mind = with_mind(JobHpDefaults::new(), &[(Job::AST, 6_800.0)]);
        assert_eq!(
            parse_job_hp_defaults(&serialize_job_hp_defaults(&only_mind)),
            only_mind
        );
    }

    #[test]
    fn a_file_from_before_strength_existed_reads_with_no_strength() {
        let m = parse_job_hp_defaults(
            "{
  \"WAR\": 148000,
  \"mind\": {
    \"WHM\": 7000
  }
}",
        );
        assert!(m.strength.is_empty());
        assert_eq!(m.mind.get(&Job::WHM), Some(&7_000.0));
    }

    #[test]
    fn parse_reads_the_strength_object_for_tanks_only_clamped() {
        let m = parse_job_hp_defaults(
            r#"{"WAR": 148000, "strength": {"WAR": 6127, "PLD": 5, "GNB": 99999, "DRK": "x", "WHM": 6000, "BOGUS": 6000, "BLM": 6000}}"#,
        );
        assert_eq!(m.hp, defaults(&[(Job::WAR, 148_000.0)]).hp);
        assert_eq!(
            m.strength,
            [(Job::WAR, 6_127.0), (Job::PLD, 100.0), (Job::GNB, 20_000.0)]
                .into_iter()
                .collect()
        );
        assert!(m.mind.is_empty());
    }

    #[test]
    fn parse_skips_a_strength_key_that_is_not_an_object() {
        for json in [
            r#"{"strength": 6000}"#,
            r#"{"strength": [6000]}"#,
            r#"{"strength": null}"#,
        ] {
            assert!(parse_job_hp_defaults(json).is_empty(), "{json}");
        }
    }

    #[test]
    fn serialize_writes_strength_after_mind_and_round_trips() {
        let d = with_strength(
            with_mind(defaults(&[(Job::WAR, 148_000.0)]), &[(Job::WHM, 7_000.0)]),
            &[(Job::GNB, 6_100.0), (Job::WAR, 6_127.0)],
        );
        let json = serialize_job_hp_defaults(&d);
        assert_eq!(
            json,
            "{
  \"WAR\": 148000,
  \"mind\": {
    \"WHM\": 7000
  },
  \"strength\": {
    \"WAR\": 6127,
    \"GNB\": 6100
  }
}"
        );
        assert_eq!(parse_job_hp_defaults(&json), d);
        let only = with_strength(JobHpDefaults::new(), &[(Job::PLD, 6_000.0)]);
        assert_eq!(
            parse_job_hp_defaults(&serialize_job_hp_defaults(&only)),
            only
        );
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
