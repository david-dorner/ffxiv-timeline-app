//! Part of the `damage` tests (see `mod.rs` for the fixtures): instance state,
//! `effective_cooldown_seconds`, held abilities, Tank Mastery, tiered mits and
//! conditional bonuses.

use std::collections::HashMap;

use super::*;
use crate::domain::damage::{
    compute_damage_per_player, compute_damage_timeline, effective_cooldown_seconds,
    MitInstanceState,
};

/// Damage taken to HP for slot `idx` (None when the slot was not hit).
fn taken(result: &PlayerResults, idx: usize) -> Option<f64> {
    result[idx].map(|r| r.damage_taken_to_hp)
}

// ─── Instance state (absorbed_at, consumed_from) ────────────────────────────

#[test]
fn records_absorbed_at_on_a_pool_fully_drained_by_a_hit() {
    // 30k pool on s6 at t=50; 50k hit at t=55 -> pool fully drained -> absorbed.
    let shield = MitigationInstance {
        id: "shield".to_string(),
        effect_time: 50.0,
        ..mit("s6", "synth.self_shield_30")
    };
    let hit = BossAbilityInstance {
        id: "h".to_string(),
        effect_time: 55.0,
        ..boss_instance()
    };
    let mut states: HashMap<String, MitInstanceState> = HashMap::new();
    compute_damage_timeline(
        &[hit],
        &[BossAbilityType {
            base_damage: 50_000.0,
            ..boss_type()
        }],
        &[shield],
        &lookup,
        &roster(),
        Some(&mut states),
    );
    assert_eq!(states.get("shield").and_then(|s| s.absorbed_at), Some(55.0));
}

#[test]
fn leaves_absorbed_at_unset_when_the_pool_is_only_partially_drained() {
    let shield = MitigationInstance {
        id: "shield".to_string(),
        effect_time: 50.0,
        ..mit("s6", "synth.self_shield_30")
    };
    let hit = BossAbilityInstance {
        id: "h".to_string(),
        effect_time: 55.0,
        ..boss_instance()
    };
    let mut states: HashMap<String, MitInstanceState> = HashMap::new();
    compute_damage_timeline(
        &[hit],
        &[BossAbilityType {
            base_damage: 10_000.0,
            ..boss_type()
        }],
        &[shield],
        &lookup,
        &roster(),
        Some(&mut states),
    );
    assert_eq!(states.get("shield").and_then(|s| s.absorbed_at), None);
}

#[test]
fn leaves_absorbed_at_unset_when_a_consumer_dispels_the_pool_no_hit_drained_it() {
    // Coat at t=50 on s6. Grassa at t=55 consumes it. No hit absorbs anything.
    let coat = MitigationInstance {
        id: "coat".to_string(),
        effect_time: 50.0,
        ..mit("s6", "synth.tempera_coat")
    };
    let grassa = MitigationInstance {
        id: "grassa".to_string(),
        effect_time: 55.0,
        ..mit("s6", "synth.tempera_grassa")
    };
    let mut states: HashMap<String, MitInstanceState> = HashMap::new();
    compute_damage_timeline(
        &[],
        &[],
        &[coat, grassa],
        &lookup,
        &roster(),
        Some(&mut states),
    );
    assert_eq!(states.get("coat").and_then(|s| s.absorbed_at), None);
    assert_eq!(
        states
            .get("grassa")
            .and_then(|s| s.consumed_from_instance_id.as_deref()),
        Some("coat")
    );
}

#[test]
fn records_consumed_from_instance_id_only_when_a_live_consumed_pool_was_dispelled() {
    // Grassa fired without an active Coat -> no consumed pool to dispel.
    let grassa = MitigationInstance {
        id: "grassa".to_string(),
        effect_time: 55.0,
        ..mit("s6", "synth.tempera_grassa")
    };
    let mut states: HashMap<String, MitInstanceState> = HashMap::new();
    compute_damage_timeline(&[], &[], &[grassa], &lookup, &roster(), Some(&mut states));
    assert_eq!(
        states
            .get("grassa")
            .and_then(|s| s.consumed_from_instance_id.as_deref()),
        None
    );
}

