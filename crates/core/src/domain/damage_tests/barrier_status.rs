//! Part of the `damage` tests (see `mod.rs` for the shared fixtures): barrier
//! statuses. Which pool replaces which, which is not applied, the order pools
//! drain in, what each pool reports about its end, and renewing barriers.
//!
//! Every slot has 200,000 HP and the default Mind (6,490), so one potency is
//! 52.569 HP: 540 potency = 28,387 HP, 360 = 18,925, 300 = 15,771, 200 = 10,514.
//! The recipients are the four DPS slots s4..s7, where Tank Mastery plays no part.

use std::collections::HashMap;

use super::*;
use crate::domain::damage::{
    compute_damage_timeline, effective_cooldown_seconds, MitInstanceState, PoolEnd, PoolOutcome,
};
use crate::domain::test_support::lookup_in;
use crate::domain::types::{BarrierStatus, HealDirection, HealModifier};

// ─── Fixtures ───────────────────────────────────────────────────────────────

const HEALER_GCD: &str = "healer_gcd";

pub(super) fn status(key: &str, priority: u8, slot: Option<&str>, dominance: u8) -> BarrierStatus {
    BarrierStatus {
        key: key.to_string(),
        name: key.to_string(),
        priority,
        slot: slot.map(str::to_string),
        dominance,
    }
}

pub(super) fn barrier_type(
    id: &str,
    affects: MitAffects,
    duration: f64,
    barrier: Barrier,
) -> MitigationType {
    MitigationType {
        barrier: Some(barrier),
        ..mt(id, id, Job::SCH, 2.5, duration, affects)
    }
}

/// Two Scholar-shaped and two Sage-shaped GCD barriers sharing one slot (the
/// Sage pair dominates), slot-less barriers of several priorities, two renewing
/// barriers and a healing modifier.
fn types() -> Vec<MitigationType> {
    use MitAffects::{Party, TargetOrSelf};
    let galvanize = || status("galvanize", 23, Some(HEALER_GCD), 1);
    let potency = |p: f64, st: BarrierStatus| Barrier::potency(p).with_status(st);
    vec![
        barrier_type(
            "a.adloquium",
            TargetOrSelf,
            30.0,
            potency(540.0, galvanize()),
        ),
        barrier_type("a.concitation", Party, 30.0, potency(360.0, galvanize())),
        barrier_type(
            "a.e_diagnosis",
            TargetOrSelf,
            30.0,
            potency(540.0, status("eukrasian_diagnosis", 4, Some(HEALER_GCD), 2)),
        ),
        barrier_type(
            "a.e_prognosis",
            Party,
            30.0,
            potency(
                360.0,
                status("eukrasian_prognosis", 15, Some(HEALER_GCD), 2),
            ),
        ),
        barrier_type(
            "a.differential",
            TargetOrSelf,
            30.0,
            potency(540.0, status("differential_diagnosis", 24, None, 0)),
        ),
        barrier_type(
            "a.catalyze",
            TargetOrSelf,
            30.0,
            potency(540.0, status("catalyze", 25, None, 0)),
        ),
        barrier_type(
            "a.shake",
            Party,
            30.0,
            Barrier::max_hp_pct(15.0).from_caster().with_status(status(
                "shake_it_off",
                19,
                None,
                0,
            )),
        ),
        barrier_type(
            "a.haima",
            TargetOrSelf,
            15.0,
            potency(300.0, status("haima", 5, None, 0)).renewing(5),
        ),
        barrier_type(
            "a.panhaima",
            Party,
            15.0,
            potency(200.0, status("panhaima", 6, None, 0)).renewing(5),
        ),
        MitigationType {
            heal_modifier: Some(HealModifier {
                direction: HealDirection::Received,
                pct: 20.0,
                gcd_only: false,
            }),
            ..mt("a.krasis", "a.krasis", Job::SGE, 60.0, 10.0, TargetOrSelf)
        },
    ]
}

