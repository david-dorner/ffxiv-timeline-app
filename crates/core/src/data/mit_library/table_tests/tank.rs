//! Expected data of the tank entries.

use super::*;

pub(super) fn expected_rows() -> Vec<Row> {
    use HealDirection::Received;
    use MitAffects::{Party, Self_};
    let mut rows: Vec<Row> = Vec::new();

    // Role actions and limit breaks.
    for job in ["pld", "war", "drk", "gnb"] {
        rows.push(Row {
            heal: Some((Received, 15.0, false)),
            percent: all(20.0),
            ..row(&format!("{job}.rampart"), "Rampart", Self_, 90.0, 20.0)
        });
        for (n, pct, duration, hidden) in [
            (1, 20.0, 10.0, true),
            (2, 40.0, 12.0, true),
            (3, 80.0, 8.0, false),
        ] {
            rows.push(Row {
                group: Some("tank_limit_break"),
                hidden,
                percent: all(pct),
                note: Some("Uses the shared limit gauge, which the planner does not track."),
                ..row(
                    &format!("{job}.limit_break_{n}"),
                    &format!("Tank LB{n}"),
                    Party,
                    0.0,
                    duration,
                )
            });
        }
    }

    // PLD, WAR, GNB.
    rows.push(Row {
        barrier: B::CasterPct(10.0),
        ..row("pld.divine_veil", "Divine Veil", Party, 90.0, 30.0)
    });
    rows.push(Row {
        heal: Some((Received, 20.0, false)),
        ..row(
            "war.thrill_of_battle",
            "Thrill of Battle",
            Self_,
            90.0,
            10.0,
        )
    });
    rows.push(Row {
        barrier: B::CasterPct(15.0),
        ..row("war.shake_it_off", "Shake It Off", Party, 90.0, 30.0)
    });
    rows.push(Row {
        hidden: false,
        ..marker("war.equilibrium", "Equilibrium", 60.0, 0.0, 1)
    });
    // Aurora can be given to another player.
    rows.push(Row {
        hidden: false,
        affects: MitAffects::TargetOrSelf,
        ..marker("gnb.aurora", "Aurora", 60.0, 18.0, 2)
    });

    rows
}

#[test]
fn every_added_or_changed_entry_matches_the_expected_table() {
    let rows = expected_rows();
    assert_eq!(rows.len(), 21, "tank entries added or changed");
    check_rows(&rows);
}

#[test]
fn the_expected_table_has_no_duplicate_ids() {
    assert_no_duplicate_ids(&expected_rows());
}

#[test]
fn only_the_listed_entries_are_hidden_by_default() {
    assert_eq!(check_hidden(&expected_rows(), &[Role::Tank]), 8);
}

#[test]
fn untouched_entries_still_carry_their_data() {
    let get = |id: &str| get_mit_by_id(id).unwrap_or_else(|| panic!("{id} is missing"));
    // Guardian keeps its 15% max-HP shield as the stand-in for 1,000 potency.
    let guardian = get("pld.guardian");
    assert_eq!(guardian.mitigation_per_type, all(40.0));
    let barrier = guardian.barrier.as_ref().expect("a barrier");
    assert_eq!((barrier.kind, barrier.value), (BarrierKind::MaxHpPct, 15.0));
    assert_eq!(barrier.basis, BarrierBasis::Recipient);
    assert_eq!(barrier.tank_potency, Some(1_000.0));
    assert_eq!(get("pld.bulwark").mitigation_per_type, all(20.0));
    // Invulnerabilities stay invulnerabilities.
    for id in ["war.holmgang", "drk.living_dead", "pld.hallowed_ground"] {
        assert_eq!(get(id).mechanic, Mechanic::Invuln, "{id}");
    }
    // The Blackest Night: 25% of the recipient's max HP.
    let tbn = get("drk.the_blackest_night")
        .barrier
        .as_ref()
        .expect("barrier");
    assert_eq!(
        (tbn.kind, tbn.value, tbn.basis),
        (BarrierKind::MaxHpPct, 25.0, BarrierBasis::Recipient)
    );
}