// ─── effective_cooldown_seconds ─────────────────────────────────────────────

/// (id, type_id, effect_time) -> instances on s6.
fn tempera_mits(pieces: &[(&str, &str, f64)]) -> Vec<MitigationInstance> {
    pieces
        .iter()
        .map(|(id, type_id, effect_time)| MitigationInstance {
            id: id.to_string(),
            effect_time: *effect_time,
            ..mit("s6", type_id)
        })
        .collect()
}

fn state_with(entries: &[(&str, MitInstanceState)]) -> HashMap<String, MitInstanceState> {
    entries
        .iter()
        .map(|(id, s)| (id.to_string(), s.clone()))
        .collect()
}

#[test]
fn returns_base_cooldown_when_no_absorption_recorded() {
    let m = MitigationInstance {
        id: "coat".to_string(),
        ..mit("s6", "synth.tempera_coat")
    };
    let states = HashMap::new();
    assert_eq!(
        effective_cooldown_seconds(
            &m,
            &TYPES.tempera_coat,
            std::slice::from_ref(&m),
            &lookup,
            &states
        ),
        120.0
    );
}

#[test]
fn coat_self_absorbed_minus_60s_on_coat() {
    let m = MitigationInstance {
        id: "coat".to_string(),
        ..mit("s6", "synth.tempera_coat")
    };
    let states = state_with(&[(
        "coat",
        MitInstanceState {
            absorbed_at: Some(55.0),
            ..Default::default()
        },
    )]);
    assert_eq!(
        effective_cooldown_seconds(
            &m,
            &TYPES.tempera_coat,
            std::slice::from_ref(&m),
            &lookup,
            &states
        ),
        60.0
    );
}

#[test]
fn grassa_absorbed_minus_30s_on_the_parent_coat_instance() {
    let mits = tempera_mits(&[
        ("coat", "synth.tempera_coat", 50.0),
        ("grassa", "synth.tempera_grassa", 55.0),
    ]);
    let states = state_with(&[(
        "grassa",
        MitInstanceState {
            absorbed_at: Some(60.0),
            consumed_from_instance_id: Some("coat".to_string()),
            ..Default::default()
        },
    )]);
    let coat = &mits[0];
    assert_eq!(
        effective_cooldown_seconds(coat, &TYPES.tempera_coat, &mits, &lookup, &states),
        90.0
    );
}

#[test]
fn both_coat_absorbed_and_grassa_absorbed_minus_60_30_equals_minus_90_on_coat() {
    let mits = tempera_mits(&[
        ("coat", "synth.tempera_coat", 50.0),
        ("grassa", "synth.tempera_grassa", 55.0),
    ]);
    let states = state_with(&[
        (
            "coat",
            MitInstanceState {
                absorbed_at: Some(53.0),
                ..Default::default()
            },
        ),
        (
            "grassa",
            MitInstanceState {
                absorbed_at: Some(60.0),
                consumed_from_instance_id: Some("coat".to_string()),
                ..Default::default()
            },
        ),
    ]);
    let coat = &mits[0];
    assert_eq!(
        effective_cooldown_seconds(coat, &TYPES.tempera_coat, &mits, &lookup, &states),
        30.0
    );
}

#[test]
fn grassas_footprint_ends_at_its_parent_coats_endpoint_mirrored_endpoint() {
    // Coat at t=50 self-absorbed -> effective_cd = 60 -> ends at t=110.
    // Grassa at t=55 should end at t=110 too -> returned value = 110-55 = 55.
    let mits = tempera_mits(&[
        ("coat", "synth.tempera_coat", 50.0),
        ("grassa", "synth.tempera_grassa", 55.0),
    ]);
    let states = state_with(&[
        (
            "coat",
            MitInstanceState {
                absorbed_at: Some(53.0),
                ..Default::default()
            },
        ),
        (
            "grassa",
            MitInstanceState {
                consumed_from_instance_id: Some("coat".to_string()),
                ..Default::default()
            },
        ),
    ]);
    let grassa = &mits[1];
    assert_eq!(
        effective_cooldown_seconds(grassa, &TYPES.tempera_grassa, &mits, &lookup, &states),
        55.0
    );
}