/// The standard roster with 200,000 HP on every slot. s2 casts the Scholar
/// barriers, s3 the Sage ones, s1 the tank barrier.
pub(super) fn roster_200k() -> Roster {
    let mut r = roster();
    for slot in r.iter_mut() {
        slot.hp = Some(200_000.0);
    }
    r
}

pub(super) fn cast(
    id: &str,
    caster: &str,
    type_id: &str,
    t: f64,
    targets: &[&str],
) -> MitigationInstance {
    MitigationInstance {
        id: id.to_string(),
        effect_time: t,
        target_slot_ids: strings(targets),
        ..mit(caster, type_id)
    }
}

/// A boss hit: (id, time, damage, targets). No targets = a raidwide.
pub(super) type Hit<'a> = (&'a str, f64, f64, &'a [&'a str]);

pub(super) struct Walked {
    pub(super) per_hit: HashMap<String, PlayerResults>,
    pub(super) states: HashMap<String, MitInstanceState>,
}

impl Walked {
    /// Damage hit `hit` did to the HP of slot `slot`.
    pub(super) fn taken(&self, hit: &str, slot: usize) -> f64 {
        self.per_hit[hit][slot]
            .expect("the hit lands on the slot")
            .damage_taken_to_hp
    }

    /// Barrier HP left on slot `slot` after hit `hit`.
    pub(super) fn shields_after(&self, hit: &str, slot: usize) -> f64 {
        self.per_hit[hit][slot]
            .expect("the hit lands on the slot")
            .active_shields_after
    }

    /// The pool instance `id` put (or tried to put) on slot `slot`.
    pub(super) fn pool(&self, id: &str, slot: usize) -> &PoolOutcome {
        self.states[id]
            .pools
            .iter()
            .find(|p| p.slot_index == slot)
            .expect("the instance reaches the slot")
    }
}

