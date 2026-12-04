//! Conflict detection: flagged problems in the current timeline, found by pure
//! inspection. See CONTEXT.md "Conflict".

use std::collections::HashMap;

use super::damage::{MitInstanceState, MitTypeLookup};
use super::targeting::{targeting_for_boss, targeting_for_mit};
use super::types::{
    instance_active_duration_seconds, BossAbilityInstance, BossAbilityType, JobOrUnset,
    MitigationInstance, PlayerSlot, Roster,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Conflict {
    /// `kind: "orphan_mit"` -- a mit whose required job no longer matches its slot.
    OrphanMit {
        mit_instance_id: String,
        message: String,
    },
    /// `kind: "unset_target", target_kind: "boss_ability"`.
    UnsetTargetBossAbility {
        boss_instance_id: String,
        message: String,
    },
    /// `kind: "unset_target", target_kind: "mitigation"`.
    UnsetTargetMitigation {
        mit_instance_id: String,
        message: String,
    },
    /// `kind: "missing_consumed_mit"` -- a Consume mit fired with no active,
    /// unabsorbed source pool on its caster.
    MissingConsumedMit {
        mit_instance_id: String,
        message: String,
    },
}

impl Conflict {
    /// The `kind` string: `"orphan_mit"`, `"unset_target"` or
    /// `"missing_consumed_mit"`.
    pub fn kind(&self) -> &'static str {
        match self {
            Conflict::OrphanMit { .. } => "orphan_mit",
            Conflict::UnsetTargetBossAbility { .. } | Conflict::UnsetTargetMitigation { .. } => {
                "unset_target"
            }
            Conflict::MissingConsumedMit { .. } => "missing_consumed_mit",
        }
    }

    /// Human-readable message.
    pub fn message(&self) -> &str {
        match self {
            Conflict::OrphanMit { message, .. }
            | Conflict::UnsetTargetBossAbility { message, .. }
            | Conflict::UnsetTargetMitigation { message, .. }
            | Conflict::MissingConsumedMit { message, .. } => message,
        }
    }

    /// The conflicted mit instance, for every variant that carries one.
    pub fn mit_instance_id(&self) -> Option<&str> {
        match self {
            Conflict::OrphanMit {
                mit_instance_id, ..
            }
            | Conflict::UnsetTargetMitigation {
                mit_instance_id, ..
            }
            | Conflict::MissingConsumedMit {
                mit_instance_id, ..
            } => Some(mit_instance_id),
            Conflict::UnsetTargetBossAbility { .. } => None,
        }
    }

    /// The conflicted boss instance (`UnsetTargetBossAbility` only).
    pub fn boss_instance_id(&self) -> Option<&str> {
        match self {
            Conflict::UnsetTargetBossAbility {
                boss_instance_id, ..
            } => Some(boss_instance_id),
            _ => None,
        }
    }
}

