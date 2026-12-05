//! Part of the `damage` tests (see `mod.rs` for the fixtures): potency barrier
//! sizing (Mind, healing modifiers, basis, lifetime), the damage taken
//! with those barriers, and the GCD footprint. The types here are synthetic
//! stand-ins shaped like real entries.

use std::collections::HashMap;
use std::sync::LazyLock;

use super::*;
use crate::domain::damage::{
    compute_damage_timeline, effective_bar_footprint_seconds, MitInstanceState,
};
use crate::domain::test_support::standard_roster;
use crate::domain::types::{HealDirection, HealModifier};

// ─── Fixtures ───────────────────────────────────────────────────────────────

/// Standard roster with explicit HP: tanks (s0, s1) 325,000, everyone else
/// 205,000. Healers have no Mind set (default).
fn hp_roster() -> Roster {
    let mut r = standard_roster();
    for (i, slot) in r.iter_mut().enumerate() {
        slot.hp = Some(if i < 2 { 325_000.0 } else { 205_000.0 });
    }
    r
}

fn potency_type(
    id: &str,
    potency: f64,
    gcd: bool,
    cooldown: f64,
    duration: f64,
    affects: MitAffects,
) -> MitigationType {
    MitigationType {
        barrier: Some(Barrier::potency(potency)),
        gcd,
        ..mt(id, id, Job::SCH, cooldown, duration, affects)
    }
}

fn modifier(
    id: &str,
    direction: HealDirection,
    pct: f64,
    gcd_only: bool,
    duration: f64,
    affects: MitAffects,
) -> MitigationType {
    MitigationType {
        heal_modifier: Some(HealModifier {
            direction,
            pct,
            gcd_only,
        }),
        ..mt(id, id, Job::WHM, 90.0, duration, affects)
    }
}

fn galvanize(t: MitigationType) -> MitigationType {
    MitigationType {
        non_stacking_group: Some("galvanize".to_string()),
        ..t
    }
}

