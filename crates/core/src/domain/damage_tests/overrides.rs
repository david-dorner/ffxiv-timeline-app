//! Part of the `damage` tests (see `mod.rs` for the shared fixtures): the
//! per-instance slot limit, the per-instance early end, and what a resolved
//! window (cut by a follow-up, extended by a trigger) and a resolved recast do
//! to the numbers.
//!
//! Potency barriers use the default Mind (6,490): 540 potency = 28,387 HP,
//! 360 = 18,925, 300 = 15,771.

use std::collections::HashMap;

use super::*;
use crate::domain::conflicts::Conflict;
use crate::domain::damage::{
    compute_damage_per_player, compute_damage_timeline, effective_bar_footprint_seconds,
    effective_cooldown_seconds, MitInstanceState, PoolEnd,
};
use crate::domain::evaluate_timeline::{evaluate_timeline, TimelineEvaluation};
use crate::domain::test_support::lookup_in;
use crate::domain::types::{
    FormBarrier, FormRule, HealDirection, HealModifier, MitForm, Prime, PrimeEffect, ResourceDef,
    TimelineFile, TimelineMetadata, WindowExtension, TIMELINE_SCHEMA_VERSION,
};

/// Sacred Soil shape (10% for 15s) plus two ranged party mits (15% for 15s)
/// that share one non-stacking group; then the shapes the early-end, window and
/// recast tests use. Scholar shapes are cast by s2, White Mage shapes by s3.
fn types() -> Vec<MitigationType> {
    use MitAffects::{BossDebuff, Party, Self_, TargetOrSelf};
    let party = |id: &str, job: Job, pct: f64, group: Option<&str>| MitigationType {
        mitigation_per_type: all(pct),
        non_stacking_group: group.map(str::to_string),
        ..mt(id, id, job, 90.0, 15.0, Party)
    };
    let gcd_barrier = |id: &str, affects: MitAffects, potency: f64| MitigationType {
        gcd: true,
        barrier: Some(Barrier::potency(potency)),
        ..mt(id, id, Job::SCH, 2.5, 30.0, affects)
    };
    let reprisal = |id: &str, job: Job| MitigationType {
        mitigation_per_type: all(10.0),
        non_stacking_group: Some("reprisal".to_string()),
        ..mt(id, id, job, 60.0, 15.0, BossDebuff)
    };
    vec![
        party("o.soil", Job::SCH, 10.0, None),
        party("o.tactician", Job::MCH, 15.0, Some("phys_range_mit")),
        party("o.troubadour", Job::BRD, 15.0, Some("phys_range_mit")),
        gcd_barrier("o.concitation", Party, 360.0),
        gcd_barrier("o.adloquium", TargetOrSelf, 540.0),
        // Haima shape: the shield comes back five times while the 15s window runs.
        MitigationType {
            barrier: Some(Barrier::potency(300.0).renewing(5)),
            ..mt("o.haima", "o.haima", Job::SCH, 120.0, 15.0, TargetOrSelf)
        },
        // Protraction shape: +10% max HP and +10% healing received, 10s.
        MitigationType {
            max_hp_buff_pct: Some(10.0),
            heal_modifier: Some(HealModifier {
                direction: HealDirection::Received,
                pct: 10.0,
                gcd_only: false,
            }),
            ..mt(
                "o.protraction",
                "o.protraction",
                Job::SCH,
                60.0,
                10.0,
                TargetOrSelf,
            )
        },
        reprisal("o.reprisal_drk", Job::DRK),
        reprisal("o.reprisal_war", Job::WAR),
        // Summon Seraph shape with an ordinary child that carries a party barrier.
        mt("o.seraph", "o.seraph", Job::SCH, 120.0, 22.0, Self_),
        MitigationType {
            gated_by: Some("o.seraph".to_string()),
            barrier: Some(Barrier::potency(360.0)),
            ..mt(
                "o.consolation",
                "o.consolation",
                Job::SCH,
                30.0,
                30.0,
                Party,
            )
        },
        // Horoscope shape, given 10% so its window shows in the damage: 10s,
        // extended to 30s after the trigger cast; and its follow-up.
        MitigationType {
            mitigation_per_type: all(10.0),
            extended_by: Some(WindowExtension {
                triggers: strings(&["o.helios"]),
                seconds: 30.0,
                name: "Horoscope Helios".to_string(),
            }),
            ..mt("o.horoscope", "o.horoscope", Job::WHM, 60.0, 10.0, Party)
        },
        MitigationType {
            gcd: true,
            ..mt("o.helios", "o.helios", Job::WHM, 2.5, 0.0, Party)
        },
        MitigationType {
            gated_by: Some("o.horoscope".to_string()),
            ends_parent: true,
            ..mt("o.activate", "o.activate", Job::WHM, 1.0, 1.0, Party)
        },
        // Seraphism shape, and an Emergency Tactics shape whose recast is 1s
        // while it runs and which is used up by the next barrier spell.
        mt("o.seraphism", "o.seraphism", Job::SCH, 180.0, 20.0, Self_),
        MitigationType {
            primes: vec![Prime {
                targets: strings(&["o.concitation", "o.adloquium"]),
                effect: PrimeEffect::NoBarrier,
                base_form_only: false,
            }],
            forms: vec![MitForm {
                when: FormRule::WhileActive("o.seraphism".to_string()),
                name: "o.tactics".to_string(),
                icon: None,
                barrier: FormBarrier::Keep,
                cooldown_seconds: Some(1.0),
                resource_effects: None,
                wiki_url: None,
            }],
            ..mt("o.tactics", "o.tactics", Job::SCH, 15.0, 15.0, Self_)
        },
    ]
}

