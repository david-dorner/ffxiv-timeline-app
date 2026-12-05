//! Part of the `damage` tests (see `mod.rs` for the shared fixtures): critical
//! heals, casts that end pools and casts that copy one.
//!
//! Every slot has 200,000 HP and the default Mind (6,490), so one potency is
//! 52.569 HP: 540 potency = 28,387.26 HP, 360 = 18,924.84. A critical heal is
//! 1.6 times that: 45,419.62 -> 45,420 and 30,279.74 -> 30,280.

use super::barrier_status::{barrier_type, cast, roster_200k, status, walk_on, Hit, Walked};
use super::*;
use crate::domain::damage::{PoolEnd, PoolOutcome};
use crate::domain::types::{
    BarrierStatus, HealDirection, HealModifier, Prime, PrimeEffect, RemovesPools, SpreadsPool,
};

// ─── Fixtures ───────────────────────────────────────────────────────────────

const HEALER_GCD: &str = "healer_gcd";

fn galvanize() -> BarrierStatus {
    status("galvanize", 23, Some(HEALER_GCD), 1)
}

/// Scholar-shaped barriers with their crit rules, the prime that forces a
/// critical, a healing modifier on the caster's GCDs, a Sage-shaped barrier with
/// its second status, a cast that ends the Sage barriers and a cast that copies
/// Galvanize. s2 and s7 cast the Scholar ones, s3 and s6 the Sage ones.
fn types() -> Vec<MitigationType> {
    use MitAffects::{Party, Self_, TargetOrSelf};
    vec![
        MitigationType {
            gcd: true,
            ..barrier_type(
                "c.adloquium",
                TargetOrSelf,
                30.0,
                Barrier::potency(540.0)
                    .with_status(galvanize())
                    .with_crit(Some(status("catalyze", 25, None, 0))),
            )
        },
        MitigationType {
            gcd: true,
            ..barrier_type(
                "c.concitation",
                Party,
                30.0,
                Barrier::potency(360.0)
                    .with_status(galvanize())
                    .with_crit(None),
            )
        },
        MitigationType {
            primes: vec![Prime {
                targets: strings(&["c.adloquium", "c.concitation"]),
                effect: PrimeEffect::ForceCrit,
                base_form_only: true,
            }],
            ..mt("c.recitation", "c.recitation", Job::SCH, 90.0, 15.0, Self_)
        },
        MitigationType {
            heal_modifier: Some(HealModifier {
                direction: HealDirection::Given,
                pct: 20.0,
                gcd_only: true,
            }),
            ..mt(
                "c.dissipation",
                "c.dissipation",
                Job::SCH,
                180.0,
                30.0,
                Self_,
            )
        },
        barrier_type(
            "c.e_diagnosis",
            TargetOrSelf,
            30.0,
            Barrier::potency(540.0)
                .with_status(status("eukrasian_diagnosis", 4, Some(HEALER_GCD), 2))
                .with_crit(Some(status("differential_diagnosis", 24, None, 0))),
        ),
        MitigationType {
            removes_pools: Some(RemovesPools {
                statuses: strings(&["eukrasian_diagnosis", "eukrasian_prognosis"]),
            }),
            ..mt("c.pepsis", "c.pepsis", Job::SGE, 30.0, 0.0, Party)
        },
        MitigationType {
            spreads_pool: Some(SpreadsPool {
                status: galvanize(),
            }),
            ..mt(
                "c.deployment",
                "c.deployment",
                Job::SCH,
                90.0,
                0.0,
                TargetOrSelf,
            )
        },
        // No crit rule: a potency barrier and a max-HP one.
        barrier_type(
            "c.plain_potency",
            TargetOrSelf,
            30.0,
            Barrier::potency(500.0).with_status(status("plain", 12, None, 0)),
        ),
        barrier_type("c.plain_pct", TargetOrSelf, 30.0, Barrier::max_hp_pct(10.0)),
    ]
}