#[test]
fn grassa_without_state_still_mirrors_the_in_window_same_caster_coat_endpoint() {
    // No recorded parent (e.g. consumer placed when consumed pool was absorbed)
    // but a Coat is in window on the same caster slot. Coat at t=50, effective
    // cd = 120 (no absorption), ends at t=170. Grassa at t=55 -> 170-55 = 115.
    let mits = tempera_mits(&[
        ("coat", "synth.tempera_coat", 50.0),
        ("grassa", "synth.tempera_grassa", 55.0),
    ]);
    let states = HashMap::new();
    let grassa = &mits[1];
    assert_eq!(
        effective_cooldown_seconds(grassa, &TYPES.tempera_grassa, &mits, &lookup, &states),
        115.0
    );
}

#[test]
fn grassa_with_no_in_window_coat_at_all_falls_back_to_its_own_data_cd() {
    let m = MitigationInstance {
        id: "grassa".to_string(),
        ..mit("s6", "synth.tempera_grassa")
    };
    let states = HashMap::new();
    assert_eq!(
        effective_cooldown_seconds(
            &m,
            &TYPES.tempera_grassa,
            std::slice::from_ref(&m),
            &lookup,
            &states
        ),
        120.0
    );
}

#[test]
fn never_goes_below_zero() {
    // Pathological: reduction > base cooldown.
    let m = MitigationInstance {
        id: "coat".to_string(),
        ..mit("s6", "synth.tempera_coat")
    };
    let tiny_coat = MitigationType {
        cooldown_seconds: 30.0,
        ..TYPES.tempera_coat.clone()
    };
    let tiny_lookup = |id: &str| {
        if id == tiny_coat.id {
            Some(&tiny_coat)
        } else {
            lookup(id)
        }
    };
    let states = state_with(&[(
        "coat",
        MitInstanceState {
            absorbed_at: Some(5.0),
            ..Default::default()
        },
    )]);
    assert_eq!(
        effective_cooldown_seconds(
            &m,
            &tiny_coat,
            std::slice::from_ref(&m),
            &tiny_lookup,
            &states
        ),
        0.0
    );
}

// ─── Held abilities (min_duration_seconds / held_duration_seconds) ──────────

#[test]
fn defaults_to_min_duration_seconds_when_held_duration_seconds_is_unset() {
    // Held mit at t=50, no held_duration_seconds -> 5s active (50..55).
    // Hit at t=53 inside the floor window -> 15% applied. 100k x 0.85 = 85k.
    let m = MitigationInstance {
        effect_time: 50.0,
        ..mit("s0", "synth.held_party_mit_15")
    };
    let hit3 = compute_damage_per_player(
        &BossAbilityInstance {
            effect_time: 53.0,
            ..boss_instance()
        },
        &BossAbilityType {
            base_damage: 100_000.0,
            ..boss_type()
        },
        std::slice::from_ref(&m),
        &lookup,
        &roster(),
    );
    assert_eq!(taken(&hit3, 6), Some(85_000.0));
    // Hit at t=58 past the floor -> no coverage. 100k full damage.
    let hit8 = compute_damage_per_player(
        &BossAbilityInstance {
            effect_time: 58.0,
            ..boss_instance()
        },
        &BossAbilityType {
            base_damage: 100_000.0,
            ..boss_type()
        },
        std::slice::from_ref(&m),
        &lookup,
        &roster(),
    );
    assert_eq!(taken(&hit8, 6), Some(100_000.0));
}

#[test]
fn held_duration_seconds_extends_the_active_window_to_the_user_chosen_value() {
    // Same mit, held to 23s (max). Hit at t=70 (rel=20) still inside.
    let m = MitigationInstance {
        effect_time: 50.0,
        held_duration_seconds: Some(23.0),
        ..mit("s0", "synth.held_party_mit_15")
    };
    let hit20 = compute_damage_per_player(
        &BossAbilityInstance {
            effect_time: 70.0,
            ..boss_instance()
        },
        &BossAbilityType {
            base_damage: 100_000.0,
            ..boss_type()
        },
        std::slice::from_ref(&m),
        &lookup,
        &roster(),
    );
    assert_eq!(taken(&hit20, 6), Some(85_000.0));
    // Hit at t=74 past the held end -> uncovered.
    let hit24 = compute_damage_per_player(
        &BossAbilityInstance {
            effect_time: 74.0,
            ..boss_instance()
        },
        &BossAbilityType {
            base_damage: 100_000.0,
            ..boss_type()
        },
        std::slice::from_ref(&m),
        &lookup,
        &roster(),
    );
    assert_eq!(taken(&hit24, 6), Some(100_000.0));
}