static TYPES4: LazyLock<Vec<MitigationType>> = LazyLock::new(|| {
    use HealDirection::{Given, Received};
    use MitAffects::{Party, Self_, Target, TargetOrSelf};
    vec![
        // Potency barriers.
        galvanize(potency_type("p.accession", 432.0, true, 180.0, 30.0, Party)),
        galvanize(potency_type(
            "p.manifestation",
            648.0,
            true,
            180.0,
            30.0,
            TargetOrSelf,
        )),
        potency_type("p.divine_caress", 400.0, true, 30.0, 10.0, Party),
        galvanize(potency_type("p.concitation", 360.0, true, 2.5, 30.0, Party)),
        galvanize(potency_type("p.prognosis", 360.0, true, 2.5, 30.0, Party)),
        galvanize(potency_type(
            "p.adloquium",
            540.0,
            true,
            2.5,
            30.0,
            TargetOrSelf,
        )),
        galvanize(potency_type(
            "p.diagnosis",
            540.0,
            true,
            2.5,
            30.0,
            TargetOrSelf,
        )),
        potency_type("p.intersection", 400.0, false, 30.0, 30.0, TargetOrSelf),
        potency_type("p.benison", 500.0, false, 30.0, 15.0, TargetOrSelf),
        potency_type("p.consolation", 162.5, false, 120.0, 30.0, Party),
        potency_type("p.panhaima", 200.0, false, 120.0, 15.0, Party),
        MitigationType {
            mitigation_per_type: all(10.0),
            barrier: Some(Barrier::potency(300.0).lasting(30.0)),
            ..mt("p.holos", "Holos", Job::SGE, 120.0, 20.0, Party)
        },
        potency_type("p.haima", 300.0, false, 120.0, 15.0, TargetOrSelf),
        potency_type("p.spire", 400.0, false, 55.0, 30.0, TargetOrSelf),
        potency_type("p.helios_conjunction", 312.5, true, 120.0, 30.0, Party),
        potency_type("p.aspected_benefic", 625.0, true, 120.0, 30.0, TargetOrSelf),
        // Healing modifiers.
        MitigationType {
            mitigation_per_type: all(20.0),
            ..modifier("m.rampart", Received, 15.0, false, 20.0, Self_)
        },
        MitigationType {
            max_hp_buff_pct: Some(20.0),
            ..modifier("m.thrill", Received, 20.0, false, 10.0, Self_)
        },
        modifier("m.asylum", Received, 10.0, false, 24.0, Party),
        modifier("m.dissipation", Given, 20.0, true, 30.0, Self_),
        modifier("m.fey_illumination", Received, 10.0, true, 20.0, Party),
        modifier("m.temperance", Given, 20.0, true, 20.0, Party),
        modifier("m.neutral_sect", Given, 20.0, true, 20.0, Party),
        modifier("m.magick_barrier", Received, 5.0, false, 10.0, Party),
        modifier("m.mantra", Received, 10.0, false, 15.0, Party),
        modifier("m.physis", Received, 10.0, false, 15.0, Party),
        modifier("m.philosophia", Given, 20.0, true, 20.0, Party),
        modifier("m.zoe", Given, 50.0, true, 30.0, Self_),
        modifier("m.natures_minne", Received, 15.0, false, 15.0, TargetOrSelf),
        modifier("m.arrow", Received, 10.0, false, 15.0, TargetOrSelf),
        // Max-HP barriers.
        MitigationType {
            barrier: Some(Barrier::max_hp_pct(10.0).from_caster()),
            ..mt("b.divine_veil", "Divine Veil", Job::PLD, 90.0, 30.0, Party)
        },
        MitigationType {
            barrier: Some(Barrier::max_hp_pct(15.0).from_caster()),
            consumes_many: Some(strings(&["m.thrill", "b.fire", "b.water"])),
            barrier_bonus_per_dispelled_pct: Some(2.0),
            ..mt("b.shake", "Shake It Off", Job::WAR, 90.0, 30.0, Party)
        },
        MitigationType {
            mitigation_per_type: all(10.0),
            ..mt("b.fire", "Fire", Job::WAR, 90.0, 15.0, Self_)
        },
        MitigationType {
            mitigation_per_type: all(10.0),
            ..mt("b.water", "Water", Job::WAR, 90.0, 15.0, Self_)
        },
        MitigationType {
            barrier: Some(Barrier::max_hp_pct(25.0)),
            ..mt(
                "b.blackest",
                "Blackest Night",
                Job::DRK,
                15.0,
                7.0,
                TargetOrSelf,
            )
        },
        MitigationType {
            barrier: Some(Barrier::max_hp_pct(5.0)),
            ..mt(
                "b.finish",
                "Improvised Finish",
                Job::DNC,
                120.0,
                30.0,
                Party,
            )
        },
        // Debuffs and limit breaks.
        MitigationType {
            mitigation_per_type: all(10.0),
            non_stacking_group: Some("reprisal".to_string()),
            ..mt(
                "d.reprisal",
                "Reprisal",
                Job::WAR,
                60.0,
                15.0,
                MitAffects::BossDebuff,
            )
        },
        MitigationType {
            mitigation_per_type: MitPerType {
                magical: Some(10.0),
                ..MitPerType::NONE
            },
            ..mt(
                "d.addle",
                "Addle",
                Job::SCH,
                90.0,
                15.0,
                MitAffects::BossDebuff,
            )
        },
        MitigationType {
            mitigation_per_type: MitPerType {
                physical: Some(10.0),
                magical: Some(5.0),
                ..MitPerType::NONE
            },
            ..mt(
                "d.feint",
                "Feint",
                Job::MNK,
                90.0,
                15.0,
                MitAffects::BossDebuff,
            )
        },
        limit_break("l.lb1", 20.0, 10.0),
        limit_break("l.lb2", 40.0, 15.0),
        limit_break("l.lb3", 80.0, 8.0),
        // Intervention-shaped: 10% + 10% when under a gate, 4-second extra tier.
        MitigationType {
            mitigation_per_type: all(10.0),
            tiers: Some(vec![Tier {
                offset_seconds: 0.0,
                duration_seconds: 4.0,
                mitigation_per_type: all(10.0),
            }]),
            conditional_bonus: Some(ConditionalBonus {
                requires_active: strings(&["m.rampart", "g.guardian"]),
                mitigation_per_type: all(10.0),
            }),
            ..mt(
                "g.intervention",
                "Intervention",
                Job::PLD,
                10.0,
                8.0,
                Target,
            )
        },
        MitigationType {
            mitigation_per_type: all(40.0),
            ..mt("g.guardian", "Guardian", Job::PLD, 120.0, 15.0, Self_)
        },
    ]
});

fn limit_break(id: &str, pct: f64, duration: f64) -> MitigationType {
    MitigationType {
        mitigation_per_type: all(pct),
        non_stacking_group: Some("tank_limit_break".to_string()),
        ..mt(id, id, Job::WAR, 0.0, duration, MitAffects::Party)
    }
}

fn lookup4(id: &str) -> Option<&'static MitigationType> {
    TYPES4.iter().find(|t| t.id == id)
}