#[test]
fn shake_it_off_and_intervention_keep_their_rules() {
    let shake = get_mit_by_id("war.shake_it_off").expect("shake it off");
    assert_eq!(shake.barrier_bonus_per_dispelled_pct, Some(2.0));
    assert_eq!(
        shake.consumes_many.as_deref(),
        Some(
            &[
                "war.thrill_of_battle".to_string(),
                "war.damnation".to_string(),
                "war.bloodwhetting".to_string(),
            ][..]
        )
    );
    let intervention = get_mit_by_id("pld.intervention").expect("intervention");
    let bonus = intervention.conditional_bonus.as_ref().expect("a bonus");
    assert_eq!(bonus.requires_active, ["pld.rampart", "pld.guardian"]);
    assert_eq!(bonus.mitigation_per_type, all(10.0));
    assert_eq!(intervention.mitigation_per_type, all(10.0));
}

/// The library entries of one tank job, in library order.
fn job_ids(job: &str) -> Vec<String> {
    mit_library()
        .iter()
        .filter(|m| m.id.starts_with(&format!("{job}.")))
        .map(|m| m.id.clone())
        .collect()
}

#[test]
fn limit_break_durations_follow_the_game() {
    for job in ["pld", "war", "drk", "gnb"] {
        for (n, want) in [(1, 10.0), (2, 12.0), (3, 8.0)] {
            let ty = get_mit_by_id(&format!("{job}.limit_break_{n}")).expect("entry");
            assert_eq!(ty.duration_seconds, want, "{}", ty.id);
        }
    }
}

#[test]
fn stem_the_tide_is_six_percent_of_the_warriors_hp_for_twenty_seconds() {
    for (id, affects) in [
        ("war.bloodwhetting", MitAffects::Self_),
        ("war.nascent_flash", MitAffects::Target),
    ] {
        let ty = get_mit_by_id(id).expect("entry");
        assert_eq!(ty.affects, affects, "{id}");
        let barrier = ty.barrier.as_ref().expect("a barrier");
        assert_eq!(barrier.kind, BarrierKind::MaxHpPct, "{id}");
        assert_eq!(barrier.value, 6.0, "{id}");
        assert_eq!(barrier.basis, BarrierBasis::Caster, "{id}");
        assert_eq!(barrier.duration_seconds, Some(20.0), "{id}");
        assert_eq!(barrier.tank_potency, Some(400.0), "{id}");
        let status = barrier.status.as_ref().expect("a status");
        assert_eq!((status.key.as_str(), status.priority), ("stem_the_tide", 8));
        // The 10% outer part, the 4 s inner tier and the shared recast stay.
        assert_eq!(ty.mitigation_per_type, all(10.0), "{id}");
        assert_eq!(ty.duration_seconds, 8.0, "{id}");
        assert_eq!(ty.tiers.as_ref().map(Vec::len), Some(1), "{id}");
        assert_eq!(
            ty.shared_recast_group.as_deref(),
            Some("war.bloodwhetting_nf"),
            "{id}"
        );
    }
}

#[test]
fn only_guardian_and_stem_the_tide_carry_a_tank_potency() {
    let with_potency: Vec<&str> = mit_library()
        .iter()
        .filter(|m| m.barrier.as_ref().is_some_and(|b| b.tank_potency.is_some()))
        .map(|m| m.id.as_str())
        .collect();
    assert_eq!(
        with_potency,
        ["pld.guardian", "war.bloodwhetting", "war.nascent_flash"]
    );
}

