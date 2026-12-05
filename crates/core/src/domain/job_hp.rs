//! Job HP defaults -- the app-global, per-job baseline the user configures once.
//! Pure domain: no I/O, no store. The config that holds these values lives with
//! the app state; this module only owns the type, the clamp range, and the
//! resolution rule.
//!
//! See CONTEXT.md -> "Job HP default" / "Player slot".

use std::collections::HashMap;

use super::barrier_size::{clamp_mind, clamp_strength, MIND_DEFAULT};
use super::damage::PLAYER_MAX_HP;
use super::types::{round_half_up, Job, Role};

/// The app-global per-job baselines a newly assigned slot adopts: max HP for every
/// job, Mind for the healer jobs and Strength for the tank jobs. The maps are
/// sparse: only configured jobs appear. A job absent from `hp` => the
/// `PLAYER_MAX_HP` baseline; a healer absent from `mind` => `MIND_DEFAULT`; a tank
/// absent from `strength` => no Strength. Never serialized into a `TimelineFile`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JobHpDefaults {
    pub hp: HashMap<Job, f64>,
    pub mind: HashMap<Job, f64>,
    pub strength: HashMap<Job, f64>,
}

impl JobHpDefaults {
    pub fn new() -> Self {
        Self::default()
    }

    /// No job has a configured HP, Mind or Strength.
    pub fn is_empty(&self) -> bool {
        self.hp.is_empty() && self.mind.is_empty() && self.strength.is_empty()
    }
}

/// HP-only defaults, one `(job, hp)` pair per configured job.
impl FromIterator<(Job, f64)> for JobHpDefaults {
    fn from_iter<I: IntoIterator<Item = (Job, f64)>>(iter: I) -> Self {
        JobHpDefaults {
            hp: iter.into_iter().collect(),
            mind: HashMap::new(),
            strength: HashMap::new(),
        }
    }
}

/// Plausible FFXIV per-slot HP range. Endgame falls comfortably inside this
/// bracket today; widen if a future expansion pushes ceilings past 999k. Both the
/// per-slot HP and the Job HP defaults clamp to this.
pub const SLOT_HP_MIN: f64 = 1_000.0;
pub const SLOT_HP_MAX: f64 = 999_000.0;

pub fn clamp_slot_hp(n: f64) -> f64 {
    SLOT_HP_MAX.min(SLOT_HP_MIN.max(round_half_up(n)))
}

/// The HP a default-derived slot of this job should hold. Single source of truth
/// for "assign a job -> what HP does its slot get." Falls back to the 100k
/// baseline when the job has no configured default.
pub fn resolve_default_hp(job: Job, defaults: &JobHpDefaults) -> f64 {
    defaults.hp.get(&job).copied().unwrap_or(PLAYER_MAX_HP)
}

/// The Mind a default-derived healer slot of this job should hold. Falls back to
/// `MIND_DEFAULT` when the job has no configured default. A configured value is
/// clamped like a hand-typed one.
pub fn resolve_default_mind(job: Job, defaults: &JobHpDefaults) -> f64 {
    defaults
        .mind
        .get(&job)
        .copied()
        .map_or(MIND_DEFAULT, clamp_mind)
}

/// The Strength a default-derived tank slot of this job should hold: the job's
/// configured default, clamped like a hand-typed one; `None` when it has none.
pub fn resolve_default_strength(job: Job, defaults: &JobHpDefaults) -> Option<f64> {
    defaults.strength.get(&job).copied().map(clamp_strength)
}

/// Whether the job takes a Strength (the tanks).
pub fn job_has_strength(job: Job) -> bool {
    job.role() == Role::Tank
}

/// Whether the job takes a Mind (the healers).
pub fn job_has_mind(job: Job) -> bool {
    job.role() == Role::Healer
}

#[cfg(test)]
mod tests {
    use super::*;

    // Tests for the clamp range and the resolution rule.