fn walk(mits: &[MitigationInstance], hits: &[Hit<'_>]) -> Walked {
    walk_on(mits, hits, &types(), &roster_200k())
}

fn critical(m: MitigationInstance) -> MitigationInstance {
    MitigationInstance { crit: true, ..m }
}

/// The pool of status `key` that instance `id` put (or tried to put) on `slot`.
fn pool_of<'w>(w: &'w Walked, id: &str, key: &str, slot: usize) -> Option<&'w PoolOutcome> {
    w.states
        .get(id)?
        .pools
        .iter()
        .find(|p| p.slot_index == slot && p.status_key == key)
}

fn pool_count(w: &Walked, id: &str) -> usize {
    w.states.get(id).map_or(0, |s| s.pools.len())
}

// ─── Critical heals ─────────────────────────────────────────────────────────

#[test]
fn a_forced_critical_enlarges_the_barrier_and_adds_a_second_pool_on_the_target() {
    let mits = [
        cast("recitation", "s2", "c.recitation", 0.0, &[]),
        cast("adlo", "s2", "c.adloquium", 1.0, &["s4"]),
    ];
    let w = walk(&mits, &[]);
    // 540 x 52.569 x 1.6 = 45,419.62.
    let main = pool_of(&w, "adlo", "galvanize", 4).expect("Galvanize on the target");
    let extra = pool_of(&w, "adlo", "catalyze", 4).expect("Catalyze on the target");
    assert_eq!(main.applied_hp, 45_420.0);
    assert_eq!(extra.applied_hp, 45_420.0);
    assert_eq!((extra.applied_at, extra.ended_at), (1.0, 31.0));
    assert_eq!(extra.end, PoolEnd::Expired);
    // The critical multiplier is not a healing modifier.
    assert_eq!(main.heal_multiplier, 1.0);
    // Target only: two pools in all.
    assert_eq!(pool_count(&w, "adlo"), 2);
}

#[test]
fn a_critical_area_cast_is_larger_on_everyone_and_adds_nothing_else() {
    let mits = [critical(cast("conc", "s2", "c.concitation", 0.0, &[]))];
    let w = walk(&mits, &[]);
    // 360 x 52.569 x 1.6 = 30,279.74.
    assert_eq!(pool_count(&w, "conc"), 8);
    for slot in 0..8 {
        assert_eq!(
            pool_of(&w, "conc", "galvanize", slot).map(|p| p.applied_hp),
            Some(30_280.0)
        );
    }
}

#[test]
fn a_critical_stacks_with_a_healing_modifier_in_one_product() {
    let mits = [
        cast("dissipation", "s2", "c.dissipation", 0.0, &[]),
        critical(cast("adlo", "s2", "c.adloquium", 2.0, &["s4"])),
    ];
    let w = walk(&mits, &[]);
    // 28,387.26 x 1.2 x 1.6 = 54,503.54, rounded once.
    let main = pool_of(&w, "adlo", "galvanize", 4).unwrap();
    assert_eq!(main.applied_hp, 54_504.0);
    assert_eq!(main.heal_multiplier, 1.2);
    assert_eq!(
        pool_of(&w, "adlo", "catalyze", 4).map(|p| p.applied_hp),
        Some(54_504.0)
    );
}

#[test]
fn the_declared_critical_works_without_a_prime_and_a_plain_cast_is_not_critical() {
    let mits = [
        critical(cast("crit", "s2", "c.adloquium", 0.0, &["s4"])),
        cast("plain", "s2", "c.adloquium", 0.0, &["s5"]),
    ];
    let w = walk(&mits, &[]);
    assert_eq!(pool_count(&w, "crit"), 2);
    assert_eq!(
        pool_of(&w, "crit", "galvanize", 4).unwrap().applied_hp,
        45_420.0
    );
    assert_eq!(pool_count(&w, "plain"), 1);
    assert_eq!(
        pool_of(&w, "plain", "galvanize", 5).unwrap().applied_hp,
        28_387.0
    );
}

#[test]
fn the_critical_flag_changes_nothing_on_a_type_without_a_crit_rule() {
    let mits = [
        critical(cast("potency", "s2", "c.plain_potency", 0.0, &["s4"])),
        critical(cast("pct", "s2", "c.plain_pct", 0.0, &["s5"])),
    ];
    let w = walk(&mits, &[]);
    // 500 x 52.569 = 26,284.5 -> 26,285; 10% of 200,000.
    assert_eq!(pool_count(&w, "potency"), 1);
    assert_eq!(w.pool("potency", 4).applied_hp, 26_285.0);
    assert_eq!(pool_count(&w, "pct"), 1);
    assert_eq!(w.pool("pct", 5).applied_hp, 20_000.0);
}