fn cast(id: &str, caster: &str, type_id: &str, t: f64, targets: &[&str]) -> MitigationInstance {
    MitigationInstance {
        id: id.to_string(),
        effect_time: t,
        target_slot_ids: strings(targets),
        ..mit(caster, type_id)
    }
}

/// The per-instance state after walking the casts (no boss hits needed).
fn states_of(mits: &[MitigationInstance], roster: &Roster) -> HashMap<String, MitInstanceState> {
    let mut states = HashMap::new();
    compute_damage_timeline(&[], &[], mits, &lookup4, roster, Some(&mut states));
    states
}

/// The pool `id` seeded on slot `slot`.
fn pool(states: &HashMap<String, MitInstanceState>, id: &str, slot: usize) -> Option<f64> {
    states
        .get(id)?
        .pools
        .iter()
        .find(|b| b.slot_index == slot)
        .map(|b| b.applied_hp)
}

/// Size of the last cast in `mits` (id "x") on slot `slot`.
fn size_on(mits: &[MitigationInstance], roster: &Roster, slot: usize) -> f64 {
    let states = states_of(mits, roster);
    pool(&states, "x", slot).expect("the cast seeded a pool on the slot")
}

/// Per-slot damage to HP of one 100k magical raidwide at `t`.
fn hit_damage(mits: &[MitigationInstance], roster: &Roster, t: f64) -> PlayerResults {
    let hit = BossAbilityInstance {
        effect_time: t,
        ..boss_instance()
    };
    let mut map = compute_damage_timeline(&[hit], &[boss_type()], mits, &lookup4, roster, None);
    map.remove("hit-1").expect("the hit has a result")
}

fn taken_by(result: &PlayerResults, slot: usize) -> f64 {
    result[slot].expect("slot was hit").damage_taken_to_hp
}

// ─── Potency table, no modifiers ────────────────────────────────────────

#[test]
fn potency_sizes_follow_potency_times_mind() {
    let roster = hp_roster();
    let table: [(&str, f64); 16] = [
        ("p.accession", 22_710.0),
        ("p.manifestation", 34_065.0),
        ("p.divine_caress", 21_028.0),
        ("p.concitation", 18_925.0),
        ("p.prognosis", 18_925.0),
        ("p.intersection", 21_028.0),
        ("p.benison", 26_285.0),
        ("p.adloquium", 28_387.0),
        ("p.diagnosis", 28_387.0),
        ("p.consolation", 8_542.0),
        ("p.panhaima", 10_514.0),
        ("p.holos", 15_771.0),
        ("p.haima", 15_771.0),
        ("p.spire", 21_028.0),
        ("p.helios_conjunction", 16_428.0),
        ("p.aspected_benefic", 32_856.0),
    ];
    for (type_id, expected) in table {
        // s2 casts; targeted types reach s1, party types reach everyone.
        let mits = [cast("x", "s2", type_id, 55.0, &["s1"])];
        assert_eq!(size_on(&mits, &roster, 1), expected, "{type_id}");
    }
}

#[test]
fn potency_pools_ignore_the_recipients_max_hp() {
    let roster = hp_roster();
    let mits = [cast("x", "s2", "p.concitation", 55.0, &[])];
    let states = states_of(&mits, &roster);
    for slot in 0..8 {
        assert_eq!(pool(&states, "x", slot), Some(18_925.0));
    }
}

#[test]
fn a_targeted_potency_barrier_seeds_only_on_its_target() {
    let roster = hp_roster();
    let states = states_of(&[cast("x", "s2", "p.adloquium", 55.0, &["s4"])], &roster);
    let seeded = &states["x"].pools;
    assert_eq!(seeded.len(), 1);
    assert_eq!(seeded[0].slot_index, 4);
    assert_eq!(seeded[0].heal_multiplier, 1.0);
}

#[test]
fn modifiers_scale_the_astrologian_shields_under_neutral_sect() {
    let roster = hp_roster();
    let base = [cast("n", "s2", "m.neutral_sect", 55.0, &[])];
    let helios = [
        base[0].clone(),
        cast("x", "s2", "p.helios_conjunction", 56.0, &[]),
    ];
    assert_eq!(size_on(&helios, &roster, 1), 19_713.0);
    let benefic = [
        base[0].clone(),
        cast("x", "s2", "p.aspected_benefic", 56.0, &["s1"]),
    ];
    assert_eq!(size_on(&benefic, &roster, 1), 39_427.0);
}

// ─── Modifiers and Mind ─────────────────────────────────────────────────