#[test]
fn intermediate_held_value_covers_inside_the_held_window_only() {
    // Held to 10s. Hit at t=58 (rel=8, inside) covered; t=62 (rel=12) not.
    let m = MitigationInstance {
        effect_time: 50.0,
        held_duration_seconds: Some(10.0),
        ..mit("s0", "synth.held_party_mit_15")
    };
    let inside = compute_damage_per_player(
        &BossAbilityInstance {
            effect_time: 58.0,
            ..boss_instance()
        },
        &BossAbilityType {
            base_damage: 100_000.0,
            ..boss_type()
        },
        std::slice::from_ref(&m),
        &lookup,
        &roster(),
    );
    assert_eq!(taken(&inside, 6), Some(85_000.0));
    let outside = compute_damage_per_player(
        &BossAbilityInstance {
            effect_time: 62.0,
            ..boss_instance()
        },
        &BossAbilityType {
            base_damage: 100_000.0,
            ..boss_type()
        },
        std::slice::from_ref(&m),
        &lookup,
        &roster(),
    );
    assert_eq!(taken(&outside, 6), Some(100_000.0));
}

#[test]
fn truncates_the_active_window_when_another_caster_mit_is_placed_in_the_hold_window() {
    // Passage-shape held to 23 (hold = 18s) on s0 at t=0. Rampart on s0 at
    // t=2 falls inside the hold window (0, 18) -> hold ends at t=2, active
    // truncates to (2 + 5) = 7. Hit at t=6 covered (15% party); hit at t=8
    // past the truncated end, no longer covered.
    let passage = MitigationInstance {
        id: "passage".to_string(),
        effect_time: 0.0,
        held_duration_seconds: Some(23.0),
        ..mit("s0", "synth.held_party_mit_15")
    };
    let rampart = MitigationInstance {
        id: "rampart".to_string(),
        effect_time: 2.0,
        ..mit("s0", "drk.rampart")
    };
    let mits = [passage, rampart];
    let hit6 = compute_damage_timeline(
        &[BossAbilityInstance {
            id: "h6".to_string(),
            effect_time: 6.0,
            ..boss_instance()
        }],
        &[BossAbilityType {
            base_damage: 100_000.0,
            ..boss_type()
        }],
        &mits,
        &lookup,
        &roster(),
        None,
    );
    assert_eq!(taken(&hit6["h6"], 6), Some(85_000.0));
    let hit8 = compute_damage_timeline(
        &[BossAbilityInstance {
            id: "h8".to_string(),
            effect_time: 8.0,
            ..boss_instance()
        }],
        &[BossAbilityType {
            base_damage: 100_000.0,
            ..boss_type()
        }],
        &mits,
        &lookup,
        &roster(),
        None,
    );
    // Past the truncated end (2 + 5 = 7, exclusive). Passage gone; Rampart
    // doesn't cover s6 (self-only on s0). Full damage to non-tank.
    assert_eq!(taken(&hit8["h8"], 6), Some(100_000.0));
}

#[test]
fn earliest_blocker_wins_when_multiple_mits_land_inside_the_hold_window() {
    // Passage held to 23 on s0. Rampart at t=5, Reprisal at t=3. Earlier
    // (Reprisal at t=3) defines the hold end -> truncated active = 3+5 = 8.
    let passage = MitigationInstance {
        id: "passage".to_string(),
        effect_time: 0.0,
        held_duration_seconds: Some(23.0),
        ..mit("s0", "synth.held_party_mit_15")
    };
    let rampart = MitigationInstance {
        id: "rampart".to_string(),
        effect_time: 5.0,
        ..mit("s0", "drk.rampart")
    };
    let reprisal = MitigationInstance {
        id: "reprisal".to_string(),
        effect_time: 3.0,
        ..mit("s0", "drk.reprisal")
    };
    let mut states: HashMap<String, MitInstanceState> = HashMap::new();
    compute_damage_timeline(
        &[],
        &[],
        &[passage, rampart, reprisal],
        &lookup,
        &roster(),
        Some(&mut states),
    );
    assert_eq!(
        states.get("passage").and_then(|s| s.dispelled_at),
        Some(8.0)
    );
}