    #[test]
    fn clamp_slot_hp_clamps_and_rounds() {
        assert_eq!(clamp_slot_hp(0.0), SLOT_HP_MIN);
        assert_eq!(clamp_slot_hp(5_000_000.0), SLOT_HP_MAX);
        assert_eq!(clamp_slot_hp(148_000.4), 148_000.0);
        assert_eq!(clamp_slot_hp(148_000.5), 148_001.0);
    }

    #[test]
    fn resolve_default_hp_falls_back_to_baseline() {
        let mut d = JobHpDefaults::new();
        assert_eq!(resolve_default_hp(Job::WAR, &d), PLAYER_MAX_HP);
        d.hp.insert(Job::WAR, 148_000.0);
        assert_eq!(resolve_default_hp(Job::WAR, &d), 148_000.0);
        assert_eq!(resolve_default_hp(Job::PLD, &d), PLAYER_MAX_HP);
    }

    #[test]
    fn resolve_default_mind_falls_back_to_the_stock_mind() {
        let mut d = JobHpDefaults::new();
        assert_eq!(resolve_default_mind(Job::WHM, &d), MIND_DEFAULT);
        d.mind.insert(Job::WHM, 7_200.0);
        assert_eq!(resolve_default_mind(Job::WHM, &d), 7_200.0);
        assert_eq!(resolve_default_mind(Job::SCH, &d), MIND_DEFAULT);
        // HP defaults never leak into Mind.
        d.hp.insert(Job::SCH, 120_000.0);
        assert_eq!(resolve_default_mind(Job::SCH, &d), MIND_DEFAULT);
    }

    #[test]
    fn resolve_default_mind_clamps_a_configured_value() {
        let mut d = JobHpDefaults::new();
        d.mind.insert(Job::AST, 5.0);
        assert_eq!(resolve_default_mind(Job::AST, &d), 100.0);
        d.mind.insert(Job::AST, 1e9);
        assert_eq!(resolve_default_mind(Job::AST, &d), 20_000.0);
    }

    #[test]
    fn resolve_default_strength_is_none_without_a_default_and_clamps() {
        let mut d = JobHpDefaults::new();
        assert_eq!(resolve_default_strength(Job::WAR, &d), None);
        d.strength.insert(Job::WAR, 6_000.0);
        assert_eq!(resolve_default_strength(Job::WAR, &d), Some(6_000.0));
        assert_eq!(resolve_default_strength(Job::PLD, &d), None);
        d.strength.insert(Job::WAR, 5.0);
        assert_eq!(resolve_default_strength(Job::WAR, &d), Some(100.0));
        d.strength.insert(Job::WAR, 1e9);
        assert_eq!(resolve_default_strength(Job::WAR, &d), Some(20_000.0));
        // HP and Mind defaults never leak into Strength.
        let d = JobHpDefaults::from_iter([(Job::WAR, 148_000.0)]);
        assert_eq!(resolve_default_strength(Job::WAR, &d), None);
    }

    #[test]
    fn only_tanks_take_a_strength() {
        assert!(job_has_strength(Job::WAR) && job_has_strength(Job::GNB));
        assert!(!job_has_strength(Job::WHM) && !job_has_strength(Job::BLM));
    }

    #[test]
    fn only_healers_take_a_mind() {
        assert!(job_has_mind(Job::WHM) && job_has_mind(Job::SGE));
        assert!(!job_has_mind(Job::WAR) && !job_has_mind(Job::BLM));
    }

    #[test]
    fn hp_pairs_collect_into_hp_only_defaults() {
        let d: JobHpDefaults = [(Job::WAR, 148_000.0)].into_iter().collect();
        assert_eq!(d.hp.get(&Job::WAR), Some(&148_000.0));
        assert!(d.mind.is_empty() && !d.is_empty());
        assert!(JobHpDefaults::new().is_empty());
    }
}