/// Adloquium cast by s2 on s1 at 55 with the given other casts.
fn adloquium_with(extra: Vec<MitigationInstance>) -> f64 {
    let mut mits = extra;
    mits.push(cast("x", "s2", "p.adloquium", 55.0, &["s1"]));
    size_on(&mits, &hp_roster(), 1)
}

fn rampart_s1() -> MitigationInstance {
    cast("rampart", "s1", "m.rampart", 50.0, &[])
}

fn asylum() -> MitigationInstance {
    cast("asylum", "s3", "m.asylum", 50.0, &[])
}

fn dissipation() -> MitigationInstance {
    cast("dissipation", "s2", "m.dissipation", 50.0, &[])
}

fn fey_illumination() -> MitigationInstance {
    cast("fey", "s3", "m.fey_illumination", 50.0, &[])
}

#[test]
fn a_received_modifier_on_the_recipient_enlarges_a_shield() {
    assert_eq!(adloquium_with(vec![rampart_s1()]), 32_645.0);
    assert_eq!(adloquium_with(vec![rampart_s1(), asylum()]), 35_910.0);
    let thrill = cast("thrill", "s1", "m.thrill", 50.0, &[]);
    assert_eq!(adloquium_with(vec![thrill]), 34_065.0);
}

#[test]
fn a_given_modifier_enlarges_the_casters_gcd_shields() {
    assert_eq!(adloquium_with(vec![dissipation()]), 34_065.0);
    assert_eq!(adloquium_with(vec![dissipation(), asylum()]), 37_471.0);
}

#[test]
fn modifiers_combine_multiplicatively() {
    let roster = hp_roster();
    let size = |type_id: &str, extra: Vec<MitigationInstance>| {
        let mut mits = extra;
        mits.push(cast("x", "s2", type_id, 55.0, &["s1"]));
        size_on(&mits, &roster, 1)
    };
    assert_eq!(
        size("p.concitation", vec![dissipation(), fey_illumination()]),
        24_981.0
    );
    assert_eq!(
        size("p.accession", vec![asylum(), fey_illumination()]),
        27_479.0
    );
    assert_eq!(
        size(
            "p.accession",
            vec![asylum(), fey_illumination(), dissipation()]
        ),
        32_975.0
    );
}

#[test]
fn gcd_only_modifiers_ignore_ogcd_barriers() {
    let roster = hp_roster();
    let size = |type_id: &str, extra: MitigationInstance| {
        size_on(
            &[extra, cast("x", "s2", type_id, 55.0, &["s1"])],
            &roster,
            1,
        )
    };
    assert_eq!(size("p.panhaima", fey_illumination()), 10_514.0);
    let temperance = cast("temperance", "s2", "m.temperance", 50.0, &[]);
    assert_eq!(size("p.benison", temperance.clone()), 26_285.0);
    // The same modifier does reach a GCD cast.
    assert_eq!(size("p.divine_caress", temperance), 25_233.0);
}

#[test]
fn received_modifiers_that_are_not_gcd_only_reach_ogcd_barriers() {
    let roster = hp_roster();
    let barrier = cast("mb", "s3", "m.magick_barrier", 50.0, &[]);
    let benison = cast("x", "s3", "p.benison", 55.0, &["s1"]);
    assert_eq!(size_on(&[barrier, benison], &roster, 1), 27_599.0);
    let mantra = cast("mantra", "s4", "m.mantra", 50.0, &[]);
    let panhaima = cast("x", "s2", "p.panhaima", 55.0, &[]);
    assert_eq!(size_on(&[mantra, panhaima], &roster, 1), 11_565.0);
}

#[test]
fn sage_and_scholar_modifiers() {
    let roster = hp_roster();
    let with = |modifier_id: &str, type_id: &str| {
        let m = cast("mod", "s2", modifier_id, 50.0, &[]);
        size_on(&[m, cast("x", "s2", type_id, 55.0, &[])], &roster, 1)
    };
    assert_eq!(with("m.physis", "p.prognosis"), 20_817.0);
    assert_eq!(with("m.philosophia", "p.prognosis"), 22_710.0);
    assert_eq!(with("m.zoe", "p.prognosis"), 28_387.0);
    let zoe = cast("zoe", "s2", "m.zoe", 50.0, &[]);
    let diagnosis = cast("x", "s2", "p.diagnosis", 55.0, &["s1"]);
    assert_eq!(size_on(&[zoe, diagnosis], &roster, 1), 42_581.0);
}