fn cast(id: &str, slot: &str, type_id: &str, effect_time: f64) -> MitigationInstance {
    MitigationInstance {
        id: id.to_string(),
        effect_time,
        ..mit(slot, type_id)
    }
}

/// Damage a raidwide of 100,000 at `t` does to each slot.
fn damage_at(t: f64, mits: &[MitigationInstance]) -> Vec<Option<f64>> {
    let types = types();
    let hit = BossAbilityInstance {
        effect_time: t,
        ..boss_instance()
    };
    let result =
        compute_damage_per_player(&hit, &boss_type(), mits, &lookup_in!(&types), &roster());
    dmg(&result)
}

#[test]
fn a_slot_limit_keeps_a_party_mit_off_the_other_slots() {
    let soil = MitigationInstance {
        only_slot_ids: Some(strings(&["s4", "s5"])),
        ..cast("soil", "s2", "o.soil", 0.0)
    };
    let got = damage_at(5.0, &[soil]);
    // 100,000 x 0.9 for the two listed slots; everyone else takes the full hit
    // (tanks 100,000 x 0.8).
    assert_eq!(got[4], Some(90_000.0));
    assert_eq!(got[5], Some(90_000.0));
    assert_eq!(got[6], Some(100_000.0));
    assert_eq!(got[0], Some(80_000.0));
}

#[test]
fn a_slot_id_that_is_not_on_the_roster_limits_nothing_further() {
    let soil = MitigationInstance {
        only_slot_ids: Some(strings(&["s4", "nobody"])),
        ..cast("soil", "s2", "o.soil", 0.0)
    };
    let got = damage_at(5.0, &[soil]);
    assert_eq!(got[4], Some(90_000.0));
    assert_eq!(got[5], Some(100_000.0));
}

#[test]
fn a_slot_limited_cast_cuts_an_earlier_cast_of_its_group_only_on_its_slots() {
    let tactician = cast("tactician", "s5", "o.tactician", 0.0);
    let troubadour = MitigationInstance {
        only_slot_ids: Some(strings(&["s4"])),
        ..cast("troubadour", "s6", "o.troubadour", 5.0)
    };
    let mits = [tactician, troubadour];
    let got = damage_at(8.0, &mits);
    // s4: Troubadour alone (Tactician was cut there at 5): 100,000 x 0.85.
    assert_eq!(got[4], Some(85_000.0));
    // s5: Tactician still runs: 100,000 x 0.85.
    assert_eq!(got[5], Some(85_000.0));

    // At 17 Tactician has run out (15); Troubadour (until 20) reaches only s4.
    let got = damage_at(17.0, &mits);
    assert_eq!(got[4], Some(85_000.0));
    assert_eq!(got[5], Some(100_000.0));
}