#[test]
fn the_strength_note_of_a_tank_barrier_states_the_formula_and_the_stand_in() {
    use crate::domain::types::{mit_reference_notes, ResolvedMitRefs};
    for (id, potency, pct) in [
        ("pld.guardian", "1000", "15"),
        ("war.bloodwhetting", "400", "6"),
        ("war.nascent_flash", "400", "6"),
    ] {
        let ty = get_mit_by_id(id).expect("entry");
        let want = format!(
            "With a Strength on the slot: {potency} potency x Strength x 0.0085. Without: {pct}% of max HP as an estimate."
        );
        let notes = mit_reference_notes(ty, &ResolvedMitRefs::default());
        assert!(notes.contains(&want), "{id}: {notes:?}");
        // The old stand-in wording is gone.
        assert!(
            !notes.iter().any(|n| n.contains("the app does not ask for")),
            "{id}: {notes:?}"
        );
    }
}

#[test]
fn tank_barriers_carry_their_statuses() {
    // (entry, status key, drain priority)
    let expected = [
        ("drk.the_blackest_night", "blackest_night", 3),
        ("war.bloodwhetting", "stem_the_tide", 8),
        ("war.nascent_flash", "stem_the_tide", 8),
        ("pld.guardian", "guardian", 9),
        ("war.shake_it_off", "shake_it_off", 19),
        ("pld.divine_veil", "divine_veil", 20),
    ];
    for (id, key, priority) in expected {
        let status = get_mit_by_id(id)
            .and_then(|m| m.barrier.as_ref())
            .and_then(|b| b.status.as_ref())
            .unwrap_or_else(|| panic!("{id} has no barrier status"));
        assert_eq!(
            (status.key.as_str(), status.priority),
            (key, priority),
            "{id}"
        );
        assert_eq!(status.slot, None, "{id}");
    }
    // No other tank entry has a barrier.
    let with_barrier: Vec<&str> = mit_library()
        .iter()
        .filter(|m| m.job.role() == Role::Tank && m.barrier.is_some())
        .map(|m| m.id.as_str())
        .collect();
    assert_eq!(with_barrier.len(), expected.len(), "{with_barrier:?}");
}

#[test]
fn tank_secondary_effects_match_the_expected_table() {
    use HitTrigger::{HpAtOrBelow, HpBelow, HpLoss};
    // (entry, effect name, start, duration, ends_on)
    let expected = [
        (
            "war.damnation",
            "Primeval Impulse",
            Start::On(HpLoss, true),
            15.0,
            None,
        ),
        (
            "war.shake_it_off",
            "Shake It Off regen",
            Start::At(0.0),
            15.0,
            None,
        ),
        (
            "pld.holy_sheltron",
            "Knight's Benediction",
            Start::At(0.0),
            12.0,
            None,
        ),
        (
            "pld.intervention",
            "Knight's Benediction",
            Start::At(0.0),
            12.0,
            None,
        ),
        (
            "drk.shadowed_vigil",
            "Vigilant",
            Start::At(0.0),
            20.0,
            Some(HpBelow(50.0)),
        ),
        (
            "gnb.heart_of_corundum",
            "Catharsis of Corundum",
            Start::At(0.0),
            20.0,
            Some(HpAtOrBelow(50.0)),
        ),
        ("gnb.aurora", "Aurora regen", Start::At(0.0), 18.0, None),
    ];
    for (id, name, start, duration, ends_on) in expected {
        check_secondary(id, name, start, duration, ends_on);
    }
    let with_secondary = mit_library()
        .iter()
        .filter(|m| m.job.role() == Role::Tank && !m.secondary.is_empty())
        .count();
    assert_eq!(with_secondary, expected.len());
}