#[test]
fn does_not_truncate_when_the_other_mit_lands_outside_the_hold_window() {
    // Passage held to 10 (hold = 5s) on s0. Rampart at t=7 is outside (0, 5].
    // No truncation; full 10s active. Hit at t=9 still covered.
    let passage = MitigationInstance {
        id: "passage".to_string(),
        effect_time: 0.0,
        held_duration_seconds: Some(10.0),
        ..mit("s0", "synth.held_party_mit_15")
    };
    let rampart = MitigationInstance {
        id: "rampart".to_string(),
        effect_time: 7.0,
        ..mit("s0", "drk.rampart")
    };
    let mut states: HashMap<String, MitInstanceState> = HashMap::new();
    let out = compute_damage_timeline(
        &[BossAbilityInstance {
            id: "h".to_string(),
            effect_time: 9.0,
            ..boss_instance()
        }],
        &[BossAbilityType {
            base_damage: 100_000.0,
            ..boss_type()
        }],
        &[passage, rampart],
        &lookup,
        &roster(),
        Some(&mut states),
    );
    assert_eq!(states.get("passage").and_then(|s| s.dispelled_at), None);
    assert_eq!(taken(&out["h"], 6), Some(85_000.0));
}

#[test]
fn does_not_truncate_when_the_held_value_equals_the_floor_no_hold_window() {
    // held = min_duration_seconds = 5 -> hold time = 0. No blocking window;
    // any caster mit placement is harmless.
    let passage = MitigationInstance {
        id: "passage".to_string(),
        effect_time: 0.0,
        // held_duration_seconds omitted -> defaults to min_duration_seconds (5).
        ..mit("s0", "synth.held_party_mit_15")
    };
    let rampart = MitigationInstance {
        id: "rampart".to_string(),
        effect_time: 2.0,
        ..mit("s0", "drk.rampart")
    };
    let mut states: HashMap<String, MitInstanceState> = HashMap::new();
    compute_damage_timeline(
        &[],
        &[],
        &[passage, rampart],
        &lookup,
        &roster(),
        Some(&mut states),
    );
    assert_eq!(states.get("passage").and_then(|s| s.dispelled_at), None);
}

#[test]
fn does_not_truncate_when_the_other_mit_is_on_a_different_caster_slot() {
    // Passage on s0, Rampart on s1 -- different caster. No interruption.
    let passage = MitigationInstance {
        id: "passage".to_string(),
        effect_time: 0.0,
        held_duration_seconds: Some(23.0),
        ..mit("s0", "synth.held_party_mit_15")
    };
    let rampart = MitigationInstance {
        id: "rampart".to_string(),
        effect_time: 5.0,
        ..mit("s1", "drk.rampart")
    };
    let mut states: HashMap<String, MitInstanceState> = HashMap::new();
    compute_damage_timeline(
        &[],
        &[],
        &[passage, rampart],
        &lookup,
        &roster(),
        Some(&mut states),
    );
    assert_eq!(states.get("passage").and_then(|s| s.dispelled_at), None);
}

#[test]
fn held_value_is_ignored_on_non_held_types_field_is_opt_in_via_min_duration_seconds() {
    // Rampart has no min_duration_seconds. Setting held_duration_seconds on
    // its instance must not change anything -- the helper returns
    // type.duration_seconds for non-held types. Hit at t=75 is outside
    // Rampart's 20s window regardless.
    let m = MitigationInstance {
        effect_time: 50.0,
        held_duration_seconds: Some(60.0),
        ..mit("s0", "drk.rampart")
    };
    let out = compute_damage_per_player(
        &BossAbilityInstance {
            effect_time: 75.0,
            ..boss_instance()
        },
        &BossAbilityType {
            base_damage: 100_000.0,
            ..boss_type()
        },
        std::slice::from_ref(&m),
        &lookup,
        &roster(),
    );
    // Tank takes 80k (Tank Mastery only). Without the floor-out, this would
    // have been 64k (Rampart 20% x Tank Mastery 80%).
    assert_eq!(taken(&out, 0), Some(80_000.0));
}