// ─── Early end ──────────────────────────────────────────────────────────────

fn ending_early(inst: MitigationInstance, after: f64) -> MitigationInstance {
    MitigationInstance {
        end_after_seconds: Some(after),
        ..inst
    }
}

fn on(inst: MitigationInstance, targets: &[&str]) -> MitigationInstance {
    MitigationInstance {
        target_slot_ids: strings(targets),
        ..inst
    }
}

fn child_of(inst: MitigationInstance, parent: &str) -> MitigationInstance {
    MitigationInstance {
        parent_instance_id: Some(parent.to_string()),
        ..inst
    }
}

/// The standard roster with 200,000 HP on every slot.
fn roster_200k() -> Roster {
    let mut r = roster();
    for slot in r.iter_mut() {
        slot.hp = Some(200_000.0);
    }
    r
}

/// Raidwides of `damage` at the given times (hit ids `h0`, `h1`, ...), walked
/// over `mits` on the 200,000 HP roster.
fn walk(
    mits: &[MitigationInstance],
    damage: f64,
    times: &[f64],
) -> (
    HashMap<String, PlayerResults>,
    HashMap<String, MitInstanceState>,
) {
    let types = types();
    let hit_type = BossAbilityType {
        base_damage: damage,
        ..boss_type()
    };
    let hits: Vec<BossAbilityInstance> = times
        .iter()
        .enumerate()
        .map(|(i, &t)| BossAbilityInstance {
            id: format!("h{i}"),
            effect_time: t,
            ..boss_instance()
        })
        .collect();
    let mut states = HashMap::new();
    let per_hit = compute_damage_timeline(
        &hits,
        &[hit_type],
        mits,
        &lookup_in!(&types),
        &roster_200k(),
        Some(&mut states),
    );
    (per_hit, states)
}

fn taken(per_hit: &HashMap<String, PlayerResults>, hit: &str, slot: usize) -> f64 {
    per_hit[hit][slot]
        .expect("the hit lands on the slot")
        .damage_taken_to_hp
}

#[test]
fn an_early_end_stops_the_mitigation_from_that_second_on() {
    let soil = ending_early(cast("soil", "s2", "o.soil", 0.0), 6.0);
    let mits = [soil];
    // 100,000 x 0.9 while it runs; the hit on the early end itself is not covered.
    assert_eq!(damage_at(5.0, &mits)[4], Some(90_000.0));
    assert_eq!(damage_at(6.0, &mits)[4], Some(100_000.0));
    assert_eq!(damage_at(7.0, &mits)[4], Some(100_000.0));
}

#[test]
fn an_early_end_at_or_past_the_natural_end_changes_nothing() {
    for after in [15.0, 30.0] {
        let mits = [ending_early(cast("soil", "s2", "o.soil", 0.0), after)];
        assert_eq!(damage_at(15.0, &mits)[4], Some(90_000.0));
        assert_eq!(damage_at(16.0, &mits)[4], Some(100_000.0));
        let (_, states) = walk(&mits, 100_000.0, &[15.0]);
        assert!(!states.contains_key("soil"));
    }
}

#[test]
fn an_early_end_takes_every_pool_of_the_instance_with_it() {
    let conc = ending_early(cast("conc", "s2", "o.concitation", 0.0), 4.0);
    // Before the early end the pool absorbs: 20,000 - 18,925 = 1,075.
    let (per_hit, _) = walk(std::slice::from_ref(&conc), 20_000.0, &[3.0]);
    assert_eq!(taken(&per_hit, "h0", 4), 1_075.0);

    // On the early end and after it there is no pool.
    for t in [4.0, 5.0] {
        let (per_hit, states) = walk(std::slice::from_ref(&conc), 20_000.0, &[t]);
        assert_eq!(taken(&per_hit, "h0", 4), 20_000.0);
        let pools = &states["conc"].pools;
        assert_eq!(pools.len(), 8);
        assert!(pools
            .iter()
            .all(|p| (p.end, p.ended_at, p.applied_hp) == (PoolEnd::CutShort, 4.0, 18_925.0)));
        assert_eq!(states["conc"].barrier_end(), Some(4.0));
    }
}