#[test]
fn living_dead_is_a_trigger_and_not_an_invulnerability() {
    let ty = get_mit_by_id("drk.living_dead").expect("entry");
    assert_eq!(ty.mechanic, Mechanic::Invuln);
    assert_eq!(ty.mitigation_per_type, MitPerType::NONE);
    assert_eq!((ty.cooldown_seconds, ty.duration_seconds), (300.0, 10.0));
    let trigger = ty.death_trigger.as_ref().expect("a death trigger");
    assert_eq!(
        (trigger.seconds, trigger.name.as_str()),
        (10.0, "Walking Dead")
    );
    // The other invulnerabilities stay plain.
    for id in ["pld.hallowed_ground", "war.holmgang", "gnb.superbolide"] {
        let ty = get_mit_by_id(id).expect("entry");
        assert_eq!(ty.mitigation_per_type, all(100.0), "{id}");
        assert!(ty.death_trigger.is_none(), "{id}");
    }
    // Only Living Dead has one.
    let triggers = mit_library()
        .iter()
        .filter(|m| m.job.role() == Role::Tank && m.death_trigger.is_some())
        .count();
    assert_eq!(triggers, 1);
}

#[test]
fn shake_it_off_still_dispels_exactly_the_three_effects() {
    let ty = get_mit_by_id("war.shake_it_off").expect("entry");
    assert_eq!(
        ty.consumes_many,
        Some(vec![
            "war.thrill_of_battle".to_string(),
            "war.damnation".to_string(),
            "war.bloodwhetting".to_string(),
        ])
    );
    assert_eq!(ty.barrier_bonus_per_dispelled_pct, Some(2.0));
}

#[test]
fn rampart_is_the_first_row_on_all_four_tanks() {
    for job in ["pld", "war", "drk", "gnb"] {
        assert_eq!(job_ids(job)[0], format!("{job}.rampart"), "{job}");
    }
}

#[test]
fn the_default_order_lists_every_entry_in_the_designed_sequence() {
    let want: [(&str, &[&str]); 4] = [
        (
            "pld",
            &[
                "rampart",
                "guardian",
                "bulwark",
                "holy_sheltron",
                "intervention",
                "reprisal",
                "divine_veil",
                "passage_of_arms",
                "hallowed_ground",
                "limit_break_3",
                "limit_break_2",
                "limit_break_1",
            ],
        ),
        (
            "war",
            &[
                "rampart",
                "damnation",
                "thrill_of_battle",
                "equilibrium",
                "bloodwhetting",
                "nascent_flash",
                "reprisal",
                "shake_it_off",
                "holmgang",
                "limit_break_1",
                "limit_break_2",
                "limit_break_3",
            ],
        ),
        (
            "drk",
            &[
                "rampart",
                "shadowed_vigil",
                "dark_mind",
                "the_blackest_night",
                "oblation",
                "reprisal",
                "dark_missionary",
                "living_dead",
                "limit_break_3",
                "limit_break_2",
                "limit_break_1",
            ],
        ),
        (
            "gnb",
            &[
                "rampart",
                "great_nebula",
                "camouflage",
                "heart_of_corundum",
                "aurora",
                "reprisal",
                "heart_of_light",
                "superbolide",
                "limit_break_1",
                "limit_break_2",
                "limit_break_3",
            ],
        ),
    ];
    for (job, names) in want {
        let want_ids: Vec<String> = names.iter().map(|n| format!("{job}.{n}")).collect();
        assert_eq!(job_ids(job), want_ids, "{job}");
    }
}

#[test]
fn tank_entries_use_none_of_the_other_new_fields() {
    // The tank entries use none of the cast-resolution data besides the death
    // trigger and secondary effects; a stray field would be a slip.
    for m in mit_library().iter().filter(|m| m.job.role() == Role::Tank) {
        let id = &m.id;
        assert!(m.forms.is_empty() && m.primes.is_empty(), "{id}");
        assert!(
            m.locked_out_by.is_empty() && m.extended_by.is_none(),
            "{id}"
        );
        assert!(m.hit_counter.is_none(), "{id}");
        assert!(
            m.removes_pools.is_none() && m.spreads_pool.is_none(),
            "{id}"
        );
        assert!(m.resource_effects.is_empty() && m.amount.is_none(), "{id}");
        assert!(!m.gcd, "{id}");
    }
}