pub(super) fn walk_on(
    mits: &[MitigationInstance],
    hits: &[Hit<'_>],
    types: &[MitigationType],
    roster: &Roster,
) -> Walked {
    let (hit_types, hit_insts): (Vec<BossAbilityType>, Vec<BossAbilityInstance>) = hits
        .iter()
        .map(|&(id, t, damage, targets)| {
            let ty = BossAbilityType {
                id: format!("type-{id}"),
                base_damage: damage,
                target_pattern: if targets.is_empty() {
                    TargetPattern::Raidwide
                } else {
                    TargetPattern::Targeted
                },
                ..boss_type()
            };
            let inst = BossAbilityInstance {
                id: id.to_string(),
                type_id: ty.id.clone(),
                effect_time: t,
                target_slot_ids: strings(targets),
                ..boss_instance()
            };
            (ty, inst)
        })
        .unzip();
    let mut states = HashMap::new();
    let per_hit = compute_damage_timeline(
        &hit_insts,
        &hit_types,
        mits,
        &lookup_in!(types),
        roster,
        Some(&mut states),
    );
    Walked { per_hit, states }
}

fn walk(mits: &[MitigationInstance], hits: &[Hit<'_>]) -> Walked {
    walk_on(mits, hits, &types(), &roster_200k())
}

// ─── Same slot: larger wins, the timer is kept ──────────────────────────────

#[test]
fn a_smaller_later_gcd_barrier_is_not_applied_and_the_timer_is_kept() {
    let mits = [
        cast("adlo", "s2", "a.adloquium", 0.0, &["s4"]),
        cast("conc", "s2", "a.concitation", 5.0, &[]),
    ];
    let w = walk(&mits, &[("h", 32.0, 20_000.0, &[])]);

    // s4: 18,925 is not larger than the 28,387 standing there.
    let rejected = w.pool("conc", 4);
    assert_eq!(rejected.end, PoolEnd::NotApplied);
    assert_eq!(rejected.applied_hp, 18_925.0);
    assert_eq!((rejected.applied_at, rejected.ended_at), (5.0, 5.0));
    assert_eq!(rejected.ended_by.as_deref(), Some("adlo"));
    let kept = w.pool("adlo", 4);
    assert_eq!(kept.applied_hp, 28_387.0);
    assert_eq!((kept.end, kept.ended_at), (PoolEnd::Expired, 30.0));
    // s5 simply gets the area barrier, which lasts until 35.
    assert_eq!(w.pool("conc", 5).applied_hp, 18_925.0);

    // At 32 the pool on s4 ran out at 30 (the later cast did not extend it);
    // s5 absorbs 18,925 of 20,000.
    assert_eq!(w.taken("h", 4), 20_000.0);
    assert_eq!(w.taken("h", 5), 1_075.0);
    let other = w.pool("conc", 5);
    assert_eq!((other.end, other.ended_at), (PoolEnd::Consumed, 32.0));
    // Without a hit it would have run its own 30 seconds.
    let unhit = walk(&mits, &[]);
    let other = unhit.pool("conc", 5);
    assert_eq!((other.end, other.ended_at), (PoolEnd::Expired, 35.0));
}

#[test]
fn a_larger_later_gcd_barrier_replaces_the_standing_one() {
    let mits = [
        cast("conc", "s2", "a.concitation", 0.0, &[]),
        cast("adlo", "s2", "a.adloquium", 5.0, &["s4"]),
    ];
    let w = walk(&mits, &[("h", 33.0, 30_000.0, &[])]);

    let replaced = w.pool("conc", 4);
    assert_eq!((replaced.end, replaced.ended_at), (PoolEnd::Replaced, 5.0));
    assert_eq!(replaced.ended_by.as_deref(), Some("adlo"));
    assert_eq!(w.pool("adlo", 4).applied_hp, 28_387.0);
    // The new pool has its own 30 seconds (until 35): at 33 it absorbs 28,387 of
    // 30,000. The area barrier on s5 ran out at 30.
    assert_eq!(w.taken("h", 4), 1_613.0);
    assert_eq!(w.taken("h", 5), 30_000.0);
}

#[test]
fn the_comparison_uses_what_is_left_of_the_standing_barrier() {
    let mits = [
        cast("adlo", "s2", "a.adloquium", 0.0, &["s4"]),
        cast("conc", "s2", "a.concitation", 5.0, &[]),
    ];
    let hits: [Hit<'_>; 2] = [("h1", 3.0, 15_000.0, &["s4"]), ("h2", 33.0, 20_000.0, &[])];
    let w = walk(&mits, &hits);

    // 28,387 - 15,000 = 13,387 left; 18,925 is larger and replaces it.
    assert_eq!(w.shields_after("h1", 4), 13_387.0);
    let old = w.pool("adlo", 4);
    assert_eq!((old.end, old.ended_at), (PoolEnd::Replaced, 5.0));
    assert_eq!(w.pool("conc", 4).end, PoolEnd::Consumed);
    // Expires at 35: at 33 it absorbs 18,925 of 20,000.
    assert_eq!(w.taken("h2", 4), 1_075.0);
}

#[test]
fn an_equal_recast_is_not_applied_and_does_not_reset_the_timer() {
    let mits = [
        cast("first", "s2", "a.adloquium", 0.0, &["s4"]),
        cast("second", "s2", "a.adloquium", 5.0, &["s4"]),
    ];
    let w = walk(&mits, &[("h", 32.0, 20_000.0, &["s4"])]);
    assert_eq!(w.pool("second", 4).end, PoolEnd::NotApplied);
    assert_eq!(w.pool("first", 4).ended_at, 30.0);
    assert_eq!(w.taken("h", 4), 20_000.0);
}

#[test]
fn the_same_rule_holds_between_the_two_barriers_of_the_dominant_pair() {
    // Area barrier first, then the larger single-target one, then the area one
    // again: replaced, then kept out.
    let mits = [
        cast("area", "s3", "a.e_prognosis", 0.0, &[]),
        cast("single", "s3", "a.e_diagnosis", 5.0, &["s4"]),
        cast("again", "s3", "a.e_prognosis", 10.0, &[]),
    ];
    let w = walk(&mits, &[]);
    assert_eq!(w.pool("area", 4).end, PoolEnd::Replaced);
    assert_eq!(w.pool("single", 4).ended_at, 35.0);
    assert_eq!(w.pool("again", 4).end, PoolEnd::NotApplied);
    // Elsewhere the second area cast is the same size as the first: kept out.
    assert_eq!(w.pool("again", 5).end, PoolEnd::NotApplied);
    assert_eq!(w.pool("area", 5).ended_at, 30.0);
}

#[test]
fn a_barrier_that_ran_out_keeps_nothing_out() {
    let mits = [
        cast("adlo", "s2", "a.adloquium", 0.0, &["s4"]),
        cast("conc", "s2", "a.concitation", 31.0, &[]),
    ];
    let w = walk(&mits, &[]);
    assert_eq!(w.pool("adlo", 4).end, PoolEnd::Expired);
    assert_eq!(w.pool("conc", 4).end, PoolEnd::Expired);
    assert_eq!(w.pool("conc", 4).ended_at, 61.0);
}

#[test]
fn a_barrier_that_was_used_up_keeps_nothing_out() {
    let mits = [
        cast("adlo", "s2", "a.adloquium", 0.0, &["s4"]),
        cast("conc", "s2", "a.concitation", 5.0, &[]),
    ];
    let w = walk(&mits, &[("h", 3.0, 40_000.0, &["s4"])]);
    assert_eq!(w.taken("h", 4), 11_613.0);
    let used = w.pool("adlo", 4);
    assert_eq!((used.end, used.ended_at), (PoolEnd::Consumed, 3.0));
    assert_eq!(w.pool("conc", 4).end, PoolEnd::Expired);
}

// ─── Same slot: dominance ───────────────────────────────────────────────────

#[test]
fn the_dominant_barrier_replaces_the_other_whatever_the_sizes() {
    let mits = [
        cast("adlo", "s2", "a.adloquium", 0.0, &["s4"]),
        cast("prog", "s3", "a.e_prognosis", 5.0, &[]),
    ];
    let w = walk(&mits, &[("h", 6.0, 25_000.0, &["s4"])]);
    let old = w.pool("adlo", 4);
    assert_eq!((old.end, old.ended_at), (PoolEnd::Replaced, 5.0));
    assert_eq!(old.ended_by.as_deref(), Some("prog"));
    // Only the smaller 18,925 stands: 25,000 - 18,925 reaches HP.
    assert_eq!(w.taken("h", 4), 6_075.0);
}

#[test]
fn the_dominated_barrier_is_not_applied_onto_the_dominant_one() {
    let mits = [
        cast("prog", "s3", "a.e_prognosis", 0.0, &[]),
        cast("conc", "s2", "a.concitation", 5.0, &[]),
        // Larger than what stands, and still kept out.
        cast("adlo", "s2", "a.adloquium", 6.0, &["s4"]),
    ];
    let w = walk(&mits, &[("h", 8.0, 20_000.0, &[])]);
    let rejected = &w.states["conc"].pools;
    assert_eq!(rejected.len(), 8);
    assert!(rejected.iter().all(|p| p.end == PoolEnd::NotApplied));
    assert!(rejected
        .iter()
        .all(|p| p.ended_by.as_deref() == Some("prog")));
    assert_eq!(w.states["conc"].barrier_end(), None);
    assert_eq!(w.pool("adlo", 4).end, PoolEnd::NotApplied);
    for slot in 4..8 {
        assert_eq!(w.pool("prog", slot).applied_hp, 18_925.0);
        assert_eq!(w.taken("h", slot), 1_075.0);
    }
}

// ─── Coexistence and drain order ────────────────────────────────────────────

#[test]
fn barriers_without_a_shared_slot_coexist_and_drain_by_priority() {
    // Galvanize 28,387 (cast at 0, priority 23, until 30) and the tank's
    // 15% x 200,000 = 30,000 (cast at 5, priority 19, until 35).
    let mits = [
        cast("adlo", "s2", "a.adloquium", 0.0, &["s4"]),
        cast("shake", "s1", "a.shake", 5.0, &[]),
    ];
    let w = walk(&mits, &[("h", 8.0, 40_000.0, &["s4"])]);
    // The lower priority drains first although it was applied later and expires
    // later: 30,000 gone, then 10,000 out of the Galvanize.
    let shake = w.pool("shake", 4);
    assert_eq!(shake.applied_hp, 30_000.0);
    assert_eq!((shake.end, shake.ended_at), (PoolEnd::Consumed, 8.0));
    assert_eq!(w.pool("adlo", 4).end, PoolEnd::Expired);
    assert_eq!(w.taken("h", 4), 0.0);
    assert_eq!(w.shields_after("h", 4), 18_387.0);
}

#[test]
fn three_coexisting_statuses_drain_in_priority_order() {
    // Cast in the reverse of their drain order.
    let mits = [
        cast("cat", "s2", "a.catalyze", 0.0, &["s4"]),
        cast("diff", "s3", "a.differential", 1.0, &["s4"]),
        cast("galv", "s2", "a.adloquium", 2.0, &["s4"]),
    ];
    // Exactly the first two: 2 x 28,387.
    let w = walk(&mits, &[("h", 5.0, 56_774.0, &["s4"])]);
    assert_eq!(w.taken("h", 4), 0.0);
    assert_eq!(w.shields_after("h", 4), 28_387.0);
    assert_eq!(w.pool("galv", 4).end, PoolEnd::Consumed);
    assert_eq!(w.pool("diff", 4).end, PoolEnd::Consumed);
    let last = w.pool("cat", 4);
    assert_eq!((last.end, last.ended_at), (PoolEnd::Expired, 30.0));
}

#[test]
fn a_recast_of_a_slotless_status_refreshes_it() {
    let mits = [
        cast("first", "s2", "a.catalyze", 0.0, &["s4"]),
        cast("second", "s2", "a.catalyze", 10.0, &["s4"]),
    ];
    let w = walk(&mits, &[("h", 35.0, 10_000.0, &["s4"])]);
    let first = w.pool("first", 4);
    assert_eq!((first.end, first.ended_at), (PoolEnd::Replaced, 10.0));
    assert_eq!(first.ended_by.as_deref(), Some("second"));
    // The second runs until 40.
    assert_eq!(w.taken("h", 4), 0.0);
}

#[test]
fn equal_priorities_drain_oldest_applied_first() {
    // Two default statuses (no explicit status): the 30,000 cast at 50 drains
    // before the 20,000 cast at 55, although the latter expires sooner (65).
    let a = cast("a", "s6", "synth.self_shield_30", 50.0, &[]);
    let b = cast("b", "s6", "synth.self_shield_20", 55.0, &[]);
    let hits: [Hit<'_>; 2] = [("h1", 60.0, 25_000.0, &[]), ("h2", 68.0, 25_000.0, &[])];
    let types: Vec<MitigationType> = TYPES.values().into_iter().cloned().collect();
    let w = walk_on(&[a, b], &hits, &types, &roster());
    assert_eq!(w.taken("h1", 6), 0.0);
    assert_eq!(w.shields_after("h1", 6), 25_000.0);
    // At 68 the untouched 20,000 ran out at 65; 5,000 of the older pool is left.
    assert_eq!(w.taken("h2", 6), 20_000.0);
    assert_eq!(w.pool("b", 6).end, PoolEnd::Expired);
    assert_eq!(w.pool("a", 6).end, PoolEnd::Consumed);
}

// ─── Pool outcomes ──────────────────────────────────────────────────────────

#[test]
fn an_area_barrier_ends_when_its_last_pool_ends() {
    let mits = [cast("conc", "s2", "a.concitation", 0.0, &[])];
    let hits: [Hit<'_>; 2] = [
        ("h1", 4.0, 30_000.0, &["s4"]),
        ("h2", 9.0, 30_000.0, &["s5"]),
    ];
    let w = walk(&mits, &hits);
    let state = &w.states["conc"];
    assert_eq!(state.pools.len(), 8);
    assert_eq!(w.pool("conc", 4).ended_at, 4.0);
    assert_eq!(w.pool("conc", 5).ended_at, 9.0);
    // Six pools were never hit and run their 30 seconds.
    assert_eq!(state.barrier_end(), Some(30.0));
    assert!(!state.barrier_ended_by_damage());

    let single = [cast("adlo", "s2", "a.adloquium", 0.0, &["s4"])];
    let w = walk(&single, &[("h", 4.0, 30_000.0, &["s4"])]);
    assert_eq!(w.states["adlo"].barrier_end(), Some(4.0));
    assert!(w.states["adlo"].barrier_ended_by_damage());
}

#[test]
fn what_a_hit_leaves_in_a_pool_carries_to_later_hits() {
    let mits = [cast("adlo", "s2", "a.adloquium", 0.0, &["s4"])];
    let hits: [Hit<'_>; 3] = [
        ("h1", 2.0, 10_000.0, &["s4"]),
        ("h2", 4.0, 10_000.0, &["s4"]),
        ("h3", 6.0, 10_000.0, &["s4"]),
    ];
    let w = walk(&mits, &hits);
    assert_eq!(w.shields_after("h1", 4), 18_387.0);
    assert_eq!(w.shields_after("h2", 4), 8_387.0);
    // 10,000 - 8,387 reaches HP.
    assert_eq!(w.taken("h3", 4), 1_613.0);
    let pool = w.pool("adlo", 4);
    assert_eq!((pool.end, pool.ended_at), (PoolEnd::Consumed, 6.0));
    assert!(pool.breaks.is_empty());
}

#[test]
fn a_used_up_barrier_leaves_the_rest_of_the_instance_running() {
    // 10% mitigation for 20 seconds with a 300-potency barrier (15,771).
    let types = vec![MitigationType {
        mitigation_per_type: all(10.0),
        barrier: Some(Barrier::potency(300.0)),
        ..mt(
            "a.holos",
            "a.holos",
            Job::SGE,
            120.0,
            20.0,
            MitAffects::Party,
        )
    }];
    let mits = [cast("holos", "s3", "a.holos", 0.0, &[])];
    let hits: [Hit<'_>; 2] = [("h1", 2.0, 100_000.0, &[]), ("h2", 10.0, 100_000.0, &[])];
    let w = walk_on(&mits, &hits, &types, &roster_200k());
    // 100,000 x 0.9 = 90,000; the barrier takes 15,771 of it and is gone.
    assert_eq!(w.taken("h1", 4), 74_229.0);
    assert_eq!(w.pool("holos", 4).end, PoolEnd::Consumed);
    // The mitigation still applies at 10.
    assert_eq!(w.taken("h2", 4), 90_000.0);
}

#[test]
fn a_consumed_pool_is_recorded_as_removed_by_the_consumer() {
    let coat = cast("coat", "s6", "synth.tempera_coat", 50.0, &[]);
    let grassa = cast("grassa", "s6", "synth.tempera_grassa", 55.0, &[]);
    let types: Vec<MitigationType> = TYPES.values().into_iter().cloned().collect();
    let w = walk_on(&[coat, grassa], &[], &types, &roster());
    let pool = w.pool("coat", 6);
    assert_eq!((pool.end, pool.ended_at), (PoolEnd::Removed, 55.0));
    assert_eq!(pool.ended_by.as_deref(), Some("grassa"));
    assert_eq!(
        w.states["grassa"].consumed_from_instance_id.as_deref(),
        Some("coat")
    );
}

#[test]
fn only_the_casters_own_pool_counts_as_absorbed() {
    // The party pool is 10% of each recipient's 100,000 HP.
    let mits = [
        cast("coat", "s6", "synth.tempera_coat", 50.0, &[]),
        cast("grassa", "s6", "synth.tempera_grassa", 55.0, &[]),
    ];
    let types: Vec<MitigationType> = TYPES.values().into_iter().cloned().collect();
    let cooldown_of_coat = |hits: &[Hit<'_>]| {
        let w = walk_on(&mits, hits, &types, &roster());
        let cd = effective_cooldown_seconds(
            &mits[0],
            &TYPES.tempera_coat,
            &mits,
            &lookup_in!(&types),
            &w.states,
        );
        (w.states["grassa"].absorbed_at, cd)
    };
    // Another slot's pool is drained: nothing for the caster.
    assert_eq!(
        cooldown_of_coat(&[("h", 58.0, 30_000.0, &["s5"])]),
        (None, 120.0)
    );
    // The caster's own pool is drained: 120 - 30.
    assert_eq!(
        cooldown_of_coat(&[("h", 58.0, 30_000.0, &["s6"])]),
        (Some(58.0), 90.0)
    );
}

#[test]
fn a_caster_outside_the_slot_limit_never_counts_as_absorbed() {
    let grassa = MitigationInstance {
        only_slot_ids: Some(strings(&["s5"])),
        ..cast("grassa", "s6", "synth.tempera_grassa", 55.0, &[])
    };
    let types: Vec<MitigationType> = TYPES.values().into_iter().cloned().collect();
    let w = walk_on(&[grassa], &[("h", 58.0, 30_000.0, &[])], &types, &roster());
    assert_eq!(w.pool("grassa", 5).end, PoolEnd::Consumed);
    assert_eq!(w.states["grassa"].absorbed_at, None);
}

// ─── Renewing barriers ──────────────────────────────────────────────────────

#[test]
fn a_renewing_barrier_comes_back_until_its_renewals_are_used() {
    let mits = [cast("haima", "s3", "a.haima", 0.0, &["s4"])];
    let hits: [Hit<'_>; 7] = [
        ("h1", 2.0, 20_000.0, &["s4"]),
        ("h2", 4.0, 20_000.0, &["s4"]),
        ("h3", 6.0, 20_000.0, &["s4"]),
        ("h4", 8.0, 20_000.0, &["s4"]),
        ("h5", 10.0, 20_000.0, &["s4"]),
        ("h6", 12.0, 20_000.0, &["s4"]),
        ("h7", 14.0, 20_000.0, &["s4"]),
    ];
    let w = walk(&mits, &hits);
    // The first shield and five renewals each absorb 15,771 of 20,000.
    for h in ["h1", "h2", "h3", "h4", "h5", "h6"] {
        assert_eq!(w.taken(h, 4), 4_229.0, "{h}");
    }
    assert_eq!(w.taken("h7", 4), 20_000.0);
    let pool = w.pool("haima", 4);
    assert_eq!(pool.applied_hp, 15_771.0);
    assert_eq!(pool.breaks, [2.0, 4.0, 6.0, 8.0, 10.0, 12.0]);
    assert_eq!((pool.end, pool.ended_at), (PoolEnd::Consumed, 12.0));
    assert_eq!(pool.stacks_left, 0);
    assert!(w.states["haima"].barrier_ended_by_damage());
}

#[test]
fn a_renewing_barrier_stops_renewing_when_its_window_is_over() {
    let mits = [cast("haima", "s3", "a.haima", 0.0, &["s4"])];
    let hits: [Hit<'_>; 3] = [
        ("h1", 2.0, 20_000.0, &["s4"]),
        ("h2", 16.0, 20_000.0, &["s4"]),
        ("h3", 16.5, 20_000.0, &["s4"]),
    ];
    let w = walk(&mits, &hits);
    // The renewal at 2 does not restart the 15-second timer: the status is gone
    // at 15, so the hit at 16 meets nothing.
    assert_eq!(w.taken("h2", 4), 20_000.0);
    assert_eq!(w.taken("h3", 4), 20_000.0);
    let pool = w.pool("haima", 4);
    assert_eq!(pool.breaks, [2.0]);
    assert_eq!((pool.end, pool.ended_at), (PoolEnd::Expired, 15.0));
    assert_eq!(pool.stacks_left, 4);
}

#[test]
fn a_renewed_shield_runs_out_on_the_timer_of_the_cast() {
    let mits = [cast("haima", "s3", "a.haima", 0.0, &["s4"])];
    let hits: [Hit<'_>; 3] = [
        ("h1", 10.0, 20_000.0, &["s4"]),
        ("h2", 14.0, 10_000.0, &["s4"]),
        ("h3", 16.0, 20_000.0, &["s4"]),
    ];
    let w = walk(&mits, &hits);
    // Renewed at 10, still the same 15 s timer: it absorbs at 14 and is gone at 15.
    assert_eq!(w.taken("h2", 4), 0.0);
    assert_eq!(w.taken("h3", 4), 20_000.0);
    let pool = w.pool("haima", 4);
    assert_eq!((pool.end, pool.ended_at), (PoolEnd::Expired, 15.0));
    assert_eq!(pool.stacks_left, 4);
    assert!(!w.states["haima"].barrier_ended_by_damage());
}

#[test]
fn every_renewed_shield_has_the_size_of_the_first() {
    // +20% healing on s4 from 0 to 10; the cast at 5 is 300 x 1.2 = 360 potency.
    let mits = [
        cast("krasis", "s3", "a.krasis", 0.0, &["s4"]),
        cast("haima", "s3", "a.haima", 5.0, &["s4"]),
    ];
    let hits: [Hit<'_>; 2] = [
        ("h1", 12.0, 20_000.0, &["s4"]),
        ("h2", 13.0, 10_000.0, &["s4"]),
    ];
    let w = walk(&mits, &hits);
    assert_eq!(w.pool("haima", 4).applied_hp, 18_925.0);
    assert_eq!(w.taken("h1", 4), 1_075.0);
    // The modifier ended at 10; the shield renewed at 12 is still 18,925.
    assert_eq!(w.shields_after("h2", 4), 8_925.0);
}

#[test]
fn an_area_renewing_barrier_counts_per_recipient() {
    let mits = [cast("pan", "s3", "a.panhaima", 0.0, &[])];
    let hits: [Hit<'_>; 3] = [
        ("h1", 2.0, 20_000.0, &["s4", "s5"]),
        ("h2", 4.0, 20_000.0, &["s4"]),
        ("h3", 6.0, 20_000.0, &["s4"]),
    ];
    let w = walk(&mits, &hits);
    // 20,000 - 10,514 on each target.
    assert_eq!(w.taken("h1", 4), 9_486.0);
    assert_eq!(w.taken("h1", 5), 9_486.0);
    assert_eq!(w.pool("pan", 4).breaks.len(), 3);
    assert_eq!(w.pool("pan", 4).stacks_left, 2);
    assert_eq!(w.pool("pan", 5).breaks.len(), 1);
    assert_eq!(w.pool("pan", 5).stacks_left, 4);
    assert_eq!(w.pool("pan", 6).breaks.len(), 0);
    assert_eq!(w.pool("pan", 6).stacks_left, 5);
}

#[test]
fn a_shield_comes_back_only_after_every_hit_of_that_second() {
    let mits = [cast("haima", "s3", "a.haima", 0.0, &["s4"])];
    let hits: [Hit<'_>; 3] = [
        ("h1", 2.0, 20_000.0, &["s4"]),
        ("h2", 2.0, 20_000.0, &["s4"]),
        ("h3", 4.0, 10_000.0, &["s4"]),
    ];
    let w = walk(&mits, &hits);
    assert_eq!(w.taken("h1", 4), 4_229.0);
    // The second hit of the second meets no shield of this cast.
    assert_eq!(w.taken("h2", 4), 20_000.0);
    assert_eq!(w.shields_after("h2", 4), 0.0);
    // The renewal followed: 15,771 - 10,000 is left at 4.
    assert_eq!(w.taken("h3", 4), 0.0);
    assert_eq!(w.shields_after("h3", 4), 5_771.0);
    let pool = w.pool("haima", 4);
    assert_eq!(pool.breaks, [2.0]);
    assert_eq!(pool.stacks_left, 4);
}

#[test]
fn a_shield_that_breaks_at_the_last_hit_is_still_renewed() {
    let mits = [cast("haima", "s3", "a.haima", 0.0, &["s4"])];
    let w = walk(&mits, &[("h", 2.0, 20_000.0, &["s4"])]);
    let pool = w.pool("haima", 4);
    assert_eq!(pool.breaks, [2.0]);
    assert_eq!((pool.end, pool.ended_at), (PoolEnd::Expired, 15.0));
    assert_eq!(pool.stacks_left, 4);
}