#[test]
fn an_early_end_and_a_slot_limit_combine() {
    let conc = MitigationInstance {
        only_slot_ids: Some(strings(&["s4"])),
        ..ending_early(cast("conc", "s2", "o.concitation", 0.0), 4.0)
    };
    let (per_hit, states) = walk(&[conc], 20_000.0, &[3.0]);
    let pools = &states["conc"].pools;
    assert_eq!(pools.len(), 1);
    assert_eq!((pools[0].slot_index, pools[0].applied_hp), (4, 18_925.0));
    assert_eq!(taken(&per_hit, "h0", 4), 1_075.0);
    assert_eq!(taken(&per_hit, "h0", 5), 20_000.0);
}

#[test]
fn a_pool_that_is_used_up_before_the_early_end_reports_that() {
    let conc = ending_early(cast("conc", "s2", "o.concitation", 0.0), 4.0);
    let (_, states) = walk(&[conc], 20_000.0, &[3.0, 5.0]);
    let pool = &states["conc"].pools[4];
    assert_eq!((pool.end, pool.ended_at), (PoolEnd::Consumed, 3.0));
}

#[test]
fn a_renewing_barrier_stops_renewing_at_the_early_end() {
    let haima = ending_early(on(cast("haima", "s2", "o.haima", 0.0), &["s4"]), 6.0);
    // 20,000 breaks the 15,771 shield at 2 (4,229 through) and at 4; the shield
    // that came back at 4 is gone at 6, so the hit at 7 lands whole.
    let (per_hit, states) = walk(&[haima], 20_000.0, &[2.0, 4.0, 7.0]);
    assert_eq!(taken(&per_hit, "h0", 4), 4_229.0);
    assert_eq!(taken(&per_hit, "h1", 4), 4_229.0);
    assert_eq!(taken(&per_hit, "h2", 4), 20_000.0);
    let pool = &states["haima"].pools[0];
    assert_eq!((pool.end, pool.ended_at), (PoolEnd::CutShort, 6.0));
    assert_eq!(pool.breaks, vec![2.0, 4.0]);
    assert_eq!(pool.stacks_left, 3);
}

#[test]
fn a_cast_that_ended_early_still_cut_the_earlier_cast_of_its_group() {
    let mits = [
        cast("first", "s0", "o.reprisal_drk", 0.0),
        ending_early(cast("second", "s1", "o.reprisal_war", 5.0), 3.0),
    ];
    // 3: the first (90,000). 6: the second alone, the first was cut at 5
    // (90,000). 9: the second ended at 8 and the first is not revived.
    assert_eq!(damage_at(3.0, &mits)[4], Some(90_000.0));
    assert_eq!(damage_at(6.0, &mits)[4], Some(90_000.0));
    assert_eq!(damage_at(8.0, &mits)[4], Some(100_000.0));
    assert_eq!(damage_at(9.0, &mits)[4], Some(100_000.0));
}

#[test]
fn a_later_cast_of_the_group_cuts_before_the_early_end_does() {
    let mits = [
        ending_early(cast("first", "s0", "o.reprisal_drk", 0.0), 8.0),
        cast("second", "s1", "o.reprisal_war", 5.0),
    ];
    // Never doubled: the first is cut at 5 by the second, not at 8.
    assert_eq!(damage_at(6.0, &mits)[4], Some(90_000.0));
    // A second cast after the early end finds nothing to cut.
    let mits = [
        ending_early(cast("first", "s0", "o.reprisal_drk", 0.0), 3.0),
        cast("second", "s1", "o.reprisal_war", 5.0),
    ];
    assert_eq!(damage_at(4.0, &mits)[4], Some(100_000.0));
    assert_eq!(damage_at(6.0, &mits)[4], Some(90_000.0));
}