// ─── Tank Mastery ───────────────────────────────────────────────────────────

#[test]
fn tanks_take_80_percent_of_post_mit_damage_non_tanks_unchanged() {
    let result = compute_damage_per_player(
        &boss_instance(),
        &BossAbilityType {
            base_damage: 100_000.0,
            ..boss_type()
        },
        &[],
        &lookup,
        &roster(),
    );
    assert_eq!(taken(&result, 0), Some(80_000.0)); // DRK
    assert_eq!(taken(&result, 1), Some(80_000.0)); // WAR
    assert_eq!(taken(&result, 2), Some(100_000.0)); // SCH
    assert_eq!(taken(&result, 6), Some(100_000.0)); // BLM
}

// ─── Tiered mitigations ─────────────────────────────────────────────────────

/// One 100k hit at `t` against the given placements.
fn hit_at(t: f64, mits: &[MitigationInstance]) -> PlayerResults {
    compute_damage_per_player(
        &BossAbilityInstance {
            effect_time: t,
            ..boss_instance()
        },
        &BossAbilityType {
            base_damage: 100_000.0,
            ..boss_type()
        },
        mits,
        &lookup,
        &roster(),
    )
}

#[test]
fn hit_inside_inner_tier_window_applies_outer_times_inner_reduction() {
    // tiered_self_15 on s6 (non-tank) at t=50. Hit at t=52 -> rel=2, inside the
    // 0-4s inner tier. 100k x 0.85 (outer) x 0.85 (inner) = 72,250.
    let m = MitigationInstance {
        effect_time: 50.0,
        ..mit("s6", "synth.tiered_self_15")
    };
    let result = hit_at(52.0, &[m]);
    assert_eq!(taken(&result, 6), Some(72_250.0));
}

#[test]
fn hit_outside_inner_tier_window_but_inside_outer_applies_outer_only() {
    // Hit at t=56 -> rel=6, outside the 0-4s inner tier but inside outer 8s.
    // 100k x 0.85 = 85k.
    let m = MitigationInstance {
        effect_time: 50.0,
        ..mit("s6", "synth.tiered_self_15")
    };
    let result = hit_at(56.0, &[m]);
    assert_eq!(taken(&result, 6), Some(85_000.0));
}

#[test]
fn hit_outside_the_outer_window_applies_no_reduction_tier_irrelevant() {
    // Hit at t=60 -> rel=10, outside outer 8s. Full damage to non-tank.
    let m = MitigationInstance {
        effect_time: 50.0,
        ..mit("s6", "synth.tiered_self_15")
    };
    let result = hit_at(60.0, &[m]);
    assert_eq!(taken(&result, 6), Some(100_000.0));
}

#[test]
fn two_tiered_mits_overlapping_all_four_reductions_stack_multiplicatively() {
    // tiered_self_15 on s6 + tiered_party_10 placed by s0 (covers party including
    // s6). Hit at t=52 -> both inner tiers active. s6 (non-tank):
    // 100k x 0.85 x 0.85 x 0.90 x 0.90 = 58,522.5.
    let sheltron = MitigationInstance {
        id: "self15".to_string(),
        effect_time: 50.0,
        ..mit("s6", "synth.tiered_self_15")
    };
    let party = MitigationInstance {
        id: "party10".to_string(),
        effect_time: 50.0,
        ..mit("s0", "synth.tiered_party_10")
    };
    let result = hit_at(52.0, &[sheltron, party]);
    let got = taken(&result, 6).expect("s6 was hit");
    assert!(close(got, 58_522.5, 1e-4), "got {got}");
}

// ─── Conditional bonus ──────────────────────────────────────────────────────

