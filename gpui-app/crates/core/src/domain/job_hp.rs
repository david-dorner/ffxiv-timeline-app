//! Job HP defaults -- the app-global, per-job baseline the user configures once.
//! Pure domain: no I/O, no store. The config that holds these values lives with
//! the app state; this module only owns the type, the clamp range, and the
//! resolution rule.
//!
//! See CONTEXT.md -> "Job HP default" / "Player slot".

use std::collections::HashMap;

use super::damage::PLAYER_MAX_HP;
use super::types::{js_round, Job};

/// Sparse map: only configured jobs appear. A job absent from the map => the
/// `PLAYER_MAX_HP` baseline. Never serialized into a `TimelineFile`.
pub type JobHpDefaults = HashMap<Job, f64>;

/// Plausible FFXIV per-slot HP range. Endgame falls comfortably inside this
/// bracket today; widen if a future expansion pushes ceilings past 999k. Both the
/// per-slot HP and the Job HP defaults clamp to this.
pub const SLOT_HP_MIN: f64 = 1_000.0;
pub const SLOT_HP_MAX: f64 = 999_000.0;

pub fn clamp_slot_hp(n: f64) -> f64 {
    SLOT_HP_MAX.min(SLOT_HP_MIN.max(js_round(n)))
}

/// The HP a default-derived slot of this job should hold. Single source of truth
/// for "assign a job -> what HP does its slot get." Falls back to the 100k
/// baseline when the job has no configured default.
pub fn resolve_default_hp(job: Job, defaults: &JobHpDefaults) -> f64 {
    defaults.get(&job).copied().unwrap_or(PLAYER_MAX_HP)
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
        d.insert(Job::WAR, 148_000.0);
        assert_eq!(resolve_default_hp(Job::WAR, &d), 148_000.0);
        assert_eq!(resolve_default_hp(Job::PLD, &d), PLAYER_MAX_HP);
    }
}