#[test]
fn an_early_end_stops_the_max_hp_and_the_healing_part_on_another_slot() {
    let protraction = |after: Option<f64>| MitigationInstance {
        end_after_seconds: after,
        ..on(cast("prot", "s2", "o.protraction", 0.0), &["s4"])
    };
    let adlo = on(cast("adlo", "s2", "o.adloquium", 5.0), &["s4"]);
    let max_hp = |per_hit: &HashMap<String, PlayerResults>, hit: &str| {
        per_hit[hit][4].expect("the hit lands on s4").max_hp
    };

    // Running its 10s: 200,000 x 1.1 at 3 and at 5; the barrier cast at 5 is
    // 540 x 1.1 potency = 31,226.
    let (per_hit, states) = walk(&[protraction(None), adlo.clone()], 1_000.0, &[3.0, 5.0]);
    assert_eq!(max_hp(&per_hit, "h0"), 220_000.0);
    assert_eq!(max_hp(&per_hit, "h1"), 220_000.0);
    assert_eq!(states["adlo"].pools[0].applied_hp, 31_226.0);

    // Ended at 4: back to 200,000 at 4 and 5, and the barrier is the plain 28,387.
    let (per_hit, states) = walk(&[protraction(Some(4.0)), adlo], 1_000.0, &[3.0, 4.0, 5.0]);
    assert_eq!(max_hp(&per_hit, "h0"), 220_000.0);
    assert_eq!(max_hp(&per_hit, "h1"), 200_000.0);
    assert_eq!(max_hp(&per_hit, "h2"), 200_000.0);
    assert_eq!(states["adlo"].pools[0].applied_hp, 28_387.0);
    assert_eq!(states["prot"].dispelled_at, Some(4.0));
    assert_eq!(states["prot"].active_seconds, Some(4.0));
}

// ─── Through the evaluation: children, follow-ups, extensions ───────────────

fn no_gauges(_: Job) -> &'static [ResourceDef] {
    &[]
}

/// Evaluates `mits` against raidwides of 100,000 at `times` (hit ids `h0`, ...)
/// on the 200,000 HP roster.
fn evaluate(mits: &[MitigationInstance], times: &[f64]) -> TimelineEvaluation {
    let types = types();
    let timeline = TimelineFile {
        schema_version: TIMELINE_SCHEMA_VERSION,
        kind: "timeline".to_string(),
        metadata: TimelineMetadata {
            name: "t".to_string(),
            boss_name: "b".to_string(),
            fight_duration_sec: 600.0,
            pre_pull_duration_sec: None,
            created_at: String::new(),
            updated_at: String::new(),
        },
        roster: roster_200k(),
        boss_ability_types: vec![boss_type()],
        boss_ability_instances: times
            .iter()
            .enumerate()
            .map(|(i, &t)| BossAbilityInstance {
                id: format!("h{i}"),
                effect_time: t,
                ..boss_instance()
            })
            .collect(),
        mitigation_instances: mits.to_vec(),
        phases: vec![],
        freeform_notes: vec![],
    };
    evaluate_timeline(&timeline, &lookup_in!(&types), &no_gauges)
}

/// Damage hit `hit` did to s4 in an evaluation.
fn chip(evaluation: &TimelineEvaluation, hit: &str) -> f64 {
    taken(&evaluation.per_hit, hit, 4)
}

fn outside_parent_window(evaluation: &TimelineEvaluation) -> Vec<&str> {
    evaluation
        .conflicts
        .iter()
        .filter(|c| matches!(c, Conflict::OutsideParentWindow { .. }))
        .filter_map(|c| c.mit_instance_id())
        .collect()
}

