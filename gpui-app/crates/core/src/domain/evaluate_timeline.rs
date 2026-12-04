//! The survival evaluation -- "will the party survive this timeline?" -- as one
//! pure domain interface. Composes the four passes that decide the canvas's
//! damage/lethality math (the survival math, see CONTEXT.md):
//!
//!   1. Gating pass -- runs the damage walk over non-consumer mits only, to get
//!      each consumed pool's absorbed_at without consumer interference. Feeds
//!      `detect_conflicts` for the absorbed-Coat-gates-Grassa rule.
//!   2. Conflicts -- `detect_conflicts` over the gating states, then the set of
//!      mit-instance ids that currently carry an active conflict.
//!   3. Display pass -- runs the damage walk over conflict-filtered mits, so a
//!      conflicted mit exists on the canvas but does not influence the math until
//!      the user resolves it. Produces the per-hit damage map plus the
//!      per-instance state used to render effective cooldowns.
//!   4. Aggregation -- folds per-hit results into the per-time damage chips.
//!
//! Pure and library-agnostic: the mit-type lookup is injected (mirrors
//! `compute_damage_timeline` / `detect_conflicts`), so this never imports the
//! library and stays reusable by any surface.

use std::collections::{HashMap, HashSet};

use super::conflicts::{detect_conflicts, Conflict};
use super::damage::{
    aggregate_damage_by_time, compute_damage_timeline, DamageByTime, MitInstanceState,
    MitTypeLookup, PlayerResults,
};
use super::types::{
    BossAbilityInstance, BossAbilityType, MitigationInstance, Roster, TimelineFile,
};

#[derive(Clone, Debug, PartialEq)]
pub struct TimelineEvaluation {
    /// Per-instance state from the gating pass -- excludes consumer mits so that a
    /// consumed pool (e.g. Coat) runs its natural hit-vs-shield course without
    /// being dispelled prematurely by its consumer (Grassa). Consumed by
    /// `detect_conflicts` to detect absorbed-Coat-gates-Grassa.
    pub gating_states: HashMap<String, MitInstanceState>,
    pub conflicts: Vec<Conflict>,
    /// Mit-instance ids that currently have any active conflict. Drives MitBar's
    /// "in conflict" outline and keeps conflicted mits out of the display pass.
    pub conflicted_ids: HashSet<String>,
    /// Boss instance id -> per-slot results (display pass).
    pub per_hit: HashMap<String, PlayerResults>,
    /// Display-pass per-instance state. MitBar reads this to compute the effective
    /// cooldown for each placement (CD-reduce-on-absorb + Grassa-mirrors-Coat).
    pub per_instance: HashMap<String, MitInstanceState>,
    /// effect_time -> per-player results of length 8. Damage from every boss hit
    /// landing at the same second is summed per player -- two simultaneous
    /// raidwides at t=30 produce one entry at t=30 whose per-player damage is
    /// their sum, and lethality is judged against that combined total (the
    /// damage-chip rendering rule, see Damage chip in CONTEXT.md). Players not
    /// touched by any hit at this time stay `None`. Mits in any active conflict
    /// are excluded -- they exist on the canvas but do not influence damage math
    /// until the user resolves it.
    pub damage_by_time: DamageByTime,
}

/// Gating pass: walk the damage timeline over NON-CONSUMER mits only and return
/// each pool's per-instance state (absorbed_at etc.) without consumer
/// interference. Shared by the full evaluation and the store's auto-spawn probe;
/// the probe passes its committed mits plus the not-yet-committed parent and reads
/// only that parent's absorbed_at. The non-consumer filter applies to whatever
/// list is passed -- the gating pass is defined as non-consumers only.
pub fn compute_gating_states(
    mits: &[MitigationInstance],
    boss_instances: &[BossAbilityInstance],
    boss_types: &[BossAbilityType],
    roster: &Roster,
    lookup_mit_type: MitTypeLookup<'_>,
) -> HashMap<String, MitInstanceState> {
    let mut gating_states: HashMap<String, MitInstanceState> = HashMap::new();
    let non_consumers: Vec<MitigationInstance> = mits
        .iter()
        .filter(|m| lookup_mit_type(&m.type_id).is_some_and(|mt| mt.consumes.is_none()))
        .cloned()
        .collect();
    compute_damage_timeline(
        boss_instances,
        boss_types,
        &non_consumers,
        lookup_mit_type,
        roster,
        Some(&mut gating_states),
    );
    gating_states
}

