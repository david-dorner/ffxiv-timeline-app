//! Part of the `damage` tests (see `mod.rs` for the shared fixtures): what a
//! resolved cast does to its barrier (forms, primes), barriers sized by the time
//! since the parent's cast, hit counters and markers.
//!
//! Every slot has 200,000 HP and the default Mind (6,490), so one potency is
//! 52.569 HP: 540 potency = 28,387 HP, 648 = 34,065, 432 = 22,710, 360 = 18,925.

use super::barrier_status::{barrier_type, cast, roster_200k, status, walk_on, Hit, Walked};
use super::*;
use crate::domain::damage::PoolEnd;
use crate::domain::types::{
    BarrierStatus, FormBarrier, FormRule, HealDirection, HealModifier, HitCounter, MitForm, Prime,
    PrimeEffect,
};

// ─── Fixtures ───────────────────────────────────────────────────────────────

const HEALER_GCD: &str = "healer_gcd";

fn galvanize() -> BarrierStatus {
    status("galvanize", 23, Some(HEALER_GCD), 1)
}

fn form(name: &str, while_active: &str, barrier: FormBarrier) -> MitForm {
    MitForm {
        when: FormRule::WhileActive(while_active.to_string()),
        name: name.to_string(),
        icon: None,
        barrier,
        cooldown_seconds: None,
        resource_effects: None,
        wiki_url: None,
    }
}

fn replace(barrier: Barrier) -> FormBarrier {
    FormBarrier::Replace(Box::new(barrier))
}

fn prime(targets: &[&str], effect: PrimeEffect, base_form_only: bool) -> Prime {
    Prime {
        targets: strings(targets),
        effect,
        base_form_only,
    }
}

fn received(pct: f64) -> Option<HealModifier> {
    Some(HealModifier {
        direction: HealDirection::Received,
        pct,
        gcd_only: false,
    })
}

/// s2 casts the Scholar-shaped entries, s3 everything else.
fn types() -> Vec<MitigationType> {
    use MitAffects::{Party, Self_, TargetOrSelf};
    let plain = |id: &str, duration: f64| mt(id, id, Job::SCH, 60.0, duration, Self_);
    vec![
        plain("f.seraphism", 20.0),
        MitigationType {
            gcd: true,
            forms: vec![form(
                "Manifestation",
                "f.seraphism",
                replace(Barrier::potency(648.0).with_status(galvanize())),
            )],
            ..barrier_type(
                "f.adloquium",
                TargetOrSelf,
                30.0,
                Barrier::potency(540.0)
                    .with_status(galvanize())
                    .with_crit(Some(status("catalyze", 25, None, 0))),
            )
        },
        MitigationType {
            gcd: true,
            forms: vec![form(
                "Accession",
                "f.seraphism",
                replace(Barrier::potency(432.0).with_status(galvanize())),
            )],
            ..barrier_type(
                "f.concitation",
                Party,
                30.0,
                Barrier::potency(360.0).with_status(galvanize()),
            )
        },
        MitigationType {
            primes: vec![prime(
                &["f.adloquium", "f.concitation"],
                PrimeEffect::ForceCrit,
                true,
            )],
            ..plain("f.recitation", 15.0)
        },
        MitigationType {
            primes: vec![prime(
                &["f.adloquium", "f.concitation"],
                PrimeEffect::NoBarrier,
                false,
            )],
            ..plain("f.emergency", 15.0)
        },
        // The area effect's own +20% healing is what brings 625 potency to 750.
        MitigationType {
            heal_modifier: Some(HealModifier {
                direction: HealDirection::Given,
                pct: 20.0,
                gcd_only: false,
            }),
            ..plain("f.neutral", 20.0)
        },
        // No barrier of its own; one only while the effect above runs.
        MitigationType {
            gcd: true,
            forms: vec![form(
                "Benefic (Neutral)",
                "f.neutral",
                replace(
                    Barrier::potency(625.0)
                        .with_status(status("neutral_sect", 21, None, 0))
                        .lasting(30.0),
                ),
            )],
            ..mt("f.benefic", "f.benefic", Job::AST, 2.5, 15.0, TargetOrSelf)
        },
        // A barrier of its own that one form takes away.
        MitigationType {
            forms: vec![form("Bare", "f.seraphism", FormBarrier::Remove)],
            ..barrier_type(
                "f.veil",
                Party,
                30.0,
                Barrier::potency(200.0).with_status(status("veil", 16, None, 0)),
            )
        },
        MitigationType {
            primes: vec![prime(&["f.e_diagnosis"], PrimeEffect::HealPct(50.0), false)],
            ..plain("f.zoe", 30.0)
        },
        barrier_type(
            "f.e_diagnosis",
            TargetOrSelf,
            30.0,
            Barrier::potency(540.0).with_status(status(
                "eukrasian_diagnosis",
                4,
                Some(HEALER_GCD),
                2,
            )),
        ),
        MitigationType {
            heal_modifier: received(20.0),
            ..mt("f.krasis", "f.krasis", Job::SGE, 60.0, 10.0, TargetOrSelf)
        },
        MitigationType {
            heal_modifier: received(10.0),
            max_hp_buff_pct: Some(10.0),
            ..mt(
                "f.protraction",
                "f.protraction",
                Job::SCH,
                60.0,
                10.0,
                TargetOrSelf,
            )
        },
        // A dance of up to 15s and the finish that ends it; the finish's barrier
        // grows with the time danced.
        mt("f.improv", "f.improv", Job::DNC, 120.0, 15.0, Party),
        MitigationType {
            gated_by: Some("f.improv".to_string()),
            ends_parent: true,
            ..barrier_type(
                "f.finish",
                Party,
                0.0,
                Barrier::max_hp_pct(5.0)
                    .scaled_by_elapsed(3.0, &[5.0, 6.0, 7.0, 8.0, 10.0])
                    .lasting(30.0),
            )
        },
        // Five stacks, at most one per second, and the cast that ends it early.
        MitigationType {
            hit_counter: Some(HitCounter {
                stacks: 5,
                min_interval_seconds: 1.0,
            }),
            ..mt("f.bell", "f.bell", Job::WHM, 180.0, 20.0, Self_)
        },
        MitigationType {
            gated_by: Some("f.bell".to_string()),
            ends_parent: true,
            ..mt("f.bell_end", "f.bell_end", Job::WHM, 1.0, 0.0, Self_)
        },
        barrier_type("f.self_shield", Self_, 30.0, Barrier::max_hp_pct(10.0)),
    ]
}