/// Detect every [`Conflict`] in the timeline, in this order: orphan mits, unset
/// boss targets, unset mit targets, missing consumed mits. Pass empty slices / an
/// empty map for the optional trailing inputs.
/// `per_instance_state` should come from the gating pass
/// (`evaluate_timeline::compute_gating_states`).
pub fn detect_conflicts(
    mits: &[MitigationInstance],
    lookup_mit_type: MitTypeLookup<'_>,
    roster: &Roster,
    boss_instances: &[BossAbilityInstance],
    boss_types: &[BossAbilityType],
    per_instance_state: &HashMap<String, MitInstanceState>,
) -> Vec<Conflict> {
    let mut conflicts: Vec<Conflict> = Vec::new();
    let slot_by_id: HashMap<&str, &PlayerSlot> =
        roster.iter().map(|s| (s.id.as_str(), s)).collect();

    // ─── Orphan mits ────────────────────────────────────────────────────────
    for m in mits {
        let Some(mt) = lookup_mit_type(&m.type_id) else {
            continue;
        };
        let Some(slot) = slot_by_id.get(m.player_slot_id.as_str()) else {
            continue;
        };
        if slot.job != JobOrUnset::Job(mt.job) {
            conflicts.push(Conflict::OrphanMit {
                mit_instance_id: m.id.clone(),
                message: if slot.job == JobOrUnset::Unset {
                    format!("{} is bound to an unset slot", mt.name)
                } else {
                    format!(
                        "{} requires {} but slot is now {}",
                        mt.name,
                        mt.job.as_str(),
                        slot.job.as_str()
                    )
                },
            });
        }
    }

    // ─── Unset target (boss instances) ──────────────────────────────────────
    let boss_type_by_id: HashMap<&str, &BossAbilityType> =
        boss_types.iter().map(|t| (t.id.as_str(), t)).collect();
    for inst in boss_instances {
        let Some(ty) = boss_type_by_id.get(inst.type_id.as_str()) else {
            continue;
        };
        if !targeting_for_boss(inst, ty).is_complete {
            conflicts.push(Conflict::UnsetTargetBossAbility {
                boss_instance_id: inst.id.clone(),
                message: format!("{} needs a target picked", ty.name),
            });
        }
    }

    // ─── Unset target (mit instances) ───────────────────────────────────────
    for m in mits {
        let Some(mt) = lookup_mit_type(&m.type_id) else {
            continue;
        };
        if !targeting_for_mit(m, mt).is_complete {
            conflicts.push(Conflict::UnsetTargetMitigation {
                mit_instance_id: m.id.clone(),
                message: format!("{} needs a target picked", mt.name),
            });
        }
    }

    // ─── Missing consumed mit ───────────────────────────────────────────────
    // A mit with `consumes` requires an active, unabsorbed instance of the
    // consumed type on the same caster slot at its effect_time. "Active" = within
    // the consumed mit's natural window; "unabsorbed" = the consumed instance's
    // pool was not fully drained by a boss hit at or before the consumer's
    // effect_time. absorbed_at comes from a state walk that excludes consumer
    // mits (the gating pass).
    for m in mits {
        let Some(mt) = lookup_mit_type(&m.type_id) else {
            continue;
        };
        let Some(consumed_id) = mt.consumes.as_deref() else {
            continue;
        };
        let Some(consumed_type) = lookup_mit_type(consumed_id) else {
            continue;
        };
        let has_active = mits.iter().any(|other| {
            if other.type_id != consumed_id {
                return false;
            }
            if other.player_slot_id != m.player_slot_id {
                return false;
            }
            let natural =
                other.effect_time + instance_active_duration_seconds(consumed_type, Some(other));
            if !(other.effect_time <= m.effect_time && m.effect_time < natural) {
                return false;
            }
            match per_instance_state
                .get(&other.id)
                .and_then(|s| s.absorbed_at)
            {
                None => true,
                Some(absorbed_at) => m.effect_time <= absorbed_at,
            }
        });
        if !has_active {
            conflicts.push(Conflict::MissingConsumedMit {
                mit_instance_id: m.id.clone(),
                message: format!(
                    "{} requires {} active on the caster",
                    mt.name, consumed_type.name
                ),
            });
        }
    }

    conflicts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::test_support::{lookup_in, standard_roster, with_slot_job};
    use crate::domain::types::{
        Barrier, BarrierKind, DamageType, Job, MitAffects, MitPerType, MitigationType,
        TargetPattern,
    };

    fn rampart() -> MitigationType {
        MitigationType {
            id: "drk.rampart".into(),
            name: "Rampart".into(),
            job: Job::DRK,
            cooldown_seconds: 90.0,
            duration_seconds: 20.0,
            mitigation_per_type: MitPerType::with_all(20.0),
            affects: MitAffects::Self_,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Rampart".into(),
            ..MitigationType::base()
        }
    }

    fn mit(id: &str, player_slot_id: &str, effect_time: f64, type_id: &str) -> MitigationInstance {
        MitigationInstance {
            id: id.into(),
            type_id: type_id.into(),
            player_slot_id: player_slot_id.into(),
            effect_time,
            ..Default::default()
        }
    }

    fn no_states() -> HashMap<String, MitInstanceState> {
        HashMap::new()
    }

    // ─── orphan mits ────────────────────────────────────────────────────────

    #[test]
    fn flags_a_drk_mit_on_a_war_slot() {
        let types = [rampart()];
        let lookup = lookup_in!(&types);
        let war_roster = with_slot_job(&standard_roster(), 0, Job::WAR.into());

        let m = mit("a", "s0", 10.0, "drk.rampart");
        let conflicts = detect_conflicts(&[m], &lookup, &war_roster, &[], &[], &no_states());
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].kind(), "orphan_mit");
        assert_eq!(
            conflicts[0].message(),
            "Rampart requires DRK but slot is now WAR"
        );
    }

    #[test]
    fn flags_mits_on_unset_slots_as_orphans() {
        let types = [rampart()];
        let lookup = lookup_in!(&types);
        let unset_roster = with_slot_job(&standard_roster(), 0, JobOrUnset::Unset);

        let m = mit("a", "s0", 10.0, "drk.rampart");
        let conflicts = detect_conflicts(&[m], &lookup, &unset_roster, &[], &[], &no_states());
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].kind(), "orphan_mit");
        assert_eq!(conflicts[0].message(), "Rampart is bound to an unset slot");
    }

    #[test]
    fn does_not_flag_matching_job_slot() {
        let types = [rampart()];
        let lookup = lookup_in!(&types);
        let m = mit("a", "s0", 10.0, "drk.rampart"); // s0 = DRK, Rampart = DRK
        assert_eq!(
            detect_conflicts(&[m], &lookup, &standard_roster(), &[], &[], &no_states()).len(),
            0
        );
    }

    // ─── unset_target ───────────────────────────────────────────────────────

    fn boss_type(
        id: &str,
        name: &str,
        dmg: f64,
        dt: DamageType,
        tp: TargetPattern,
    ) -> BossAbilityType {
        BossAbilityType {
            id: id.into(),
            name: name.into(),
            base_damage: dmg,
            damage_type: dt,
            target_pattern: tp,
            boss_targetable: true,
            description: None,
        }
    }

    fn boss_types() -> Vec<BossAbilityType> {
        vec![
            boss_type(
                "type-targeted",
                "Cleave",
                200_000.0,
                DamageType::Physical,
                TargetPattern::Targeted,
            ),
            boss_type(
                "type-rw",
                "Holy",
                80_000.0,
                DamageType::Magical,
                TargetPattern::Raidwide,
            ),
            boss_type(
                "type-stack",
                "Stack Marker",
                200_000.0,
                DamageType::Magical,
                TargetPattern::Stack,
            ),
        ]
    }

    fn bi(id: &str, type_id: &str, effect_time: f64, targets: &[&str]) -> BossAbilityInstance {
        BossAbilityInstance {
            id: id.into(),
            type_id: type_id.into(),
            effect_time,
            target_slot_ids: targets.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    fn assert_boss_unset(c: &Conflict, boss_id: &str) {
        match c {
            Conflict::UnsetTargetBossAbility {
                boss_instance_id, ..
            } => assert_eq!(boss_instance_id, boss_id),
            other => panic!("expected UnsetTargetBossAbility, got {other:?}"),
        }
    }

    #[test]
    fn flags_a_targeted_instance_with_no_target_picked() {
        let types: [MitigationType; 1] = [rampart()];
        let lookup = lookup_in!(&types);
        let inst = bi("b1", "type-targeted", 30.0, &[]);
        let conflicts = detect_conflicts(
            &[],
            &lookup,
            &standard_roster(),
            &[inst],
            &boss_types(),
            &no_states(),
        );
        assert_eq!(conflicts.len(), 1);
        assert_boss_unset(&conflicts[0], "b1");
    }

    #[test]
    fn does_not_flag_a_targeted_instance_with_a_target_picked() {
        let types = [rampart()];
        let lookup = lookup_in!(&types);
        let inst = bi("b1", "type-targeted", 30.0, &["s0"]);
        assert_eq!(
            detect_conflicts(
                &[],
                &lookup,
                &standard_roster(),
                &[inst],
                &boss_types(),
                &no_states()
            )
            .len(),
            0
        );
    }

    #[test]
    fn does_not_flag_raidwide_regardless_of_target_slot_ids() {
        let types = [rampart()];
        let lookup = lookup_in!(&types);
        let inst = bi("b2", "type-rw", 60.0, &[]);
        assert_eq!(
            detect_conflicts(
                &[],
                &lookup,
                &standard_roster(),
                &[inst],
                &boss_types(),
                &no_states()
            )
            .len(),
            0
        );
    }

    #[test]
    fn flags_a_stack_instance_with_no_target_picked() {
        let types = [rampart()];
        let lookup = lookup_in!(&types);
        let inst = bi("b3", "type-stack", 45.0, &[]);
        let conflicts = detect_conflicts(
            &[],
            &lookup,
            &standard_roster(),
            &[inst],
            &boss_types(),
            &no_states(),
        );
        assert_eq!(conflicts.len(), 1);
        assert_boss_unset(&conflicts[0], "b3");
    }

    #[test]
    fn does_not_flag_a_stack_instance_with_at_least_one_target_picked() {
        let types = [rampart()];
        let lookup = lookup_in!(&types);
        let inst = bi("b3", "type-stack", 45.0, &["s0", "s1"]);
        assert_eq!(
            detect_conflicts(
                &[],
                &lookup,
                &standard_roster(),
                &[inst],
                &boss_types(),
                &no_states()
            )
            .len(),
            0
        );
    }

    #[test]
    fn boss_unset_target_message_drops_the_pattern_suffix() {
        let types = [rampart()];
        let lookup = lookup_in!(&types);
        let inst = bi("b1", "type-targeted", 30.0, &[]);
        let conflicts = detect_conflicts(
            &[],
            &lookup,
            &standard_roster(),
            &[inst],
            &boss_types(),
            &no_states(),
        );
        assert_eq!(conflicts[0].message(), "Cleave needs a target picked");
    }

    #[test]
    fn flags_an_affects_target_mit_with_empty_target_slot_ids() {
        let target_mit = MitigationType {
            id: "sch.aquaveil".into(),
            name: "Aquaveil".into(),
            job: Job::WHM,
            cooldown_seconds: 60.0,
            duration_seconds: 8.0,
            mitigation_per_type: MitPerType::with_all(15.0),
            affects: MitAffects::Target,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Aquaveil".into(),
            ..MitigationType::base()
        };
        // Roster slot s3 is WHM; coverage tests already use s3=WHM in the roster.
        let types = [target_mit, rampart()];
        let lookup = lookup_in!(&types);
        let m = mit("m1", "s3", 30.0, "sch.aquaveil");
        let conflicts = detect_conflicts(&[m], &lookup, &standard_roster(), &[], &[], &no_states());
        assert_eq!(conflicts.len(), 1);
        match &conflicts[0] {
            Conflict::UnsetTargetMitigation {
                mit_instance_id, ..
            } => assert_eq!(mit_instance_id, "m1"),
            other => panic!("expected UnsetTargetMitigation, got {other:?}"),
        }
        assert_eq!(conflicts[0].kind(), "unset_target");
    }

    // ─── missing_consumed_mit ───────────────────────────────────────────────

    // Stand in for PCT Tempera Coat / Tempera Grassa without depending on the
    // live library entries.
    fn coat() -> MitigationType {
        MitigationType {
            id: "synth.coat".into(),
            name: "Synth Coat".into(),
            job: Job::PCT,
            cooldown_seconds: 120.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Self_,
            barrier: Some(Barrier {
                kind: BarrierKind::MaxHpPct,
                value: 20.0,
            }),
            wiki_url: "https://example.com/coat".into(),
            ..MitigationType::base()
        }
    }

    fn grassa() -> MitigationType {
        MitigationType {
            id: "synth.grassa".into(),
            name: "Synth Grassa".into(),
            job: Job::PCT,
            cooldown_seconds: 120.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            barrier: Some(Barrier {
                kind: BarrierKind::MaxHpPct,
                value: 10.0,
            }),
            consumes: Some("synth.coat".into()),
            wiki_url: "https://example.com/grassa".into(),
            ..MitigationType::base()
        }
    }

    fn pct_roster() -> Roster {
        with_slot_job(&standard_roster(), 6, Job::PCT.into())
    }

    fn pct_mit(id: &str, type_id: &str, effect_time: f64) -> MitigationInstance {
        mit(id, "s6", effect_time, type_id)
    }

    fn states(entries: &[(&str, f64)]) -> HashMap<String, MitInstanceState> {
        entries
            .iter()
            .map(|(id, t)| {
                (
                    id.to_string(),
                    MitInstanceState {
                        absorbed_at: Some(*t),
                        ..Default::default()
                    },
                )
            })
            .collect()
    }

    #[test]
    fn flags_grassa_with_no_coat_active_on_the_caster() {
        let types = [coat(), grassa(), rampart()];
        let lk = lookup_in!(&types);
        let g = pct_mit("g", "synth.grassa", 30.0);
        let conflicts = detect_conflicts(&[g], &lk, &pct_roster(), &[], &[], &no_states());
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].kind(), "missing_consumed_mit");
        assert_eq!(conflicts[0].mit_instance_id(), Some("g"));
        assert_eq!(
            conflicts[0].message(),
            "Synth Grassa requires Synth Coat active on the caster"
        );
    }

    #[test]
    fn does_not_flag_grassa_when_coat_is_active_within_its_natural_window() {
        // Coat at t=25, dur 10s -> active in [25, 35]. Grassa at t=30 -> covered.
        let types = [coat(), grassa(), rampart()];
        let lk = lookup_in!(&types);
        let c = pct_mit("c", "synth.coat", 25.0);
        let g = pct_mit("g", "synth.grassa", 30.0);
        assert_eq!(
            detect_conflicts(&[c, g], &lk, &pct_roster(), &[], &[], &no_states()).len(),
            0
        );
    }

    #[test]
    fn flags_grassa_cast_after_coat_s_natural_window_expires() {
        // Coat at t=10, dur 10s -> expires t=20. Grassa at t=25 -> conflict.
        let types = [coat(), grassa(), rampart()];
        let lk = lookup_in!(&types);
        let c = pct_mit("c", "synth.coat", 10.0);
        let g = pct_mit("g", "synth.grassa", 25.0);
        let conflicts = detect_conflicts(&[c, g], &lk, &pct_roster(), &[], &[], &no_states());
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].kind(), "missing_consumed_mit");
    }

    #[test]
    fn requires_the_coat_instance_to_be_on_the_same_caster_slot() {
        // Coat on a different PCT-slot than Grassa's caster.
        let types = [coat(), grassa(), rampart()];
        let lk = lookup_in!(&types);
        let other_roster = with_slot_job(&pct_roster(), 7, Job::PCT.into());
        let c = mit("c", "s7", 25.0, "synth.coat");
        let g = pct_mit("g", "synth.grassa", 30.0);
        let conflicts = detect_conflicts(&[c, g], &lk, &other_roster, &[], &[], &no_states());
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].kind(), "missing_consumed_mit");
    }

    #[test]
    fn flags_grassa_cast_after_coat_s_shield_was_absorbed_within_its_window() {
        // Coat at t=10 (window [10,20]); Coat's shield absorbed by a hit at t=15;
        // Grassa at t=18 -- still inside Coat's natural window but Coat already
        // drained -> conflict.
        let types = [coat(), grassa(), rampart()];
        let lk = lookup_in!(&types);
        let c = pct_mit("c", "synth.coat", 10.0);
        let g = pct_mit("g", "synth.grassa", 18.0);
        let conflicts = detect_conflicts(
            &[c, g],
            &lk,
            &pct_roster(),
            &[],
            &[],
            &states(&[("c", 15.0)]),
        );
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].kind(), "missing_consumed_mit");
    }

    #[test]
    fn allows_grassa_at_the_exact_absorption_tick_strict_greater_than_absorbed_at() {
        // Gating rule: Grassa at any time AFTER absorption is gated.
        // Grassa at t == absorbed_at is allowed (the consumer fires alongside the
        // absorbing hit and dispels the pool before the hit lands).
        let types = [coat(), grassa(), rampart()];
        let lk = lookup_in!(&types);
        let c = pct_mit("c", "synth.coat", 10.0);
        let g = pct_mit("g", "synth.grassa", 15.0);
        let conflicts = detect_conflicts(
            &[c, g],
            &lk,
            &pct_roster(),
            &[],
            &[],
            &states(&[("c", 15.0)]),
        );
        assert_eq!(conflicts.len(), 0);
    }

    #[test]
    fn allows_grassa_cast_before_coat_s_shield_is_absorbed() {
        // Coat at t=10, absorbed at t=15. Grassa at t=12 -- before absorption,
        // so Coat is alive at Grassa's effect_time.
        let types = [coat(), grassa(), rampart()];
        let lk = lookup_in!(&types);
        let c = pct_mit("c", "synth.coat", 10.0);
        let g = pct_mit("g", "synth.grassa", 12.0);
        assert_eq!(
            detect_conflicts(
                &[c, g],
                &lk,
                &pct_roster(),
                &[],
                &[],
                &states(&[("c", 15.0)])
            )
            .len(),
            0
        );
    }
}