pub fn evaluate_timeline(
    timeline: &TimelineFile,
    lookup_mit_type: MitTypeLookup<'_>,
) -> TimelineEvaluation {
    // 1. Gating pass -- non-consumer mits only.
    let gating_states = compute_gating_states(
        &timeline.mitigation_instances,
        &timeline.boss_ability_instances,
        &timeline.boss_ability_types,
        &timeline.roster,
        lookup_mit_type,
    );

    // 2. Conflicts from the gating pass, then the conflicted-id set.
    let conflicts = detect_conflicts(
        &timeline.mitigation_instances,
        lookup_mit_type,
        &timeline.roster,
        &timeline.boss_ability_instances,
        &timeline.boss_ability_types,
        &gating_states,
    );
    let conflicted_ids: HashSet<String> = conflicts
        .iter()
        .filter_map(|c| c.mit_instance_id().map(str::to_string))
        .collect();

    // 3. Display pass -- conflict-filtered mits.
    let mut per_instance: HashMap<String, MitInstanceState> = HashMap::new();
    let usable: Vec<MitigationInstance> = timeline
        .mitigation_instances
        .iter()
        .filter(|m| !conflicted_ids.contains(&m.id))
        .cloned()
        .collect();
    let per_hit = compute_damage_timeline(
        &timeline.boss_ability_instances,
        &timeline.boss_ability_types,
        &usable,
        lookup_mit_type,
        &timeline.roster,
        Some(&mut per_instance),
    );

    // 4. Per-time aggregation for the damage chips.
    let damage_by_time =
        aggregate_damage_by_time(&timeline.boss_ability_instances, &per_hit, &timeline.roster);

    TimelineEvaluation {
        gating_states,
        conflicts,
        conflicted_ids,
        per_hit,
        per_instance,
        damage_by_time,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::mit_library::get_mit_by_id;
    use crate::domain::test_support::{lookup_in, standard_roster, with_slot_job};
    use crate::domain::types::{
        Barrier, BarrierKind, DamageType, Job, MitAffects, MitPerType, MitigationType,
        TargetPattern, TimelineMetadata, TIMELINE_SCHEMA_VERSION,
    };

    // s0 tank, s6 painter -- the two slots the tests below exercise.
    fn roster() -> Roster {
        with_slot_job(&standard_roster(), 6, Job::PCT.into())
    }

    fn rampart() -> MitigationType {
        MitigationType {
            id: "drk.rampart".into(),
            name: "Rampart".into(),
            job: Job::DRK,
            cooldown_seconds: 90.0,
            duration_seconds: 20.0,
            mitigation_per_type: MitPerType::with_all(20.0),
            affects: MitAffects::Self_,
            wiki_url: "https://example.com/rampart".into(),
            ..MitigationType::base()
        }
    }

    // Stand in for PCT Tempera Coat / Tempera Grassa (consumes pair) without
    // depending on the live library -- mirrors conflicts tests.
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

    fn all_types() -> Vec<MitigationType> {
        vec![rampart(), coat(), grassa()]
    }

    fn raidwide(id: &str, base_damage: f64) -> BossAbilityType {
        BossAbilityType {
            id: id.into(),
            name: id.into(),
            base_damage,
            damage_type: DamageType::Magical,
            target_pattern: TargetPattern::Raidwide,
            boss_targetable: true,
            description: None,
        }
    }

    fn bi(id: &str, type_id: &str, effect_time: f64) -> BossAbilityInstance {
        BossAbilityInstance {
            id: id.into(),
            type_id: type_id.into(),
            effect_time,
            ..Default::default()
        }
    }

    fn mit(id: &str, type_id: &str, player_slot_id: &str, effect_time: f64) -> MitigationInstance {
        MitigationInstance {
            id: id.into(),
            type_id: type_id.into(),
            player_slot_id: player_slot_id.into(),
            effect_time,
            ..Default::default()
        }
    }

    fn tl(
        roster: Roster,
        mits: Vec<MitigationInstance>,
        boss_instances: Vec<BossAbilityInstance>,
        boss_types: Vec<BossAbilityType>,
    ) -> TimelineFile {
        TimelineFile {
            schema_version: TIMELINE_SCHEMA_VERSION,
            kind: "timeline".into(),
            metadata: TimelineMetadata {
                name: "t".into(),
                boss_name: "b".into(),
                fight_duration_sec: 600.0,
                pre_pull_duration_sec: None,
                created_at: String::new(),
                updated_at: String::new(),
            },
            roster,
            boss_ability_types: boss_types,
            boss_ability_instances: boss_instances,
            mitigation_instances: mits,
            phases: vec![],
            freeform_notes: vec![],
        }
    }

    // ─── compute_gating_states ────────────────────────────────────────────────

    #[test]
    fn computes_absorbed_at_for_a_non_consumer_barrier_pool() {
        let types = all_types();
        let lk = lookup_in!(&types);
        let heavy = raidwide("rw-heavy", 80_000.0); // drains Coat's 20%-max-HP (20k) shield
        let states = compute_gating_states(
            &[mit("c", "synth.coat", "s6", 10.0)],
            &[bi("h", &heavy.id, 15.0)],
            &[heavy],
            &roster(),
            &lk,
        );
        assert_eq!(states.get("c").and_then(|s| s.absorbed_at), Some(15.0));
    }

    #[test]
    fn excludes_consumer_mits_from_the_gating_walk() {
        // Grassa consumes Coat, so the gating pass must not walk it -- even though
        // its own barrier would be drained by the same hit if it were walked.
        let types = all_types();
        let lk = lookup_in!(&types);
        let heavy = raidwide("rw-heavy", 80_000.0);
        let states = compute_gating_states(
            &[mit("g", "synth.grassa", "s6", 10.0)],
            &[bi("h", &heavy.id, 15.0)],
            &[heavy],
            &roster(),
            &lk,
        );
        assert!(!states.contains_key("g"));
    }

    // ─── conflict excludes a mit from the display pass ──────────────────────

    #[test]
    fn keeps_a_conflicted_orphan_mit_out_of_the_damage_math_a_valid_one_mitigates() {
        let types = all_types();
        let lk = lookup_in!(&types);
        let hit = raidwide("rw", 80_000.0);
        let mits = vec![mit("r", "drk.rampart", "s0", 20.0)]; // Rampart window [20,40] covers the hit
        let boss_instances = vec![bi("h", &hit.id, 30.0)];

        // Valid: s0 is DRK, so Rampart applies in the display pass.
        let valid = evaluate_timeline(
            &tl(
                roster(),
                mits.clone(),
                boss_instances.clone(),
                vec![hit.clone()],
            ),
            &lk,
        );
        // Orphan: s0 is WAR, so Rampart is an orphan_mit and is excluded.
        let orphan = evaluate_timeline(
            &tl(
                with_slot_job(&roster(), 0, Job::WAR.into()),
                mits,
                boss_instances,
                vec![hit],
            ),
            &lk,
        );

        assert_eq!(valid.conflicts.len(), 0);
        assert_eq!(valid.conflicted_ids.len(), 0);

        assert_eq!(orphan.conflicts.len(), 1);
        assert_eq!(orphan.conflicts[0].kind(), "orphan_mit");
        assert!(orphan.conflicted_ids.contains("r"));

        // The conflicted mit lets more damage through than the valid one.
        let dmg = |e: &TimelineEvaluation| {
            e.damage_by_time
                .get(30.0)
                .and_then(|r| r[0])
                .map(|r| r.damage_taken_to_hp)
                .unwrap_or(0.0)
        };
        assert!(dmg(&orphan) > dmg(&valid));
    }

    // ─── gating pass feeds the absorbed-Coat-gates-Grassa rule ──────────────

    #[test]
    fn flags_grassa_as_missing_consumed_mit_when_a_hit_absorbs_coat_before_it() {
        let types = all_types();
        let lk = lookup_in!(&types);
        let heavy = raidwide("rw-heavy", 80_000.0);
        let out = evaluate_timeline(
            &tl(
                roster(),
                // Coat at t=10 (window [10,20]); Grassa at t=18 (inside that window).
                vec![
                    mit("c", "synth.coat", "s6", 10.0),
                    mit("g", "synth.grassa", "s6", 18.0),
                ],
                vec![bi("h", &heavy.id, 15.0)], // drains Coat at t=15, before Grassa
                vec![heavy],
            ),
            &lk,
        );
        assert!(out
            .conflicts
            .iter()
            .any(|c| c.kind() == "missing_consumed_mit"));
        assert!(out.conflicted_ids.contains("g"));
        assert!(!out.conflicted_ids.contains("c"));
    }

    #[test]
    fn does_not_flag_grassa_when_the_hit_leaves_coat_s_shield_intact() {
        let types = all_types();
        let lk = lookup_in!(&types);
        let light = raidwide("rw-light", 5_000.0); // below Coat's 20k shield -> not absorbed
        let out = evaluate_timeline(
            &tl(
                roster(),
                vec![
                    mit("c", "synth.coat", "s6", 10.0),
                    mit("g", "synth.grassa", "s6", 18.0),
                ],
                vec![bi("h", &light.id, 15.0)],
                vec![light],
            ),
            &lk,
        );
        assert_eq!(out.conflicts.len(), 0);
        assert_eq!(out.conflicted_ids.len(), 0);
    }

    // ─── the real library works through the injected lookup ─────────────────

    #[test]
    fn evaluates_with_the_bundled_library_lookup() {
        let hit = raidwide("rw", 80_000.0);
        let timeline = tl(
            roster(),
            vec![mit("r", "drk.rampart", "s0", 20.0)],
            vec![bi("h", &hit.id, 30.0)],
            vec![hit],
        );
        let out = evaluate_timeline(&timeline, &|id| get_mit_by_id(id));
        assert_eq!(out.conflicts.len(), 0);
        // DRK s0: 80_000 x 0.8 (Rampart) x 0.8 (Tank Mastery)
        let dmg = out
            .damage_by_time
            .get(30.0)
            .and_then(|r| r[0])
            .map(|r| r.damage_taken_to_hp);
        assert!(dmg.is_some_and(|d| (d - 51_200.0).abs() < 1e-6));
    }
}