fn walk(mits: &[MitigationInstance], hits: &[Hit<'_>]) -> Walked {
    walk_on(mits, hits, &types(), &roster_200k())
}

fn child(parent: &str, m: MitigationInstance) -> MitigationInstance {
    MitigationInstance {
        parent_instance_id: Some(parent.to_string()),
        ..m
    }
}

fn pool_count(w: &Walked, id: &str) -> usize {
    w.states.get(id).map_or(0, |s| s.pools.len())
}

// ─── Forms ──────────────────────────────────────────────────────────────────

#[test]
fn a_form_replaces_the_barrier_and_the_slot_rule_still_holds() {
    let casts = |seraphism_at: f64| {
        [
            cast("seraphism", "s2", "f.seraphism", seraphism_at, &[]),
            cast("adlo", "s2", "f.adloquium", 3.0, &["s4"]),
            cast("conc", "s2", "f.concitation", 6.0, &[]),
            cast("late", "s2", "f.adloquium", 21.0, &["s5"]),
        ]
    };
    let w = walk(&casts(0.0), &[]);
    // 648 potency on the target until 33.
    let manifestation = w.pool("adlo", 4);
    assert_eq!(manifestation.applied_hp, 34_065.0);
    assert_eq!(manifestation.ended_at, 33.0);
    // 432 potency elsewhere until 36; not larger than what stands on the target.
    assert_eq!(w.pool("conc", 5).applied_hp, 22_710.0);
    assert_eq!(w.pool("conc", 6).ended_at, 36.0);
    assert_eq!(w.pool("conc", 4).end, PoolEnd::NotApplied);
    // After the effect the cast is the plain one: 28,387 is larger than 22,710.
    let late = w.pool("late", 5);
    assert_eq!((late.applied_hp, late.ended_at), (28_387.0, 51.0));
    let replaced = w.pool("conc", 5);
    assert_eq!((replaced.end, replaced.ended_at), (PoolEnd::Replaced, 21.0));

    // With the effect somewhere else every cast is the plain one.
    let w = walk(&casts(30.0), &[]);
    assert_eq!(w.pool("adlo", 4).applied_hp, 28_387.0);
    assert_eq!(w.pool("conc", 5).applied_hp, 18_925.0);
    assert_eq!(w.pool("conc", 4).end, PoolEnd::NotApplied);
    assert_eq!(w.pool("conc", 5).end, PoolEnd::Replaced);
    assert_eq!(w.pool("late", 5).applied_hp, 28_387.0);
}

#[test]
fn a_type_without_a_barrier_gets_one_from_its_form_only() {
    let mits = [
        cast("neutral", "s3", "f.neutral", 0.0, &[]),
        cast("b1", "s3", "f.benefic", 2.0, &["s4"]),
        cast("b2", "s3", "f.benefic", 5.0, &["s4"]),
        cast("b3", "s3", "f.benefic", 8.0, &["s4"]),
        cast("galvanize", "s2", "f.adloquium", 9.0, &["s4"]),
        cast("b4", "s3", "f.benefic", 25.0, &["s4"]),
    ];
    let w = walk(&mits, &[]);
    // 625 x 1.2 = 750 potency = 39,426.75. Same status, no slot: the newest
    // replaces the one before.
    for id in ["b1", "b2", "b3"] {
        assert_eq!(w.pool(id, 4).applied_hp, 39_427.0);
        assert_eq!(w.pool(id, 4).status_key, "neutral_sect");
    }
    assert_eq!(
        (w.pool("b1", 4).end, w.pool("b1", 4).ended_at),
        (PoolEnd::Replaced, 5.0)
    );
    assert_eq!(
        (w.pool("b2", 4).end, w.pool("b2", 4).ended_at),
        (PoolEnd::Replaced, 8.0)
    );
    // The barrier's own 30 seconds, next to a barrier of the shared slot.
    assert_eq!(
        (w.pool("b3", 4).end, w.pool("b3", 4).ended_at),
        (PoolEnd::Expired, 38.0)
    );
    assert_eq!(w.pool("galvanize", 4).end, PoolEnd::Expired);
    // Outside the effect the cast has no barrier.
    assert_eq!(pool_count(&w, "b4"), 0);
}

#[test]
fn a_form_can_take_the_barrier_away() {
    let mits = [
        cast("seraphism", "s2", "f.seraphism", 0.0, &[]),
        cast("during", "s2", "f.veil", 5.0, &[]),
        cast("after", "s2", "f.veil", 40.0, &[]),
    ];
    let w = walk(&mits, &[]);
    assert_eq!(pool_count(&w, "during"), 0);
    assert_eq!(pool_count(&w, "after"), 8);
}

// ─── Primes ─────────────────────────────────────────────────────────────────

#[test]
fn a_base_form_only_prime_leaves_the_other_form_alone() {
    let mits = [
        cast("seraphism", "s2", "f.seraphism", 0.0, &[]),
        cast("recitation", "s2", "f.recitation", 1.0, &[]),
        cast("adlo", "s2", "f.adloquium", 3.0, &["s4"]),
    ];
    let w = walk(&mits, &[]);
    // Not critical: one pool of the form's plain size.
    assert_eq!(pool_count(&w, "adlo"), 1);
    assert_eq!(w.pool("adlo", 4).applied_hp, 34_065.0);
}

#[test]
fn a_prime_can_turn_the_barrier_into_healing() {
    // Alone, together with a prime that forces a critical, and on the other form.
    let alone = [
        cast("emergency", "s2", "f.emergency", 0.0, &[]),
        cast("adlo", "s2", "f.adloquium", 2.0, &["s4"]),
        cast("next", "s2", "f.adloquium", 4.5, &["s4"]),
    ];
    let w = walk(&alone, &[("h", 3.0, 10_000.0, &["s4"])]);
    assert_eq!(pool_count(&w, "adlo"), 0);
    assert_eq!(w.taken("h", 4), 10_000.0);
    // The prime is used up: the next cast has its barrier again.
    assert_eq!(w.pool("next", 4).applied_hp, 28_387.0);

    let with_crit = [
        cast("recitation", "s2", "f.recitation", 0.0, &[]),
        cast("emergency", "s2", "f.emergency", 0.0, &[]),
        cast("adlo", "s2", "f.adloquium", 2.0, &["s4"]),
    ];
    assert_eq!(pool_count(&walk(&with_crit, &[]), "adlo"), 0);

    let other_form = [
        cast("seraphism", "s2", "f.seraphism", 0.0, &[]),
        cast("emergency", "s2", "f.emergency", 0.0, &[]),
        cast("adlo", "s2", "f.adloquium", 2.0, &["s4"]),
    ];
    assert_eq!(pool_count(&walk(&other_form, &[]), "adlo"), 0);
}

#[test]
fn a_prime_s_healing_factor_is_one_more_factor_of_the_product() {
    let mits = [
        cast("zoe", "s3", "f.zoe", 0.0, &[]),
        cast("boosted", "s3", "f.e_diagnosis", 2.0, &["s4"]),
        cast("plain", "s3", "f.e_diagnosis", 4.5, &["s5"]),
    ];
    let w = walk(&mits, &[]);
    // 540 x 1.5 = 810 potency = 42,580.89.
    let boosted = w.pool("boosted", 4);
    assert_eq!(boosted.applied_hp, 42_581.0);
    assert_eq!(boosted.heal_multiplier, 1.5);
    assert_eq!(boosted.ended_at, 32.0);
    // Used up by the first cast.
    assert_eq!(w.pool("plain", 5).applied_hp, 28_387.0);

    // On a target with +20% healing received: 540 x 1.5 x 1.2 = 972 potency.
    let mits = [
        cast("krasis", "s3", "f.krasis", 0.0, &["s4"]),
        cast("zoe", "s3", "f.zoe", 0.0, &[]),
        cast("boosted", "s3", "f.e_diagnosis", 2.0, &["s4"]),
    ];
    let w = walk(&mits, &[]);
    assert_eq!(w.pool("boosted", 4).applied_hp, 51_097.0);
}

#[test]
fn healing_received_modifiers_size_a_barrier_on_their_target() {
    // +10% on the target: 540 x 1.1 = 594 potency = 31,225.99.
    let mits = [
        cast("protraction", "s2", "f.protraction", 0.0, &["s4"]),
        cast("adlo", "s2", "f.adloquium", 2.0, &["s4"]),
    ];
    assert_eq!(walk(&mits, &[]).pool("adlo", 4).applied_hp, 31_226.0);
    // +20% on the target: 540 x 1.2 = 648 potency = 34,064.71.
    let mits = [
        cast("krasis", "s3", "f.krasis", 0.0, &["s4"]),
        cast("diag", "s3", "f.e_diagnosis", 2.0, &["s4"]),
    ];
    assert_eq!(walk(&mits, &[]).pool("diag", 4).applied_hp, 34_065.0);
}

// ─── A barrier sized by the time since the parent's cast ────────────────────

#[test]
fn the_barrier_grows_one_step_for_every_three_seconds_of_the_parent() {
    // (finish time, percent of 200,000): floor(elapsed / 3) steps, at most 4.
    for (finish_at, expected) in [
        (101.0, 10_000.0), // 0 steps: 5%
        (107.0, 14_000.0), // floor(7 / 3) = 2: 7%
        (109.0, 16_000.0), // 3: 8%
        (112.0, 20_000.0), // 4: 10%
        (115.0, 20_000.0), // min(4, 5) = 4, on the last second of the dance
    ] {
        let mits = [
            cast("improv", "s5", "f.improv", 100.0, &[]),
            child("improv", cast("finish", "s5", "f.finish", finish_at, &[])),
        ];
        let w = walk(&mits, &[]);
        assert_eq!(pool_count(&w, "finish"), 8, "finish at {finish_at}");
        for slot in [0, 4, 7] {
            let pool = w.pool("finish", slot);
            assert_eq!(pool.applied_hp, expected, "finish at {finish_at}");
            assert_eq!(pool.ended_at, finish_at + 30.0);
        }
        // The dance ends at the finish.
        assert_eq!(
            w.states["improv"].active_seconds,
            Some(finish_at - 100.0),
            "finish at {finish_at}"
        );
    }
}

#[test]
fn without_its_parent_in_the_walk_the_barrier_keeps_its_first_value() {
    let mits = [child(
        "missing",
        cast("finish", "s5", "f.finish", 112.0, &[]),
    )];
    let w = walk(&mits, &[]);
    assert_eq!(w.pool("finish", 4).applied_hp, 10_000.0);
}

// ─── Hit counters ───────────────────────────────────────────────────────────

fn counter(w: &Walked, id: &str) -> (Vec<f64>, Option<f64>) {
    let state = w.states.get(id).cloned().unwrap_or_default();
    (state.counter_hits, state.counter_ended_at)
}

/// Hits of 10,000 on the bell's caster (s3) at the given times.
fn hits_on_caster(times: &[f64]) -> Vec<(String, f64)> {
    times
        .iter()
        .enumerate()
        .map(|(i, t)| (format!("h{i}"), *t))
        .collect()
}

fn walk_bell(mits: &[MitigationInstance], times: &[f64]) -> Walked {
    let named = hits_on_caster(times);
    let hits: Vec<Hit<'_>> = named
        .iter()
        .map(|(id, t)| (id.as_str(), *t, 10_000.0, &["s3"][..]))
        .collect();
    walk(mits, &hits)
}

#[test]
fn a_hit_counter_uses_one_stack_per_hit_at_most_once_a_second() {
    let mits = [cast("bell", "s3", "f.bell", 8.0, &[])];
    let w = walk_bell(&mits, &[10.0, 10.5, 12.0, 14.0, 16.0, 18.0, 19.0]);
    // 10.5 is within a second of 10; the fifth stack goes at 18 and the hit at
    // 19 finds none.
    assert_eq!(
        counter(&w, "bell"),
        (vec![10.0, 12.0, 14.0, 16.0, 18.0], Some(18.0))
    );
}

#[test]
fn hits_outside_the_window_or_on_someone_else_use_no_stack() {
    let mits = [cast("bell", "s3", "f.bell", 8.0, &[])];
    // Before the cast, on its last second, after it.
    let w = walk_bell(&mits, &[7.0, 28.0, 29.0]);
    assert_eq!(counter(&w, "bell"), (vec![28.0], None));
    // A raidwide counts once (for the caster); a hit on another slot does not.
    let hits: [Hit<'_>; 2] = [
        ("rw", 10.0, 10_000.0, &[]),
        ("other", 12.0, 10_000.0, &["s4"]),
    ];
    let w = walk(&mits, &hits);
    assert_eq!(counter(&w, "bell"), (vec![10.0], None));
}

#[test]
fn a_hit_that_barriers_absorb_whole_uses_no_stack() {
    // 10% of 200,000 = 20,000 on the caster: the first hit is absorbed whole,
    // the second breaks through (10,000 left - 15,000).
    let mits = [
        cast("bell", "s3", "f.bell", 8.0, &[]),
        cast("shield", "s3", "f.self_shield", 9.0, &[]),
    ];
    let hits: [Hit<'_>; 2] = [
        ("absorbed", 11.0, 10_000.0, &["s3"]),
        ("through", 13.0, 15_000.0, &["s3"]),
    ];
    let w = walk(&mits, &hits);
    assert_eq!(w.taken("absorbed", 3), 0.0);
    assert_eq!(w.taken("through", 3), 5_000.0);
    assert_eq!(counter(&w, "bell"), (vec![13.0], None));
}

#[test]
fn the_follow_up_ends_the_counting() {
    let mits = [
        cast("bell", "s3", "f.bell", 8.0, &[]),
        child("bell", cast("end", "s3", "f.bell_end", 13.0, &[])),
    ];
    let w = walk_bell(&mits, &[10.0, 12.0, 13.0, 14.0, 16.0]);
    // Two stacks used, three left; the window closed at 13, before the hit there.
    assert_eq!(counter(&w, "bell"), (vec![10.0, 12.0], None));
    assert_eq!(w.states["bell"].active_seconds, Some(5.0));
}

#[test]
fn two_counters_of_one_caster_count_separately() {
    let mits = [
        cast("first", "s3", "f.bell", 0.0, &[]),
        cast("second", "s3", "f.bell", 15.0, &[]),
    ];
    let w = walk_bell(&mits, &[10.0, 16.0, 18.0, 30.0]);
    assert_eq!(counter(&w, "first"), (vec![10.0, 16.0, 18.0], None));
    assert_eq!(counter(&w, "second"), (vec![16.0, 18.0, 30.0], None));
}