#[test]
fn a_child_after_its_parent_s_early_end_is_flagged_and_does_nothing() {
    let types = types();
    let lookup = lookup_in!(&types);
    let seraph_type = types.iter().find(|t| t.id == "o.seraph").expect("fixture");
    let seraph = cast("seraph", "s2", "o.seraph", 0.0);
    let child = child_of(cast("child", "s2", "o.consolation", 8.0), "seraph");

    // Inside the 22s zone the child's 18,925 barrier absorbs.
    let fine = evaluate(&[seraph.clone(), child.clone()], &[9.0]);
    assert!(fine.conflicts.is_empty());
    assert_eq!(chip(&fine, "h0"), 100_000.0 - 18_925.0);

    // The parent ends at 5: the child at 8 is outside, blocked, and applies nothing.
    let early = ending_early(seraph, 5.0);
    let mits = [early.clone(), child];
    let cut = evaluate(&mits, &[9.0]);
    assert_eq!(outside_parent_window(&cut), vec!["child"]);
    assert!(cut.blocked_ids.contains("child"));
    assert_eq!(chip(&cut, "h0"), 100_000.0);
    assert!(!cut.per_instance.contains_key("child"));
    // The parent's cooldown still runs its 120s from the cast.
    assert_eq!(
        effective_cooldown_seconds(&early, seraph_type, &mits, &lookup, &cut.per_instance),
        120.0
    );
    assert_eq!(
        effective_bar_footprint_seconds(&early, seraph_type, &mits, &lookup, &cut.per_instance),
        120.0
    );
    // The resolved window is what every reader gets.
    let window = cut.windows.instance["seraph"];
    assert_eq!((window.end, window.end_inclusive), (5.0, false));
    assert!(!cut.windows.instance.contains_key("child"));
}

#[test]
fn an_early_end_past_the_natural_end_leaves_the_child_alone() {
    let seraph = ending_early(cast("seraph", "s2", "o.seraph", 0.0), 30.0);
    let child = child_of(cast("child", "s2", "o.consolation", 8.0), "seraph");
    let evaluation = evaluate(&[seraph, child], &[9.0]);
    assert!(evaluation.conflicts.is_empty());
    assert_eq!(chip(&evaluation, "h0"), 100_000.0 - 18_925.0);
}

#[test]
fn a_trigger_cast_extends_the_window_for_the_damage_walk() {
    let horoscope = cast("horoscope", "s3", "o.horoscope", 0.0);
    // Alone: 10s.
    let alone = evaluate(std::slice::from_ref(&horoscope), &[10.0, 12.0]);
    assert_eq!(chip(&alone, "h0"), 90_000.0);
    assert_eq!(chip(&alone, "h1"), 100_000.0);

    // A trigger at 5 moves the end to 5 + 30 = 35.
    let mits = [horoscope.clone(), cast("helios", "s3", "o.helios", 5.0)];
    let extended = evaluate(&mits, &[12.0, 35.0, 36.0]);
    assert!(extended.conflicts.is_empty());
    assert_eq!(chip(&extended, "h0"), 90_000.0);
    assert_eq!(chip(&extended, "h1"), 90_000.0);
    assert_eq!(chip(&extended, "h2"), 100_000.0);
    assert_eq!(
        extended.per_instance["horoscope"].active_seconds,
        Some(35.0)
    );
    assert_eq!(extended.per_instance["horoscope"].dispelled_at, None);

    // A trigger after the window closed extends nothing.
    let mits = [horoscope, cast("helios", "s3", "o.helios", 11.0)];
    let late = evaluate(&mits, &[12.0]);
    assert_eq!(chip(&late, "h0"), 100_000.0);
}

#[test]
fn a_follow_up_ends_the_extended_window_where_it_is_cast() {
    // Extended to 35 when the follow-up arrives at 20: it is inside, and the
    // window ends there.
    let mits = [
        cast("horoscope", "s3", "o.horoscope", 0.0),
        cast("helios", "s3", "o.helios", 5.0),
        child_of(cast("activate", "s3", "o.activate", 20.0), "horoscope"),
    ];
    let evaluation = evaluate(&mits, &[19.0, 20.0, 30.0]);
    assert!(evaluation.conflicts.is_empty());
    assert_eq!(chip(&evaluation, "h0"), 90_000.0);
    assert_eq!(chip(&evaluation, "h1"), 100_000.0);
    assert_eq!(chip(&evaluation, "h2"), 100_000.0);
    assert_eq!(
        evaluation.per_instance["horoscope"].dispelled_at,
        Some(20.0)
    );
}