#[test]
fn a_received_modifier_with_a_target_reaches_only_that_ally() {
    let roster = hp_roster();
    let mits = [
        cast("minne", "s4", "m.natures_minne", 50.0, &["s1"]),
        cast("on-target", "s2", "p.adloquium", 55.0, &["s1"]),
        cast("other", "s2", "p.adloquium", 55.0, &["s5"]),
    ];
    let states = states_of(&mits, &roster);
    assert_eq!(pool(&states, "on-target", 1), Some(32_645.0));
    assert_eq!(pool(&states, "other", 5), Some(28_387.0));
    let mits = [
        cast("arrow", "s4", "m.arrow", 50.0, &["s1"]),
        cast("x", "s3", "p.intersection", 55.0, &["s1"]),
    ];
    assert_eq!(size_on(&mits, &roster, 1), 23_130.0);
}

#[test]
fn mind_scales_the_shield_linearly() {
    let mut roster = hp_roster();
    let mits = [cast("x", "s2", "p.adloquium", 55.0, &["s1"])];
    roster[2].mind = Some(7_000.0);
    assert_eq!(size_on(&mits, &roster, 1), 30_618.0);
    roster[2].mind = Some(5_000.0);
    assert_eq!(size_on(&mits, &roster, 1), 21_870.0);
    roster[2].mind = Some(5.0);
    assert_eq!(
        size_on(&mits, &roster, 1),
        (540.0_f64 * 100.0 * 81.0 / 10_000.0).round(),
        "Mind is clamped at its minimum"
    );
}

#[test]
fn the_casters_own_mind_is_read_not_the_recipients() {
    let mut roster = hp_roster();
    roster[2].mind = Some(7_000.0);
    roster[3].mind = Some(5_000.0);
    let mits = [cast("x", "s3", "p.adloquium", 55.0, &["s2"])];
    assert_eq!(size_on(&mits, &roster, 2), 21_870.0);
}

#[test]
fn a_caster_missing_from_the_roster_uses_the_default_mind() {
    let roster = hp_roster();
    let mits = [cast("x", "ghost", "p.adloquium", 55.0, &["s1"])];
    assert_eq!(size_on(&mits, &roster, 1), 28_387.0);
}

#[test]
fn concitation_with_a_rampart_on_one_tank() {
    // Applied per recipient: only the tank that holds Rampart gets the bigger pool.
    let roster = hp_roster();
    let mits = [
        cast("rampart", "s0", "m.rampart", 50.0, &[]),
        cast("x", "s2", "p.concitation", 55.0, &[]),
    ];
    let states = states_of(&mits, &roster);
    assert_eq!(pool(&states, "x", 0), Some(21_764.0));
    for slot in 1..8 {
        assert_eq!(pool(&states, "x", slot), Some(18_925.0), "slot {slot}");
    }
    assert_eq!(states["x"].pools[0].heal_multiplier, 1.15);
}

// Rule tests ----------------------------------------------------------------

#[test]
fn a_given_modifier_of_another_healer_does_not_apply() {
    // s3 holds Dissipation; s2 casts.
    let other = cast("diss", "s3", "m.dissipation", 50.0, &[]);
    assert_eq!(adloquium_with(vec![other]), 28_387.0);
}

#[test]
fn a_modifier_window_is_inclusive_at_both_ends() {
    // Rampart 50..70 on s1.
    let at = |t: f64| {
        let mits = [rampart_s1(), cast("x", "s2", "p.adloquium", t, &["s1"])];
        size_on(&mits, &hp_roster(), 1)
    };
    assert_eq!(at(70.0), 32_645.0);
    assert_eq!(at(71.0), 28_387.0, "one second after it ended");
    assert_eq!(at(50.0), 32_645.0);
    assert_eq!(at(49.0), 28_387.0, "before it began");
}

#[test]
fn a_modifier_cast_the_same_second_applies_in_either_list_order() {
    let rampart = cast("rampart", "s1", "m.rampart", 55.0, &[]);
    let shield = cast("x", "s2", "p.adloquium", 55.0, &["s1"]);
    let roster = hp_roster();
    assert_eq!(
        size_on(&[rampart.clone(), shield.clone()], &roster, 1),
        32_645.0
    );
    assert_eq!(size_on(&[shield, rampart], &roster, 1), 32_645.0);
}

