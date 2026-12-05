//! Part of the `damage` tests (see `mod.rs` for the shared fixtures): the
//! death-trigger window in the fold over the damage chips, and the `lethal`
//! flag the chips read.
//!
//! The caster is the tank on s0 with 300,000 HP. A raw hit of 400,000 is
//! 320,000 after Tank Mastery (x 0.8), a raw hit of 100,000 is 80,000.

use std::collections::HashMap;

use super::*;
use crate::domain::cast_resolution::resolve_casts;
use crate::domain::damage::{
    aggregate_damage_by_time, compute_damage_timeline, death_trigger_windows, fold_damage_by_time,
    DamageByTime, DeathTriggerWindow,
};
use crate::domain::mit_windows::precompute_mit_windows;
use crate::domain::test_support::lookup_in;
use crate::domain::types::DeathTrigger;

// ─── Fixtures ───────────────────────────────────────────────────────────────

/// 10 seconds armed; a hit that would kill starts 10 seconds of not dying. No
/// mitigation of its own.
fn living_dead() -> MitigationType {
    MitigationType {
        death_trigger: Some(DeathTrigger {
            seconds: 10.0,
            name: "Walking Dead".to_string(),
        }),
        ..mt(
            "d.living_dead",
            "Living Dead",
            Job::DRK,
            300.0,
            10.0,
            MitAffects::Self_,
        )
    }
}

fn tank_roster() -> Roster {
    let mut r = roster();
    r[0].hp = Some(300_000.0);
    r
}

fn armed(id: &str, t: f64) -> MitigationInstance {
    MitigationInstance {
        id: id.to_string(),
        effect_time: t,
        ..mit("s0", "d.living_dead")
    }
}

/// A tankbuster on s0: (id, time, raw damage, chained to the chip before).
type Buster<'a> = (&'a str, f64, f64, bool);

struct Folded {
    chips: DamageByTime,
    triggered: Vec<(String, f64)>,
}

impl Folded {
    /// (damage, entering HP, exit HP, lethal) of the tank's chip at `t`.
    fn chip(&self, t: f64) -> (f64, f64, f64, bool) {
        let r = self.chips.get(t).and_then(|r| r[0]).expect("a chip at t");
        (r.damage_taken_to_hp, r.hp_before, r.hp_after, r.lethal)
    }
}

