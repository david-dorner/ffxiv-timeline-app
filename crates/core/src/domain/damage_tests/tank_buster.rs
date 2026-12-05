//! Tank busters in the damage math: the hit lands on the tanks only, a shared one is
//! split between them, and each tank applies its own mitigation and barriers.

use super::*;
use crate::domain::damage::compute_damage_per_player;
use crate::domain::test_support::with_slot_job;
use crate::domain::types::{JobOrUnset, TankBuster};

fn buster(pattern: TargetPattern, all_tanks: bool) -> BossAbilityType {
    BossAbilityType {
        target_pattern: pattern,
        tank_buster: Some(TankBuster {
            all_tanks,
            ..TankBuster::DEFAULT
        }),
        ..boss_type()
    }
}

fn mit_on(slot: &str, type_id: &str) -> MitigationInstance {
    MitigationInstance {
        id: format!("m-{slot}-{type_id}"),
        ..mit(slot, type_id)
    }
}

#[test]
fn a_both_tanks_buster_hits_each_tank_for_the_full_damage_and_nobody_else() {
    // 100k, Tank Mastery 20% -> 80k on each tank (s0 DRK, s1 WAR); the rest untouched.
    let result = compute_damage_per_player(
        &boss_instance(),
        &buster(TargetPattern::Targeted, true),
        &[],
        &lookup,
        &roster(),
    );
    let expected = [Some(80_000.0), Some(80_000.0)]
        .into_iter()
        .chain([None; 6])
        .collect::<Vec<_>>();
    assert_eq!(dmg(&result), expected);
}

#[test]
fn a_shared_buster_splits_the_damage_between_the_tanks() {
    // 100k / 2 = 50k each, Tank Mastery -> 40k.
    let result = compute_damage_per_player(
        &boss_instance(),
        &buster(TargetPattern::Stack, true),
        &[],
        &lookup,
        &roster(),
    );
    assert_eq!(&dmg(&result)[..3], &[Some(40_000.0), Some(40_000.0), None]);
}

#[test]
fn each_tank_applies_its_own_mitigation_and_barrier() {
    // Rampart (20%) on s0 only: 100k x 0.8 x 0.8 = 64k. A 30% self shield on s1 only:
    // 80k - 30k = 50k.
    let mits = [
        mit_on("s0", "drk.rampart"),
        mit_on("s1", "synth.self_shield_30"),
    ];
    let result = compute_damage_per_player(
        &boss_instance(),
        &buster(TargetPattern::Targeted, true),
        &mits,
        &lookup,
        &roster(),
    );
    assert_eq!(&dmg(&result)[..2], &[Some(64_000.0), Some(50_000.0)]);
}

#[test]
fn a_picking_buster_hits_the_picked_tank_only() {
    let instance = BossAbilityInstance {
        target_slot_ids: strings(&["s1"]),
        ..boss_instance()
    };
    let result = compute_damage_per_player(
        &instance,
        &buster(TargetPattern::Targeted, false),
        &[],
        &lookup,
        &roster(),
    );
    assert_eq!(&dmg(&result)[..3], &[None, Some(80_000.0), None]);
}

#[test]
fn the_tanks_are_read_off_the_roster_at_evaluation() {
    // s0 turns into a healer: the same buster now reaches s1 only.
    let changed = with_slot_job(&roster(), 0, JobOrUnset::Job(Job::WHM));
    let result = compute_damage_per_player(
        &boss_instance(),
        &buster(TargetPattern::Targeted, true),
        &[],
        &lookup,
        &changed,
    );
    assert_eq!(&dmg(&result)[..3], &[None, Some(80_000.0), None]);
}