#[test]
fn the_second_pool_is_applied_even_where_the_first_is_kept_out() {
    // A critical Galvanize (45,420) stands; a later critical cast of the same
    // size is not larger, so its Galvanize is kept out. Its Catalyze has no slot
    // and refreshes the one standing.
    let mits = [
        critical(cast("first", "s2", "c.adloquium", 0.0, &["s4"])),
        critical(cast("second", "s2", "c.adloquium", 5.0, &["s4"])),
    ];
    let w = walk(&mits, &[]);
    assert_eq!(
        pool_of(&w, "second", "galvanize", 4).unwrap().end,
        PoolEnd::NotApplied
    );
    let old = pool_of(&w, "first", "catalyze", 4).unwrap();
    assert_eq!((old.end, old.ended_at), (PoolEnd::Replaced, 5.0));
    let new = pool_of(&w, "second", "catalyze", 4).unwrap();
    assert_eq!((new.end, new.ended_at), (PoolEnd::Expired, 35.0));
}

// ─── Ending the caster's pools ──────────────────────────────────────────────

#[test]
fn a_removing_cast_ends_the_listed_status_and_leaves_the_second_pool() {
    let mits = [
        critical(cast("diag", "s3", "c.e_diagnosis", 0.0, &["s4"])),
        cast("pepsis", "s3", "c.pepsis", 5.0, &[]),
    ];
    let w = walk(&mits, &[("h", 6.0, 50_000.0, &["s4"])]);
    let removed = pool_of(&w, "diag", "eukrasian_diagnosis", 4).unwrap();
    assert_eq!(removed.applied_hp, 45_420.0);
    assert_eq!((removed.end, removed.ended_at), (PoolEnd::Removed, 5.0));
    assert_eq!(removed.ended_by.as_deref(), Some("pepsis"));
    assert_eq!(w.states["pepsis"].pool_action_count, Some(1));
    // The second status is a different one: 50,000 - 45,420 = 4,580.
    let kept = pool_of(&w, "diag", "differential_diagnosis", 4).unwrap();
    assert_eq!(kept.applied_hp, 45_420.0);
    assert_eq!((kept.end, kept.ended_at), (PoolEnd::Consumed, 6.0));
    assert_eq!(w.taken("h", 4), 4_580.0);
}

#[test]
fn a_removing_cast_ends_its_caster_s_pools_on_every_recipient_and_nobody_else_s() {
    let mits = [
        cast("mine-a", "s3", "c.e_diagnosis", 0.0, &["s4"]),
        cast("mine-b", "s3", "c.e_diagnosis", 2.5, &["s5"]),
        cast("theirs", "s6", "c.e_diagnosis", 0.0, &["s7"]),
        cast("pepsis", "s3", "c.pepsis", 5.0, &[]),
    ];
    let w = walk(&mits, &[]);
    assert_eq!(w.pool("mine-a", 4).end, PoolEnd::Removed);
    assert_eq!(w.pool("mine-b", 5).end, PoolEnd::Removed);
    let theirs = w.pool("theirs", 7);
    assert_eq!((theirs.end, theirs.ended_at), (PoolEnd::Expired, 30.0));
    assert_eq!(w.states["pepsis"].pool_action_count, Some(2));
}

#[test]
fn a_removing_cast_with_nothing_to_remove_reports_no_action() {
    let mits = [
        // A pool of another caster and a pool that ran out before the cast.
        cast("theirs", "s6", "c.e_diagnosis", 0.0, &["s7"]),
        cast("gone", "s3", "c.e_diagnosis", 0.0, &["s4"]),
        cast("pepsis", "s3", "c.pepsis", 31.0, &[]),
    ];
    let w = walk(&mits, &[]);
    assert!(w
        .states
        .get("pepsis")
        .is_none_or(|s| s.pool_action_count.is_none()));
    assert_eq!(w.pool("gone", 4).end, PoolEnd::Expired);
}

// ─── Copying a pool to the other slots ──────────────────────────────────────