#[test]
fn a_modifier_ending_after_the_cast_does_not_shrink_the_pool() {
    // Asylum 55..79; the shield cast at 55 lasts to 85. A hit at 84 still sees
    // the full 31,226 pool.
    let roster = hp_roster();
    let mits = [
        cast("asylum", "s3", "m.asylum", 55.0, &[]),
        cast("x", "s2", "p.adloquium", 55.0, &["s6"]),
    ];
    assert_eq!(size_on(&mits, &roster, 6), 31_226.0);
    let result = hit_damage(&mits, &roster, 84.0);
    assert!((taken_by(&result, 6) - (100_000.0 - 31_226.0)).abs() < 1e-6);
}

#[test]
fn a_modifier_starting_later_does_not_grow_the_pool() {
    let roster = hp_roster();
    let mits = [
        cast("x", "s2", "p.adloquium", 55.0, &["s6"]),
        cast("asylum", "s3", "m.asylum", 56.0, &[]),
    ];
    assert_eq!(size_on(&mits, &roster, 6), 28_387.0);
}

#[test]
fn shake_it_off_ends_thrill_of_battle_at_the_dispel_second() {
    let roster = hp_roster();
    let size_at = |t: f64| {
        let mits = [
            cast("thrill", "s1", "m.thrill", 50.0, &[]),
            cast("shake", "s1", "b.shake", 55.0, &[]),
            cast("x", "s2", "p.adloquium", t, &["s1"]),
        ];
        size_on(&mits, &roster, 1)
    };
    assert_eq!(size_at(54.0), 34_065.0);
    assert_eq!(size_at(55.0), 28_387.0);
}

#[test]
fn two_overlapping_modifiers_of_one_type_count_once() {
    let roster = hp_roster();
    let asylum_at = |id: &str, t: f64| cast(id, "s3", "m.asylum", t, &[]);
    let shield = cast("x", "s2", "p.adloquium", 62.0, &["s1"]);
    let one = size_on(&[asylum_at("a1", 60.0), shield.clone()], &roster, 1);
    let two = size_on(
        &[asylum_at("a1", 50.0), asylum_at("a2", 60.0), shield],
        &roster,
        1,
    );
    assert_eq!(one, 31_226.0);
    assert_eq!(two, one);
}

#[test]
fn a_modifier_without_a_library_type_contributes_nothing() {
    let unknown = cast("u", "s1", "m.unknown", 50.0, &[]);
    assert_eq!(adloquium_with(vec![unknown]), 28_387.0);
}

// ─── Max-HP barriers ────────────────────────────────────────────────────

#[test]
fn divine_veil_takes_the_casters_max_hp_for_every_recipient() {
    let roster = hp_roster();
    let mits = [cast("x", "s0", "b.divine_veil", 55.0, &[])];
    let states = states_of(&mits, &roster);
    for slot in 0..8 {
        assert_eq!(pool(&states, "x", slot), Some(32_500.0), "slot {slot}");
    }
}

#[test]
fn a_missing_caster_falls_back_to_each_recipients_max_hp() {
    let roster = hp_roster();
    let states = states_of(&[cast("x", "ghost", "b.divine_veil", 55.0, &[])], &roster);
    assert_eq!(pool(&states, "x", 0), Some(32_500.0));
    assert_eq!(pool(&states, "x", 5), Some(20_500.0));
}

#[test]
fn shake_it_off_grows_two_points_per_ended_effect_of_the_casters_hp() {
    let roster = hp_roster();
    let ended = [
        vec![],
        vec![cast("thrill", "s1", "m.thrill", 50.0, &[])],
        vec![
            cast("thrill", "s1", "m.thrill", 50.0, &[]),
            cast("fire", "s1", "b.fire", 50.0, &[]),
        ],
        vec![
            cast("thrill", "s1", "m.thrill", 50.0, &[]),
            cast("fire", "s1", "b.fire", 50.0, &[]),
            cast("water", "s1", "b.water", 50.0, &[]),
        ],
    ];
    let expected = [48_750.0, 55_250.0, 61_750.0, 68_250.0];
    for (extra, want) in ended.into_iter().zip(expected) {
        let mut mits = extra;
        mits.push(cast("x", "s1", "b.shake", 55.0, &[]));
        // The pool is sized off the Warrior's unbuffed HP even though Thrill of
        // Battle was up at the cast (it is dispelled at that second).
        assert_eq!(size_on(&mits, &roster, 5), want);
        assert_eq!(size_on(&mits, &roster, 1), want);
    }
}

#[test]
fn a_recipient_basis_barrier_takes_the_recipients_max_hp() {
    let roster = hp_roster();
    let mits = [cast("x", "s2", "b.blackest", 55.0, &["s0"])];
    assert_eq!(size_on(&mits, &roster, 0), 81_250.0);
}