/// `synth.conditional_target_10` cast by `caster` at `t`, targeting s6.
fn bonus_mit(caster: &str, t: f64) -> MitigationInstance {
    MitigationInstance {
        id: "bonus-1".to_string(),
        effect_time: t,
        target_slot_ids: strings(&["s6"]),
        ..mit(caster, "synth.conditional_target_10")
    }
}

fn gate_mit(caster: &str, type_id: &str, t: f64) -> MitigationInstance {
    MitigationInstance {
        id: "gate-1".to_string(),
        effect_time: t,
        ..mit(caster, type_id)
    }
}

#[test]
fn no_gate_active_at_cast_outer_only() {
    // conditional_target_10 cast by s0 (PLD), target s6 (non-tank). No gate
    // placed. 100k x 0.90 (outer 10%) = 90k.
    let result = hit_at(58.0, &[bonus_mit("s0", 55.0)]);
    assert_eq!(taken(&result, 6), Some(90_000.0));
}

#[test]
fn gate_active_on_caster_at_cast_outer_times_bonus() {
    // gate_a on s0 [50,70] covers bonus.effect_time=55 on same caster.
    // The bonus adds to the outer percentage: 100k x (1 - (10 + 10)%) = 80k.
    let result = hit_at(
        58.0,
        &[gate_mit("s0", "synth.gate_a", 50.0), bonus_mit("s0", 55.0)],
    );
    assert_eq!(taken(&result, 6), Some(80_000.0));
}

#[test]
fn either_required_gate_satisfies_the_condition_or_semantics() {
    // Only gate_b cast; bonus still satisfied because requires_active is a
    // disjunction. 100k x (1 - 20%) = 80k.
    let result = hit_at(
        58.0,
        &[gate_mit("s0", "synth.gate_b", 50.0), bonus_mit("s0", 55.0)],
    );
    assert_eq!(taken(&result, 6), Some(80_000.0));
}

#[test]
fn gate_cast_by_a_different_slot_does_not_satisfy() {
    // gate_a on s1 (different PLD). instance_reaches for affects="self" only
    // returns true for the gate's own caster, so the s0 bonus sees no gate.
    // Outer only: 100k x 0.90 = 90k.
    let result = hit_at(
        58.0,
        &[gate_mit("s1", "synth.gate_a", 50.0), bonus_mit("s0", 55.0)],
    );
    assert_eq!(taken(&result, 6), Some(90_000.0));
}

#[test]
fn gate_active_in_past_but_window_does_not_cover_cast_time() {
    // gate_a on s0 [10,30]; bonus.effect_time=55 outside gate window. Outer only.
    let result = hit_at(
        58.0,
        &[gate_mit("s0", "synth.gate_a", 10.0), bonus_mit("s0", 55.0)],
    );
    assert_eq!(taken(&result, 6), Some(90_000.0));
}

#[test]
fn cast_time_snapshot_gate_falls_off_mid_window_bonus_still_applies() {
    // gate_a truncated by overlap (no -- gate_a is alone). Use a short-window
    // shape: place gate_a at t=50 with its natural 20s duration, but place the
    // bonus near the end of the gate window so the hit lands AFTER the gate
    // expires. gate [50,70], bonus cast at 65 => snapshot satisfied. Hit at 72
    // is past gate's [50,70] but inside bonus [65,73]. Bonus applies:
    // 100k x (1 - 20%) = 80k. (Per-hit eval would yield 90k.)
    let result = hit_at(
        72.0,
        &[gate_mit("s0", "synth.gate_a", 50.0), bonus_mit("s0", 65.0)],
    );
    assert_eq!(taken(&result, 6), Some(80_000.0));
}

#[test]
fn bonus_does_not_apply_outside_the_bonus_mits_own_active_window() {
    // Bonus cast at 55 with 8s duration => window [55,63]. Hit at 65 is past
    // the bonus window -- even with the gate, the bonus mit no longer covers
    // the hit at all. Full damage.
    let result = hit_at(
        65.0,
        &[gate_mit("s0", "synth.gate_a", 50.0), bonus_mit("s0", 55.0)],
    );
    assert_eq!(taken(&result, 6), Some(100_000.0));
}