#[test]
fn a_spreading_cast_copies_what_is_left_of_the_pool_with_its_expiry() {
    let mits = [
        cast("recitation", "s2", "c.recitation", 0.0, &[]),
        cast("adlo", "s2", "c.adloquium", 1.0, &["s4"]),
        cast("deploy", "s2", "c.deployment", 5.0, &["s4"]),
    ];
    let hits: [Hit<'_>; 2] = [("h1", 3.0, 20_000.0, &["s4"]), ("h2", 6.0, 30_000.0, &[])];
    let w = walk(&mits, &hits);

    // Galvanize drains before Catalyze: 45,420 - 20,000 = 25,420 left.
    assert_eq!(w.taken("h1", 4), 0.0);
    assert_eq!(w.shields_after("h1", 4), 25_420.0 + 45_420.0);

    // Every slot gets 25,420 until 31 (the source was cast at 1), the target
    // included: the barrier moves to the spreading cast. Nobody gets a Catalyze.
    assert_eq!(w.states["deploy"].pool_action_count, Some(8));
    assert_eq!(pool_count(&w, "deploy"), 8);
    for slot in 0..8 {
        let copy = pool_of(&w, "deploy", "galvanize", slot).expect("a copy on the slot");
        assert_eq!(copy.applied_hp, 25_420.0);
        assert_eq!(copy.applied_at, 5.0);
    }

    // 30,000 on everyone at 6. s5: 30,000 - 25,420 = 4,580 to HP.
    assert_eq!(w.taken("h2", 5), 4_580.0);
    let copy = pool_of(&w, "deploy", "galvanize", 5).unwrap();
    assert_eq!((copy.end, copy.ended_at), (PoolEnd::Consumed, 6.0));
    // s4: Galvanize takes 25,420, Catalyze the other 4,580 and keeps 40,840.
    assert_eq!(w.taken("h2", 4), 0.0);
    assert_eq!(w.shields_after("h2", 4), 40_840.0);
    // A tank takes 30,000 x 0.8 = 24,000, all of it absorbed: 1,420 left.
    assert_eq!(w.taken("h2", 0), 0.0);
    assert_eq!(w.shields_after("h2", 0), 1_420.0);
    // The source's Galvanize ended where the spreading cast took it over; the
    // target's copy is the one the hit used up.
    let source = pool_of(&w, "adlo", "galvanize", 4).unwrap();
    assert_eq!((source.end, source.ended_at), (PoolEnd::Spread, 5.0));
    assert_eq!(source.ended_by.as_deref(), Some("deploy"));
    let target_copy = pool_of(&w, "deploy", "galvanize", 4).unwrap();
    assert_eq!(
        (target_copy.end, target_copy.ended_at),
        (PoolEnd::Consumed, 6.0)
    );
    assert_eq!(
        w.states["deploy"].spread_from_instance_id.as_deref(),
        Some("adlo")
    );
}

#[test]
fn an_unhit_copy_runs_out_with_its_source() {
    let mits = [
        cast("adlo", "s2", "c.adloquium", 1.0, &["s4"]),
        cast("deploy", "s2", "c.deployment", 5.0, &["s4"]),
    ];
    let hits: [Hit<'_>; 2] = [
        ("in", 31.0, 10_000.0, &["s5"]),
        ("out", 32.0, 10_000.0, &["s5"]),
    ];
    let w = walk(&mits, &hits);
    let copy = pool_of(&w, "deploy", "galvanize", 5).unwrap();
    assert_eq!(copy.applied_hp, 28_387.0);
    // Still there at 31 (10,000 absorbed), gone at 32.
    assert_eq!(w.taken("in", 5), 0.0);
    assert_eq!(w.taken("out", 5), 10_000.0);
    assert_eq!((copy.end, copy.ended_at), (PoolEnd::Expired, 31.0));
}

#[test]
fn a_spreading_cast_on_a_target_without_the_caster_s_pool_does_nothing() {
    // The target holds a Galvanize, but another Scholar's.
    let mits = [
        cast("theirs", "s7", "c.adloquium", 0.0, &["s4"]),
        cast("deploy", "s2", "c.deployment", 5.0, &["s4"]),
        cast("bare", "s2", "c.deployment", 100.0, &["s5"]),
    ];
    let w = walk(&mits, &[]);
    for id in ["deploy", "bare"] {
        assert_eq!(pool_count(&w, id), 0);
        assert!(w
            .states
            .get(id)
            .is_none_or(|s| s.pool_action_count.is_none()));
    }
}

#[test]
fn a_slot_limit_on_the_spreading_cast_limits_the_copies() {
    let mits = [
        cast("adlo", "s2", "c.adloquium", 0.0, &["s4"]),
        MitigationInstance {
            only_slot_ids: Some(strings(&["s4", "s5", "s6"])),
            ..cast("deploy", "s2", "c.deployment", 5.0, &["s4"])
        },
    ];
    let w = walk(&mits, &[]);
    // The target always takes it, whatever the slot limit says.
    assert_eq!(w.states["deploy"].pool_action_count, Some(3));
    let slots: Vec<usize> = w.states["deploy"]
        .pools
        .iter()
        .map(|p| p.slot_index)
        .collect();
    assert_eq!(slots, vec![4, 5, 6]);
}

#[test]
fn a_copy_meets_a_standing_barrier_like_any_new_pool() {
    // s5 holds a larger Galvanize of its own cast: the copy is kept out there.
    // s6 holds a smaller area one: the copy replaces it.
    let mits = [
        cast("conc", "s2", "c.concitation", 0.0, &[]),
        cast("big", "s7", "c.adloquium", 1.0, &["s5"]),
        cast("adlo", "s2", "c.adloquium", 2.5, &["s4"]),
        cast("deploy", "s2", "c.deployment", 5.0, &["s4"]),
    ];
    let hits: [Hit<'_>; 1] = [("h", 3.0, 5_000.0, &["s4"])];
    let w = walk(&mits, &hits);
    // The source has 28,387 - 5,000 = 23,387 left.
    let kept_out = pool_of(&w, "deploy", "galvanize", 5).unwrap();
    assert_eq!(kept_out.applied_hp, 23_387.0);
    assert_eq!(kept_out.end, PoolEnd::NotApplied);
    assert_eq!(kept_out.ended_by.as_deref(), Some("big"));
    let replaced = pool_of(&w, "conc", "galvanize", 6).unwrap();
    assert_eq!((replaced.end, replaced.ended_at), (PoolEnd::Replaced, 5.0));
    assert_eq!(replaced.ended_by.as_deref(), Some("deploy"));
    // Six of the seven other slots took it, and the target.
    assert_eq!(w.states["deploy"].pool_action_count, Some(7));
}

#[test]
fn copies_end_with_the_spreading_cast_s_early_end_and_not_with_the_source_s() {
    let mut types = types();
    let deployment = types.iter_mut().find(|t| t.id == "c.deployment").unwrap();
    deployment.duration_seconds = 30.0;
    let mits = [
        MitigationInstance {
            end_after_seconds: Some(4.0),
            ..cast("adlo", "s2", "c.adloquium", 0.0, &["s4"])
        },
        MitigationInstance {
            end_after_seconds: Some(5.0),
            ..cast("deploy", "s2", "c.deployment", 2.0, &["s4"])
        },
    ];
    let hits: [Hit<'_>; 2] = [("h1", 5.0, 10_000.0, &[]), ("h2", 7.0, 10_000.0, &[])];
    let w = walk_on(&mits, &hits, &types, &roster_200k());
    // The target's barrier moved to the spreading cast at 2, so the source's early
    // end at 4 does not touch it: the copies on s4 and s5 stand at 5, gone at 7.
    assert_eq!(w.taken("h1", 4), 0.0);
    assert_eq!(w.taken("h1", 5), 0.0);
    assert_eq!(w.taken("h2", 4), 10_000.0);
    assert_eq!(w.taken("h2", 5), 10_000.0);
    let source = pool_of(&w, "adlo", "galvanize", 4).unwrap();
    assert_eq!((source.end, source.ended_at), (PoolEnd::Spread, 2.0));
    for slot in [4, 5] {
        let copy = pool_of(&w, "deploy", "galvanize", slot).unwrap();
        assert_eq!((copy.end, copy.ended_at), (PoolEnd::CutShort, 7.0));
    }
}