#[test]
fn improvised_finish_is_five_percent_of_each_recipients_max_hp() {
    let roster = hp_roster();
    let mits = [cast("x", "s2", "b.finish", 55.0, &[])];
    assert_eq!(size_on(&mits, &roster, 6), 10_250.0);
    assert_eq!(size_on(&mits, &roster, 0), 16_250.0);
}

#[test]
fn a_barrier_lasts_its_own_duration_not_the_mitigations() {
    // Holos: 10% mitigation for 20 s, but the shield lasts 30 s.
    let roster = hp_roster();
    let mits = [cast("x", "s2", "p.holos", 100.0, &[])];
    let at = |t: f64| taken_by(&hit_damage(&mits, &roster, t), 6);
    assert!(close(at(105.0), 100_000.0 * 0.9 - 15_771.0, 1e-6));
    assert!(
        close(at(125.0), 100_000.0 - 15_771.0, 1e-6),
        "mitigation ended, pool alive"
    );
    assert!(
        close(at(130.0), 100_000.0 - 15_771.0, 1e-6),
        "the last second counts"
    );
    assert!(close(at(131.0), 100_000.0, 1e-6), "pool expired");
}

// ─── Damage to HP ───────────────────────────────────────────────────────

#[test]
fn reprisal_addle_and_feint_stack_on_magical_damage() {
    let roster = hp_roster();
    let mits = [
        cast("a", "s1", "d.reprisal", 55.0, &[]),
        cast("b", "s2", "d.addle", 55.0, &[]),
        cast("c", "s4", "d.feint", 55.0, &[]),
    ];
    let result = hit_damage(&mits, &roster, 60.0);
    assert!((taken_by(&result, 6) - 76_950.0).abs() < 1e-6);
    assert!((taken_by(&result, 0) - 61_560.0).abs() < 1e-6);
}

#[test]
fn divine_veil_alone_against_a_raidwide() {
    let roster = hp_roster();
    let result = hit_damage(
        &[cast("v", "s0", "b.divine_veil", 55.0, &[])],
        &roster,
        60.0,
    );
    assert!((taken_by(&result, 6) - 67_500.0).abs() < 1e-6);
    assert!((taken_by(&result, 1) - 47_500.0).abs() < 1e-6);
}

#[test]
fn a_shield_on_a_tank_under_its_rampart() {
    let roster = hp_roster();
    let mits = [rampart_s1(), cast("x", "s2", "p.adloquium", 55.0, &["s1"])];
    let result = hit_damage(&mits, &roster, 60.0);
    // 100,000 x 0.8 (Rampart) x 0.8 (Tank Mastery) - 32,645.
    assert!((taken_by(&result, 1) - 31_355.0).abs() < 1e-6);
}

#[test]
fn reprisal_and_a_party_shield_combine() {
    let roster = hp_roster();
    let mits = [
        cast("rep", "s1", "d.reprisal", 55.0, &[]),
        cast("x", "s2", "p.concitation", 55.0, &[]),
    ];
    let result = hit_damage(&mits, &roster, 60.0);
    assert!((taken_by(&result, 6) - 71_075.0).abs() < 1e-6);
}

/// One Intervention from s0 on s1 at 50, with the given extra casts, hit at `t`;
/// damage to the Warrior (s1).
fn intervention_damage(extra: Vec<MitigationInstance>, t: f64) -> f64 {
    let mut mits = extra;
    mits.push(cast("int", "s0", "g.intervention", 50.0, &["s1"]));
    taken_by(&hit_damage(&mits, &hp_roster(), t), 1)
}

#[test]
fn intervention_under_rampart_adds_its_bonus_points() {
    let rampart = cast("r", "s0", "m.rampart", 40.0, &[]);
    // After the 4-second tier: (1 - 20%) x Tank Mastery.
    assert!((intervention_damage(vec![rampart.clone()], 55.0) - 64_000.0).abs() < 1e-6);
    // Inside it: a further 10%.
    assert!((intervention_damage(vec![rampart], 52.0) - 57_600.0).abs() < 1e-6);
}

#[test]
fn intervention_without_a_gate_has_only_its_outer_percentage() {
    assert!((intervention_damage(vec![], 55.0) - 72_000.0).abs() < 1e-6);
    assert!((intervention_damage(vec![], 52.0) - 64_800.0).abs() < 1e-6);
}

#[test]
fn intervention_ignores_a_gate_held_by_someone_else() {
    // Rampart is up, but on another slot than Intervention's caster.
    let rampart = cast("r", "s6", "m.rampart", 40.0, &[]);
    assert!((intervention_damage(vec![rampart], 55.0) - 72_000.0).abs() < 1e-6);
}