fn fold(mits: &[MitigationInstance], busters: &[Buster<'_>]) -> Folded {
    let types = [living_dead()];
    let lk = lookup_in!(&types);
    let roster = tank_roster();
    let (hit_types, hits): (Vec<BossAbilityType>, Vec<BossAbilityInstance>) = busters
        .iter()
        .map(|&(id, t, damage, chained)| {
            let ty = BossAbilityType {
                id: format!("type-{id}"),
                base_damage: damage,
                target_pattern: TargetPattern::Targeted,
                ..boss_type()
            };
            let inst = BossAbilityInstance {
                id: id.to_string(),
                type_id: ty.id.clone(),
                effect_time: t,
                target_slot_ids: strings(&["s0"]),
                no_full_heal_slot_ids: if chained { strings(&["s0"]) } else { vec![] },
                ..boss_instance()
            };
            (ty, inst)
        })
        .unzip();
    let per_hit = compute_damage_timeline(&hits, &hit_types, mits, &lk, &roster, None);
    let resolution = resolve_casts(mits, &lk, &roster, &Default::default());
    let windows = precompute_mit_windows(mits, &lk, &roster, &resolution);
    let triggers = death_trigger_windows(mits, &lk, &roster, &windows);
    let (chips, triggered) = fold_damage_by_time(&hits, &per_hit, &roster, &triggers);
    Folded { chips, triggered }
}

// ─── The trigger ────────────────────────────────────────────────────────────

#[test]
fn a_hit_that_would_kill_inside_the_window_triggers_it_instead() {
    let f = fold(
        &[armed("ld", 100.0)],
        &[
            ("h104", 104.0, 400_000.0, false),
            ("h113", 113.0, 400_000.0, false),
            ("h114", 114.0, 400_000.0, false),
            ("h115", 115.0, 400_000.0, false),
        ],
    );
    assert_eq!(f.triggered, vec![("ld".to_string(), 104.0)]);
    // 320,000 >= 300,000 would kill: not lethal, 1 HP left.
    assert_eq!(f.chip(104.0), (320_000.0, 300_000.0, 1.0, false));
    // Through 114 (10 seconds from the trigger) nothing kills; each chip is a
    // Full heal chip, so it enters at the cap and leaves at least 1 HP.
    assert_eq!(f.chip(113.0), (320_000.0, 300_000.0, 1.0, false));
    assert_eq!(f.chip(114.0), (320_000.0, 300_000.0, 1.0, false));
    // After it the hit kills.
    assert_eq!(f.chip(115.0), (320_000.0, 300_000.0, 0.0, true));
}

#[test]
fn without_a_lethal_hit_inside_the_window_nothing_triggers() {
    // The 10 seconds run from 100 to 110: a hit at 111 kills.
    let f = fold(&[armed("ld", 100.0)], &[("h", 111.0, 400_000.0, false)]);
    assert!(f.triggered.is_empty());
    assert_eq!(f.chip(111.0), (320_000.0, 300_000.0, 0.0, true));

    // A hit that does not kill triggers nothing, and the effect reduces nothing:
    // 100,000 x 0.8 = 80,000.
    let f = fold(
        &[armed("ld", 100.0)],
        &[
            ("light", 104.0, 100_000.0, false),
            ("heavy", 112.0, 400_000.0, false),
        ],
    );
    assert!(f.triggered.is_empty());
    assert_eq!(f.chip(104.0), (80_000.0, 300_000.0, 220_000.0, false));
    assert!(f.chip(112.0).3);
}

#[test]
fn the_window_s_last_second_still_triggers_and_only_once() {
    let f = fold(
        &[armed("ld", 100.0)],
        &[
            ("h110", 110.0, 400_000.0, false),
            ("h121", 121.0, 400_000.0, false),
        ],
    );
    assert_eq!(f.triggered, vec![("ld".to_string(), 110.0)]);
    assert!(!f.chip(110.0).3);
    // 110 + 10 = 120 is the last second without dying.
    assert!(f.chip(121.0).3);
}

#[test]
fn carried_hp_continues_from_one_after_the_trigger() {
    // The chip at 108 is chained to the one at 104 and enters at 1 HP: any
    // damage would kill, but the triggered window still runs. The chip at 116
    // is chained too, enters at 1 HP after the window and dies to 80,000.
    let f = fold(
        &[armed("ld", 100.0)],
        &[
            ("h104", 104.0, 400_000.0, false),
            ("h108", 108.0, 100_000.0, true),
            ("h116", 116.0, 100_000.0, true),
        ],
    );
    assert_eq!(f.chip(108.0), (80_000.0, 1.0, 1.0, false));
    assert_eq!(f.chip(116.0), (80_000.0, 1.0, 0.0, true));

    // With a Full heal in between the same hit is survived.
    let f = fold(
        &[armed("ld", 100.0)],
        &[
            ("h104", 104.0, 400_000.0, false),
            ("h116", 116.0, 100_000.0, false),
        ],
    );
    assert_eq!(f.chip(116.0), (80_000.0, 300_000.0, 220_000.0, false));
}

#[test]
fn a_carried_chip_can_trigger_on_less_than_the_cap() {
    // 80,000 + 80,000 leave 140,000; the third 80,000 does not kill. A fourth,
    // chained, enters at 60,000 and would: it triggers.
    let f = fold(
        &[armed("ld", 105.0)],
        &[
            ("a", 100.0, 100_000.0, false),
            ("b", 102.0, 100_000.0, true),
            ("c", 104.0, 100_000.0, true),
            ("d", 106.0, 100_000.0, true),
        ],
    );
    assert_eq!(f.chip(104.0), (80_000.0, 140_000.0, 60_000.0, false));
    assert_eq!(f.chip(106.0), (80_000.0, 60_000.0, 1.0, false));
    assert_eq!(f.triggered, vec![("ld".to_string(), 106.0)]);
}

#[test]
fn an_early_end_closes_the_window_before_the_hit() {
    let cut = MitigationInstance {
        end_after_seconds: Some(4.0),
        ..armed("ld", 100.0)
    };
    // Ended at 104: the hit at 104 is no longer inside.
    let f = fold(&[cut], &[("h", 104.0, 400_000.0, false)]);
    assert!(f.triggered.is_empty());
    assert!(f.chip(104.0).3);
}

#[test]
fn another_slot_s_window_does_not_save_the_tank() {
    let other = MitigationInstance {
        id: "other".to_string(),
        effect_time: 100.0,
        ..mit("s1", "d.living_dead")
    };
    let f = fold(&[other], &[("h", 104.0, 400_000.0, false)]);
    assert!(f.triggered.is_empty());
    assert!(f.chip(104.0).3);
}

#[test]
fn the_windows_come_from_the_resolved_instances() {
    let types = [living_dead()];
    let lk = lookup_in!(&types);
    let roster = tank_roster();
    let mits = [
        armed("ld", 100.0),
        MitigationInstance {
            end_after_seconds: Some(4.0),
            ..armed("cut", 500.0)
        },
    ];
    let resolution = resolve_casts(&mits, &lk, &roster, &Default::default());
    let windows = precompute_mit_windows(&mits, &lk, &roster, &resolution);
    assert_eq!(
        death_trigger_windows(&mits, &lk, &roster, &windows),
        vec![
            DeathTriggerWindow {
                instance_id: "ld".to_string(),
                slot_index: 0,
                start: 100.0,
                end: 110.0,
                end_inclusive: true,
                seconds: 10.0,
            },
            DeathTriggerWindow {
                instance_id: "cut".to_string(),
                slot_index: 0,
                start: 500.0,
                end: 504.0,
                end_inclusive: false,
                seconds: 10.0,
            },
        ]
    );
}

// ─── The lethal flag without any trigger ────────────────────────────────────

#[test]
fn the_fold_without_windows_is_the_plain_aggregation_and_sets_lethal() {
    let roster = tank_roster();
    let hit_type = BossAbilityType {
        base_damage: 150_000.0,
        ..boss_type()
    };
    let hits = [
        BossAbilityInstance {
            id: "a".to_string(),
            effect_time: 10.0,
            ..boss_instance()
        },
        BossAbilityInstance {
            id: "b".to_string(),
            effect_time: 10.0,
            ..boss_instance()
        },
    ];
    let lk = lookup_in!(&[]);
    let per_hit: HashMap<String, PlayerResults> = compute_damage_timeline(
        &hits,
        std::slice::from_ref(&hit_type),
        &[],
        &lk,
        &roster,
        None,
    );
    // Each hit alone: 150,000 of 100,000 kills a non-tank, 120,000 of 300,000
    // does not kill the tank.
    assert!(per_hit["a"][4].unwrap().lethal);
    assert!(!per_hit["a"][0].unwrap().lethal);
    let plain = aggregate_damage_by_time(&hits, &per_hit, &roster);
    let (folded, triggered) = fold_damage_by_time(&hits, &per_hit, &roster, &[]);
    assert_eq!(plain, folded);
    assert!(triggered.is_empty());
    // Both together: 240,000 of 300,000 for the tank, still alive; the second
    // tank (100,000 HP) dies.
    let chip = folded.get(10.0).unwrap();
    assert!(!chip[0].unwrap().lethal);
    assert!(chip[1].unwrap().lethal);
    assert!(chip[4].unwrap().lethal);
}