#[test]
fn a_trigger_after_the_follow_up_extends_nothing() {
    // The follow-up at 3 closed the window; the trigger at 5 finds nothing.
    let mits = [
        cast("horoscope", "s3", "o.horoscope", 0.0),
        child_of(cast("activate", "s3", "o.activate", 3.0), "horoscope"),
        cast("helios", "s3", "o.helios", 5.0),
    ];
    let evaluation = evaluate(&mits, &[2.0, 4.0, 20.0]);
    assert!(evaluation.conflicts.is_empty());
    assert_eq!(chip(&evaluation, "h0"), 90_000.0);
    assert_eq!(chip(&evaluation, "h1"), 100_000.0);
    assert_eq!(chip(&evaluation, "h2"), 100_000.0);
    let window = evaluation.windows.instance["horoscope"];
    assert_eq!((window.end, window.end_inclusive), (3.0, false));
}

#[test]
fn an_early_end_caps_the_extension_and_leaves_a_later_follow_up_outside() {
    let mits = [
        ending_early(cast("horoscope", "s3", "o.horoscope", 0.0), 8.0),
        cast("helios", "s3", "o.helios", 5.0),
        child_of(cast("activate", "s3", "o.activate", 20.0), "horoscope"),
    ];
    let evaluation = evaluate(&mits, &[7.0, 8.0, 19.0]);
    assert_eq!(outside_parent_window(&evaluation), vec!["activate"]);
    assert_eq!(chip(&evaluation, "h0"), 90_000.0);
    assert_eq!(chip(&evaluation, "h1"), 100_000.0);
    assert_eq!(chip(&evaluation, "h2"), 100_000.0);
}

// ─── Resolved recast ────────────────────────────────────────────────────────

#[test]
fn a_cast_takes_the_recast_of_its_form() {
    let types = types();
    let lookup = lookup_in!(&types);
    let tactics_type = types.iter().find(|t| t.id == "o.tactics").expect("fixture");
    let seraphism = cast("seraphism", "s2", "o.seraphism", 0.0);
    let cooldown_of = |mits: &[MitigationInstance], id: &str| {
        let evaluation = evaluate(mits, &[]);
        let inst = mits.iter().find(|m| m.id == id).expect("cast");
        (
            effective_cooldown_seconds(inst, tactics_type, mits, &lookup, &evaluation.per_instance),
            effective_bar_footprint_seconds(
                inst,
                tactics_type,
                mits,
                &lookup,
                &evaluation.per_instance,
            ),
        )
    };

    // Outside the window: the type's 15s.
    let alone = [cast("tactics", "s2", "o.tactics", 30.0)];
    assert_eq!(cooldown_of(&alone, "tactics"), (15.0, 15.0));

    // Inside it the recast is 1s. The status itself still runs its 15s, and
    // that long the sub-lane stays taken.
    let pending = [seraphism.clone(), cast("tactics", "s2", "o.tactics", 2.0)];
    assert_eq!(cooldown_of(&pending, "tactics"), (1.0, 15.0));

    // Used up by the barrier spell at 3, the cast frees its sub-lane after 1s.
    let used = [
        seraphism.clone(),
        cast("tactics", "s2", "o.tactics", 2.0),
        cast("conc", "s2", "o.concitation", 3.0),
    ];
    assert_eq!(cooldown_of(&used, "tactics"), (1.0, 1.0));

    // The window ended early at 1: the cast at 2 has the type's recast again.
    let ended = [
        ending_early(seraphism, 1.0),
        cast("tactics", "s2", "o.tactics", 2.0),
        cast("conc", "s2", "o.concitation", 3.0),
    ];
    assert_eq!(cooldown_of(&ended, "tactics"), (15.0, 15.0));
}

#[test]
fn every_pool_replaced_by_a_later_cast_reports_when() {
    // The second area barrier of the same status refreshes the first on every
    // slot at 5.
    let mits = [
        cast("first", "s2", "o.consolation", 0.0),
        cast("second", "s2", "o.consolation", 5.0),
    ];
    let (_, states) = walk(&mits, 1_000.0, &[20.0]);
    assert_eq!(states["first"].replaced_at(), Some(5.0));
    assert_eq!(states["second"].replaced_at(), None);
    assert_eq!(MitInstanceState::default().replaced_at(), None);
}