#[test]
fn tank_limit_breaks_cut_damage_for_everyone() {
    let roster = hp_roster();
    for (id, want) in [
        ("l.lb1", 80_000.0),
        ("l.lb2", 60_000.0),
        ("l.lb3", 20_000.0),
    ] {
        let result = hit_damage(&[cast("x", "s0", id, 55.0, &[])], &roster, 58.0);
        assert!((taken_by(&result, 6) - want).abs() < 1e-6, "{id}");
    }
}

#[test]
fn two_overlapping_limit_breaks_do_not_stack() {
    let roster = hp_roster();
    let mits = [
        cast("a", "s0", "l.lb3", 55.0, &[]),
        cast("b", "s1", "l.lb3", 56.0, &[]),
    ];
    let result = hit_damage(&mits, &roster, 58.0);
    assert!((taken_by(&result, 6) - 20_000.0).abs() < 1e-6);
}

#[test]
fn galvanize_shields_overwrite_instead_of_adding() {
    let roster = hp_roster();
    let mits = [
        cast("a", "s2", "p.concitation", 50.0, &[]),
        cast("b", "s2", "p.prognosis", 55.0, &[]),
    ];
    let result = hit_damage(&mits, &roster, 60.0);
    assert!((taken_by(&result, 6) - (100_000.0 - 18_925.0)).abs() < 1e-6);
}

#[test]
fn recasting_a_gcd_shield_replaces_the_earlier_pool() {
    let roster = hp_roster();
    let mits = [
        cast("a", "s2", "p.concitation", 50.0, &[]),
        cast("b", "s2", "p.concitation", 53.0, &[]),
    ];
    let result = hit_damage(&mits, &roster, 60.0);
    assert!((taken_by(&result, 6) - (100_000.0 - 18_925.0)).abs() < 1e-6);
}

#[test]
fn a_shield_of_a_different_target_coexists() {
    let roster = hp_roster();
    let mits = [
        cast("a", "s2", "p.adloquium", 50.0, &["s0"]),
        cast("b", "s2", "p.adloquium", 52.0, &["s1"]),
    ];
    let states = states_of(&mits, &roster);
    assert_eq!(pool(&states, "a", 0), Some(28_387.0));
    assert_eq!(pool(&states, "b", 1), Some(28_387.0));
}

// ─── Seeded output ──────────────────────────────────────────────────────────

#[test]
fn an_instance_that_seeds_nothing_has_no_pools() {
    let roster = hp_roster();
    let states = states_of(&[cast("x", "s1", "m.rampart", 55.0, &[])], &roster);
    assert!(states.get("x").is_none_or(|s| s.pools.is_empty()));
}

#[test]
fn a_max_hp_barrier_reports_a_multiplier_of_one() {
    let roster = hp_roster();
    let states = states_of(&[cast("x", "s2", "b.divine_veil", 55.0, &[])], &roster);
    assert!(states["x"].pools.iter().all(|b| b.heal_multiplier == 1.0));
    assert_eq!(states["x"].pools.len(), 8);
}

// ─── GCD footprint ──────────────────────────────────────────────────────────

#[test]
fn a_gcd_cast_blocks_only_for_its_recast() {
    let adloquium = lookup4("p.adloquium").expect("fixture");
    let inst = cast("x", "s2", "p.adloquium", 55.0, &["s1"]);
    let footprint = effective_bar_footprint_seconds(
        &inst,
        adloquium,
        std::slice::from_ref(&inst),
        &lookup4,
        &HashMap::new(),
    );
    assert_eq!(footprint, 2.5);
}

#[test]
fn a_non_gcd_entry_keeps_the_longer_of_cooldown_and_duration() {
    // Intersection: 30 s recast, 30 s duration; Holos: 120 s recast, 20 s active.
    let spire = lookup4("p.spire").expect("fixture");
    let inst = cast("x", "s2", "p.spire", 55.0, &["s1"]);
    let footprint = effective_bar_footprint_seconds(
        &inst,
        spire,
        std::slice::from_ref(&inst),
        &lookup4,
        &HashMap::new(),
    );
    assert_eq!(footprint, 55.0);
    let benison = lookup4("p.benison").expect("fixture");
    let inst = cast("y", "s3", "p.benison", 55.0, &["s1"]);
    let footprint = effective_bar_footprint_seconds(
        &inst,
        benison,
        std::slice::from_ref(&inst),
        &lookup4,
        &HashMap::new(),
    );
    assert_eq!(footprint, 30.0);
}
