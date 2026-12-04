//! Part of the `damage` tests (see `mod.rs` for the fixtures): % mit behavior,
//! stack, barriers, cross-type consume, and `consumes_many` dispels.

use std::collections::HashMap;

use super::*;
use crate::domain::damage::{
    compute_damage_per_player, compute_damage_timeline, MitInstanceState, PLAYER_MAX_HP,
};
use crate::domain::types::PlayerSlot;

// ─── Local helpers ──────────────────────────────────────────────────────────

/// A placement with an explicit id and effect_time.
fn mit_at(id: &str, slot: &str, type_id: &str, effect_time: f64) -> MitigationInstance {
    MitigationInstance {
        id: id.to_string(),
        effect_time,
        ..mit(slot, type_id)
    }
}

/// A boss ability instance with an explicit id and effect_time.
fn hit_at(id: &str, effect_time: f64) -> BossAbilityInstance {
    BossAbilityInstance {
        id: id.to_string(),
        effect_time,
        ..boss_instance()
    }
}

/// A boss ability type with the given base damage.
fn boss_with_damage(base_damage: f64) -> BossAbilityType {
    BossAbilityType {
        base_damage,
        ..boss_type()
    }
}

/// Expected result for a full-HP (100k) player: `hp_before` and `max_hp` are both
/// 100_000.
fn full_hp(
    damage_taken_to_hp: f64,
    hp_after: f64,
    active_shields_after: f64,
) -> Option<PerPlayerHitResult> {
    Some(PerPlayerHitResult {
        damage_taken_to_hp,
        hp_after,
        active_shields_after,
        hp_before: 100_000.0,
        max_hp: 100_000.0,
    })
}

fn taken(result: &PlayerResults, idx: usize) -> Option<f64> {
    result[idx].map(|r| r.damage_taken_to_hp)
}

/// Expectations for the two tanks (s0, s1) followed by the six non-tanks.
fn tanks_then_rest(tank: f64, rest: f64) -> Vec<Option<f64>> {
    let mut v = vec![Some(tank), Some(tank)];
    v.extend(std::iter::repeat_n(Some(rest), 6));
    v
}

// ─── Per-hit % mit, with Tank Mastery ───────────────────────────

#[test]
fn returns_base_damage_for_non_tanks_tanks_take_80_percent_tank_mastery() {
    let result = compute_damage_per_player(&boss_instance(), &boss_type(), &[], &lookup, &roster());
    assert_eq!(dmg(&result), tanks_then_rest(80_000.0, 100_000.0));
}

#[test]
fn applies_a_single_party_mit_multiplicatively_tanks_also_get_tank_mastery() {
    // Dark Missionary: 10% magical party mit. Non-tank: 100k × 0.9 = 90k.
    // Tank: 100k × 0.9 × 0.8 = 72k.
    let m = mit("s0", "drk.dark_missionary");
    let result =
        compute_damage_per_player(&boss_instance(), &boss_type(), &[m], &lookup, &roster());
    assert_eq!(dmg(&result), tanks_then_rest(72_000.0, 90_000.0));
}

#[test]
fn stacks_party_plus_boss_debuff_multiplicatively() {
    // 10% × 10% — non-tank: 100k × 0.9 × 0.9 = 81k; tank: × 0.8 = 64,800
    let dm = mit("s0", "drk.dark_missionary");
    let rp = MitigationInstance {
        id: "mit-rp".to_string(),
        ..mit("s0", "drk.reprisal")
    };
    let result = compute_damage_per_player(
        &boss_instance(),
        &boss_type(),
        &[dm, rp],
        &lookup,
        &roster(),
    );
    assert_eq!(dmg(&result), tanks_then_rest(64_800.0, 81_000.0));
}

#[test]
fn skips_boss_debuff_mits_when_the_boss_ability_is_not_targetable() {
    // Same setup as the multiplicative-stack test, but boss_targetable=false:
    // Reprisal can't land on an untargetable boss, so only Dark Missionary
    // applies. Non-tank: 100k × 0.9 = 90k; tank: × 0.8 = 72k. Party mit
    // (Dark Missionary) still applies normally.
    let dm = mit("s0", "drk.dark_missionary");
    let rp = MitigationInstance {
        id: "mit-rp".to_string(),
        ..mit("s0", "drk.reprisal")
    };
    let result = compute_damage_per_player(
        &boss_instance(),
        &BossAbilityType {
            boss_targetable: false,
            ..boss_type()
        },
        &[dm, rp],
        &lookup,
        &roster(),
    );
    assert_eq!(dmg(&result), tanks_then_rest(72_000.0, 90_000.0));
}

#[test]
fn self_mits_apply_only_to_the_owner_others_get_baseline_with_tank_mastery() {
    // Rampart (20% self) on s0 (tank). s0: 100k × 0.8 (Rampart) × 0.8 (TM) = 64k
    // s1 (tank, no Rampart): 80k. s2-s7 (non-tank): 100k.
    let m = mit("s0", "drk.rampart");
    let result =
        compute_damage_per_player(&boss_instance(), &boss_type(), &[m], &lookup, &roster());
    assert_eq!(taken(&result, 0), Some(64_000.0));
    assert_eq!(taken(&result, 1), Some(80_000.0));
    for i in 2..8 {
        assert_eq!(taken(&result, i), Some(100_000.0));
    }
}

#[test]
fn skips_mits_whose_damage_type_does_not_match_the_hit() {
    // Dark Missionary is magical-only; physical hit → no mitigation,
    // tanks still take 80% via Tank Mastery.
    let m = mit("s0", "drk.dark_missionary");
    let result = compute_damage_per_player(
        &boss_instance(),
        &BossAbilityType {
            damage_type: DamageType::Physical,
            ..boss_type()
        },
        &[m],
        &lookup,
        &roster(),
    );
    assert_eq!(dmg(&result), tanks_then_rest(80_000.0, 100_000.0));
}

#[test]
fn returns_null_for_non_target_players_on_a_targeted_hit() {
    // Targeted at s0 (tank). Only s0 sees a result; s0 takes 80k (Tank Mastery).
    let result = compute_damage_per_player(
        &BossAbilityInstance {
            target_slot_ids: strings(&["s0"]),
            ..boss_instance()
        },
        &BossAbilityType {
            target_pattern: TargetPattern::Targeted,
            ..boss_type()
        },
        &[],
        &lookup,
        &roster(),
    );
    assert_eq!(taken(&result, 0), Some(80_000.0));
    for r in &result[1..] {
        assert!(r.is_none());
    }
}

#[test]
fn ignores_mits_outside_the_temporal_window() {
    // Mit at t=0, duration 15s; hit at t=60 → out of window. Tanks still
    // take 80% via Tank Mastery.
    let m = mit_at("m", "s0", "drk.dark_missionary", 0.0);
    let result =
        compute_damage_per_player(&boss_instance(), &boss_type(), &[m], &lookup, &roster());
    assert_eq!(dmg(&result), tanks_then_rest(80_000.0, 100_000.0));
}

// ─── Stack damage split ─────────────────────────────────────────────────────

#[test]
fn stack_splits_base_damage_evenly_across_picked_targets() {
    // 150k total ÷ 3 picked = 50k each pre-mit. s0 tank → ×0.8 = 40k;
    // s4 and s5 non-tanks → 50k. Untargeted slots return None.
    let result = compute_damage_per_player(
        &BossAbilityInstance {
            target_slot_ids: strings(&["s0", "s4", "s5"]),
            ..boss_instance()
        },
        &BossAbilityType {
            target_pattern: TargetPattern::Stack,
            base_damage: 150_000.0,
            ..boss_type()
        },
        &[],
        &lookup,
        &roster(),
    );
    assert_eq!(taken(&result, 0), Some(40_000.0));
    assert_eq!(taken(&result, 4), Some(50_000.0));
    assert_eq!(taken(&result, 5), Some(50_000.0));
    for r in [1, 2, 3, 6, 7].map(|i| result[i]) {
        assert!(r.is_none());
    }
}

#[test]
fn stack_applies_each_players_mits_to_their_share_not_the_pre_split_total() {
    // 200k ÷ 4 non-tank targets = 50k each. Self-shield 30% on s6 (BLM,
    // 100k cap) seeds a 30k pool against a 50k share → 20k bleeds to HP.
    let shield = mit_at("m", "s6", "synth.self_shield_30", 55.0);
    let result = compute_damage_per_player(
        &BossAbilityInstance {
            target_slot_ids: strings(&["s4", "s5", "s6", "s7"]),
            ..boss_instance()
        },
        &BossAbilityType {
            target_pattern: TargetPattern::Stack,
            base_damage: 200_000.0,
            ..boss_type()
        },
        &[shield],
        &lookup,
        &roster(),
    );
    assert_eq!(taken(&result, 4), Some(50_000.0));
    assert_eq!(taken(&result, 5), Some(50_000.0));
    assert_eq!(taken(&result, 6), Some(20_000.0));
    assert_eq!(taken(&result, 7), Some(50_000.0));
}

#[test]
fn one_target_stack_matches_a_targeted_hit_at_the_same_slot() {
    let one_target = || BossAbilityInstance {
        target_slot_ids: strings(&["s0"]),
        ..boss_instance()
    };
    let stack = compute_damage_per_player(
        &one_target(),
        &BossAbilityType {
            target_pattern: TargetPattern::Stack,
            ..boss_type()
        },
        &[],
        &lookup,
        &roster(),
    );
    let targeted = compute_damage_per_player(
        &one_target(),
        &BossAbilityType {
            target_pattern: TargetPattern::Targeted,
            ..boss_type()
        },
        &[],
        &lookup,
        &roster(),
    );
    assert_eq!(taken(&stack, 0), taken(&targeted, 0));
}

// ─── Shielded mitigations ───────────────────────────────────────────────────

#[test]
fn single_shield_partial_absorb_leaves_shield_with_hp_remaining() {
    // s6 (BLM, non-tank): 30% × 100k = 30k shield. Hit: 100k damage; mit takes
    // 0; barrier absorbs 30k; HP loses 70k.
    let shield = mit_at("m", "s6", "synth.self_shield_30", 55.0);
    let result = compute_damage_per_player(
        &boss_instance(),
        &boss_type(),
        &[shield],
        &lookup,
        &roster(),
    );
    assert_eq!(result[6], full_hp(70_000.0, 30_000.0, 0.0));
}

#[test]
fn single_shield_exact_absorb_depletes_the_shield_hp_untouched() {
    // s6: 30% × 100k = 30k shield against a 30k hit.
    let shield = mit_at("m", "s6", "synth.self_shield_30", 55.0);
    let result = compute_damage_per_player(
        &boss_instance(),
        &boss_with_damage(30_000.0),
        &[shield],
        &lookup,
        &roster(),
    );
    assert_eq!(result[6], full_hp(0.0, 100_000.0, 0.0));
}

#[test]
fn single_shield_overkill_shield_absorbs_to_zero_then_hp_takes_the_rest() {
    // s6: 30k shield against a 50k hit → shield depleted, HP takes 20k.
    let shield = mit_at("m", "s6", "synth.self_shield_30", 55.0);
    let result = compute_damage_per_player(
        &boss_instance(),
        &boss_with_damage(50_000.0),
        &[shield],
        &lookup,
        &roster(),
    );
    assert_eq!(result[6], full_hp(20_000.0, 80_000.0, 0.0));
}

#[test]
fn two_stacked_shields_on_one_player_soonest_to_expire_drained_first() {
    // s6: shield A at t=50, 20s duration → expires t=70. shield B at t=55,
    // 10s duration → expires t=65 (sooner). Hit at t=60 for 25k.
    // 20k shield B drains first (still leaves 5k of B, but B's hp_remaining =
    // selfShield30 → 30k HP pool, 20s duration.
    // selfShield20 → 20k HP pool, 10s duration. Shorter expiry drains first.
    let shield_a = mit_at("mit-a", "s6", "synth.self_shield_30", 50.0); // 30k pool, expires t=50+20=70
    let shield_b = mit_at("mit-b", "s6", "synth.self_shield_20", 55.0); // 20k pool, expires t=55+10=65 (sooner)
                                                                        // 25k hit at t=60: B (20k) depletes first, A absorbs the remaining 5k.
    let result = compute_damage_per_player(
        &hit_at("hit-1", 60.0),
        &boss_with_damage(25_000.0),
        &[shield_a, shield_b],
        &lookup,
        &roster(),
    );
    // A had 30k, absorbed 5k → 25k left
    assert_eq!(result[6], full_hp(0.0, 100_000.0, 25_000.0));
}

#[test]
fn two_stacked_shields_equal_expiry_oldest_applied_drained_first() {
    // shieldA at t=50 with 15s duration; shieldB at t=55 with 10s duration —
    // both expire at t=65. Tiebreak by applied_at: A (t=50) drains first.
    let shield_a = mit_at("mit-a", "s6", "synth.self_shield_30", 50.0);
    // override duration so both expire at same time via type
    let custom_a = MitigationType {
        duration_seconds: 15.0,
        ..TYPES.selfShield30.clone()
    };
    let custom_b = MitigationType {
        duration_seconds: 10.0,
        ..TYPES.selfShield20.clone()
    };
    let custom_lookup = |id: &str| -> Option<&MitigationType> {
        if id == custom_a.id {
            return Some(&custom_a);
        }
        if id == custom_b.id {
            return Some(&custom_b);
        }
        lookup(id)
    };
    let shield_b = mit_at("mit-b", "s6", "synth.self_shield_20", 55.0);
    // 25k hit at t=60. A (30k pool) drains first → A has 5k left, B untouched.
    let result = compute_damage_per_player(
        &hit_at("hit-1", 60.0),
        &boss_with_damage(25_000.0),
        &[shield_a, shield_b],
        &custom_lookup,
        &roster(),
    );
    // A 5k + B 20k untouched
    assert_eq!(result[6], full_hp(0.0, 100_000.0, 25_000.0));
}

#[test]
fn shield_expires_unconsumed_pool_dropped_at_expires_at() {
    // shield at t=10, 20s duration → expires t=30. Hit at t=40 → no shield.
    // s6 non-tank takes full 50k to HP.
    let shield = mit_at("m", "s6", "synth.self_shield_30", 10.0);
    let result = compute_damage_per_player(
        &hit_at("hit-1", 40.0),
        &boss_with_damage(50_000.0),
        &[shield],
        &lookup,
        &roster(),
    );
    assert_eq!(result[6], full_hp(50_000.0, 50_000.0, 0.0));
}

#[test]
fn combo_entry_percent_mit_applied_before_barrier_both_visible_on_the_result() {
    // PLD-style combo: 40% all-mit + 15% max-HP barrier on tank s0.
    // 100k base × 0.6 (mit) × 0.8 (Tank Mastery) = 48k post-%.
    // 15k barrier absorbs first → HP takes 48k − 15k = 33k. HP after = 67k.
    let combo = mit_at("m", "s0", "synth.combo_guardian", 55.0);
    let result =
        compute_damage_per_player(&boss_instance(), &boss_type(), &[combo], &lookup, &roster());
    assert_eq!(result[0], full_hp(33_000.0, 67_000.0, 0.0));
}

#[test]
fn multi_charge_re_cast_on_the_same_recipient_overwrites_refresh_not_stack() {
    // Same ability dropped twice on s6: the second cast overwrites the first.
    // The engine drops A's pool at B.effect_time and seeds B fresh — partial
    // hp on A is discarded; no additive stacking on the same (type, recipient).
    let a = mit_at("mit-a", "s6", "synth.self_shield_20x2", 50.0);
    let b = mit_at("mit-b", "s6", "synth.self_shield_20x2", 52.0);
    // 30k hit at t=60: only B's pool (20k) absorbs. A is gone.
    let result = compute_damage_per_player(
        &hit_at("hit-1", 60.0),
        &boss_with_damage(30_000.0),
        &[a, b],
        &lookup,
        &roster(),
    );
    assert_eq!(result[6], full_hp(10_000.0, 90_000.0, 0.0));
}

#[test]
fn multi_charge_two_casts_on_different_recipients_seed_independent_pools() {
    // Same charged ability targeting different players: no overwrite (the
    // (type, recipient) keys differ), both pools remain active.
    let a = MitigationInstance {
        target_slot_ids: strings(&["s6"]),
        ..mit_at("mit-a", "s0", "synth.tos_shield_20x2", 50.0)
    };
    let b = MitigationInstance {
        target_slot_ids: strings(&["s7"]),
        ..mit_at("mit-b", "s0", "synth.tos_shield_20x2", 52.0)
    };
    let result = compute_damage_per_player(
        &hit_at("hit-1", 60.0),
        &boss_with_damage(30_000.0),
        &[a, b],
        &lookup,
        &roster(),
    );
    // s6 and s7 each have their own 20k pool; 30k hit drains 20k → HP loses 10k.
    assert_eq!(result[6], full_hp(10_000.0, 90_000.0, 0.0));
    assert_eq!(result[7], full_hp(10_000.0, 90_000.0, 0.0));
}

#[test]
fn multi_charge_percent_mit_re_cast_on_the_same_target_overwrites_coverage_windows() {
    // Two charged % mit casts on the same recipient. The earlier one's window
    // truncates at the later's start (exclusive); the later runs its natural
    // duration. Hits inside the overlap region are covered by exactly one — no
    // double-stacking.
    let a = MitigationInstance {
        target_slot_ids: strings(&["s6"]),
        ..mit_at("mit-a", "s0", "synth.tos_mit_10x2", 0.0)
    };
    let b = MitigationInstance {
        target_slot_ids: strings(&["s6"]),
        ..mit_at("mit-b", "s0", "synth.tos_mit_10x2", 5.0)
    };
    let mits = [a, b];
    // Hit at t=3: only A covers (B hasn't started). 100k × 0.9 = 90k.
    let hit3 = compute_damage_per_player(
        &hit_at("hit-3", 3.0),
        &boss_with_damage(100_000.0),
        &mits,
        &lookup,
        &roster(),
    );
    assert_eq!(taken(&hit3, 6), Some(90_000.0));
    // Hit at t=8: B covers (A truncated at 5); single 10% applied, not 19%.
    let hit8 = compute_damage_per_player(
        &hit_at("hit-8", 8.0),
        &boss_with_damage(100_000.0),
        &mits,
        &lookup,
        &roster(),
    );
    assert_eq!(taken(&hit8, 6), Some(90_000.0));
}

#[test]
fn party_shield_with_heterogeneous_slot_hp_sizes_pools_per_recipient() {
    let mut custom_roster = roster();
    custom_roster[0] = PlayerSlot {
        hp: Some(200_000.0),
        ..PlayerSlot::new("s0", Job::DRK)
    };
    custom_roster[1] = PlayerSlot {
        hp: Some(200_000.0),
        ..PlayerSlot::new("s1", Job::WAR)
    };
    // 15% party shield → tanks get 30k pools, non-tanks get 15k pools.
    let shield = mit_at("m", "s1", "synth.party_shield_15", 55.0);
    // 20k hit. Tank s0: 20k × 0.8 = 16k → shield absorbs all → HP untouched.
    // Non-tank s2: 20k → 15k absorbed by shield, HP takes 5k.
    let result = compute_damage_per_player(
        &boss_instance(),
        &boss_with_damage(20_000.0),
        &[shield],
        &lookup,
        &custom_roster,
    );
    let r0 = result[0].expect("s0 result");
    assert_eq!(r0.damage_taken_to_hp, 0.0);
    assert_eq!(r0.hp_after, 200_000.0);
    assert_eq!(r0.active_shields_after, 14_000.0); // 30k − 16k
    let r2 = result[2].expect("s2 result");
    assert_eq!(r2.damage_taken_to_hp, 5_000.0);
    assert_eq!(r2.hp_after, 95_000.0);
    assert_eq!(r2.active_shields_after, 0.0);
}

#[test]
fn slot_hp_undefined_falls_back_to_player_max_hp_for_pool_sizing() {
    assert_eq!(PLAYER_MAX_HP, 100_000.0);
    // No hp set on s6 → pool sized off 100k → 30% × 100k = 30k.
    let shield = mit_at("m", "s6", "synth.self_shield_30", 55.0);
    let result = compute_damage_per_player(
        &boss_instance(),
        &boss_with_damage(10_000.0),
        &[shield],
        &lookup,
        &roster(),
    );
    // 10k absorbed by shield, 20k left in pool.
    assert_eq!(result[6], full_hp(0.0, 100_000.0, 20_000.0));
}

// ─── Cross-type consume (Grassa → Coat) ─────────────────────────────────────

#[test]
fn consumer_fires_while_consumed_is_active_casters_prior_pool_dropped_party_pool_seeded() {
    // selfShield20 on s6 (BLM, non-tank) at t=50: 20k pool, expires t=60.
    // Consumer at t=55 on s6: caster's 20k pool dropped, 10k party pool
    // seeded on all 8 slots, expires t=65.
    let coat = mit_at("coat", "s6", "synth.self_shield_20", 50.0);
    let grassa = mit_at("grassa", "s6", "synth.consumer_party_10", 55.0);
    // 5k raidwide hit at t=58. Caster pool from selfShield20 should be gone;
    // each player's 10k party pool from the consumer should absorb the hit.
    let hit = hit_at("h", 58.0);
    let out = compute_damage_timeline(
        &[hit],
        &[boss_with_damage(5_000.0)],
        &[coat, grassa],
        &lookup,
        &roster(),
        None,
    );
    // Non-tank s6: 5k absorbed by the 10k party pool, HP untouched, 5k left.
    assert_eq!(out["h"][6], full_hp(0.0, 100_000.0, 5_000.0));
    // Non-tank s2 (got party pool but never had a selfShield20):
    assert_eq!(out["h"][2], full_hp(0.0, 100_000.0, 5_000.0));
}

#[test]
fn consumer_fires_without_the_consumed_active_engine_still_seeds_the_consumers_pool() {
    // Soft-warn semantics: conflict reported by detect_conflicts, but the
    // engine does not block placement — the consumer's own pool still applies.
    let grassa = mit_at("grassa", "s6", "synth.consumer_party_10", 55.0);
    let hit = hit_at("h", 58.0);
    let out = compute_damage_timeline(
        &[hit],
        &[boss_with_damage(5_000.0)],
        &[grassa],
        &lookup,
        &roster(),
        None,
    );
    assert_eq!(out["h"][6], full_hp(0.0, 100_000.0, 5_000.0));
}

#[test]
fn consumed_pool_on_the_caster_is_dropped_not_retained_alongside_the_consumer() {
    // selfShield20 on s6 at t=50 (20k pool). Consumer at t=55 (10k party pool).
    // 25k hit at t=58 on s6 (non-tank): without consume, s6 would absorb 20k
    // (selfShield20, expires t=60, sooner) + 5k (consumer) = 25k → HP untouched.
    // WITH consume, only the 10k consumer pool remains → 15k hits HP.
    let coat = mit_at("coat", "s6", "synth.self_shield_20", 50.0);
    let grassa = mit_at("grassa", "s6", "synth.consumer_party_10", 55.0);
    let hit = hit_at("h", 58.0);
    let out = compute_damage_timeline(
        &[hit],
        &[boss_with_damage(25_000.0)],
        &[coat, grassa],
        &lookup,
        &roster(),
        None,
    );
    assert_eq!(out["h"][6], full_hp(15_000.0, 85_000.0, 0.0));
}

// ─── Multi-target opportunistic dispel (consumes_many) ──────────────────────

#[test]
fn consumes_many_ends_a_percent_mit_on_the_caster_slot_at_the_consumers_effect_time() {
    // Damnation-shape on s6 at t=50 (40% all, 15s window — covers t=58).
    // Multi-consumer on s6 at t=55 dispels it.
    let damnation = mit_at("damn", "s6", "synth.dispellable_mit_40", 50.0);
    let shake = mit_at("shake", "s6", "synth.multi_consumer", 55.0);
    // Hit at t=58: damnation dispelled; shake's barrier seeded at +2pp for the
    // one dispelled type = 17k. 50_000 → 50_000 post-mit → 17_000 absorbed →
    // 33_000 to HP.
    let hit = hit_at("h", 58.0);
    let out = compute_damage_timeline(
        &[hit],
        &[boss_with_damage(50_000.0)],
        &[damnation, shake],
        &lookup,
        &roster(),
        None,
    );
    assert_eq!(out["h"][6], full_hp(33_000.0, 67_000.0, 0.0));
}

#[test]
fn consumes_many_leaves_the_percent_mit_intact_for_hits_before_the_consumer_fires() {
    let damnation = mit_at("damn", "s6", "synth.dispellable_mit_40", 50.0);
    let shake = mit_at("shake", "s6", "synth.multi_consumer", 55.0);
    // Hit at t=52, before shake fires: damnation's 40% still applies. 50k
    // base → 30k post-mit → no shield (shake hasn't seeded yet) → 30k to HP.
    let hit = hit_at("h", 52.0);
    let out = compute_damage_timeline(
        &[hit],
        &[boss_with_damage(50_000.0)],
        &[damnation, shake],
        &lookup,
        &roster(),
        None,
    );
    assert_eq!(out["h"][6], full_hp(30_000.0, 70_000.0, 0.0));
}

#[test]
fn consumes_many_ends_a_max_hp_buff_pct_contribution_on_the_caster_at_the_consumers_effect_time() {
    // Thrill-shape on s6 at t=50 (+20% max HP, 10s window — covers t=58).
    let thrill = mit_at("thrill", "s6", "synth.self_buff_20", 50.0);
    let shake = mit_at("shake", "s6", "synth.multi_consumer", 55.0);
    // Hit at t=58: thrill dispelled, caster's cap back to base 100_000.
    // Shake's barrier sized off post-dispel cap (100_000) with +2pp bonus for
    // the one dispelled type → 17_000. 50_000 → 50_000 post-mit → 17_000
    // absorbed → 33_000 to HP.
    let hit = hit_at("h", 58.0);
    let out = compute_damage_timeline(
        &[hit],
        &[boss_with_damage(50_000.0)],
        &[thrill, shake],
        &lookup,
        &roster(),
        None,
    );
    assert_eq!(out["h"][6], full_hp(33_000.0, 67_000.0, 0.0));
}

#[test]
fn consumes_many_dispels_a_tiered_mits_outer_and_tier_together_when_truncated_past_the_tier_window()
{
    // Bloodwhetting-shape on s6 at t=50 (15% outer / 8s, tier 15% 0–4s).
    let blood = mit_at("blood", "s6", "synth.tiered_self_15", 50.0);
    let shake = mit_at("shake", "s6", "synth.multi_consumer", 55.0);
    // Hit at t=56: blood would normally apply outer 15% (tier expired at
    // t=54). With dispel at t=55, blood is gone entirely. 50_000 base →
    // 50_000 post-mit → 17_000 absorbed by shake (one dispel bonus) → 33_000
    // to HP.
    let hit = hit_at("h", 56.0);
    let out = compute_damage_timeline(
        &[hit],
        &[boss_with_damage(50_000.0)],
        &[blood, shake],
        &lookup,
        &roster(),
        None,
    );
    assert_eq!(out["h"][6], full_hp(33_000.0, 67_000.0, 0.0));
}

#[test]
fn consumes_many_is_a_no_op_when_no_listed_type_is_up_at_the_consumers_effect_time() {
    // Shake alone — its own 15k barrier should still seed and absorb cleanly.
    let shake = mit_at("shake", "s6", "synth.multi_consumer", 55.0);
    let hit = hit_at("h", 58.0);
    let out = compute_damage_timeline(
        &[hit],
        &[boss_with_damage(20_000.0)],
        &[shake],
        &lookup,
        &roster(),
        None,
    );
    assert_eq!(out["h"][6], full_hp(5_000.0, 95_000.0, 0.0));
}

#[test]
fn consumes_many_does_not_dispel_a_type_not_listed_in_consumes_many() {
    // Rampart-shape (drk.rampart, 20% all / 20s) is not in multi_consumer's
    // consumes_many — it must remain active after shake fires.
    let rampart = mit_at("ramp", "s6", "drk.rampart", 50.0);
    let shake = mit_at("shake", "s6", "synth.multi_consumer", 55.0);
    // Hit at t=58: rampart's 20% still applied. 50_000 → 40_000 post-mit
    // → 15_000 absorbed → 25_000 to HP.
    let hit = hit_at("h", 58.0);
    let out = compute_damage_timeline(
        &[hit],
        &[boss_with_damage(50_000.0)],
        &[rampart, shake],
        &lookup,
        &roster(),
        None,
    );
    assert_eq!(out["h"][6], full_hp(25_000.0, 75_000.0, 0.0));
}

#[test]
fn consumes_many_dispels_only_the_casters_instance_not_another_slots_same_type_instance() {
    // Two Damnations: one on s5 (other slot), one on s6 (the shake caster).
    // Shake on s6 should only dispel s6's instance.
    let damnation_s5 = mit_at("damn-s5", "s5", "synth.dispellable_mit_40", 50.0);
    let damnation_s6 = mit_at("damn-s6", "s6", "synth.dispellable_mit_40", 50.0);
    let shake = mit_at("shake", "s6", "synth.multi_consumer", 55.0);
    let hit = hit_at("h", 58.0);
    let out = compute_damage_timeline(
        &[hit],
        &[boss_with_damage(50_000.0)],
        &[damnation_s5, damnation_s6, shake],
        &lookup,
        &roster(),
        None,
    );
    // Shake's bonus is per-cast (count=1 — only s6's damnation was dispelled),
    // applied uniformly. Every slot gets a 17k barrier.
    // s5 still has its 40% damnation: 50_000 → 30_000 → 17_000 absorbed →
    // 13_000 to HP.
    assert_eq!(out["h"][5], full_hp(13_000.0, 87_000.0, 0.0));
    // s6 dispelled: 50_000 → 50_000 → 17_000 absorbed → 33_000 to HP.
    assert_eq!(out["h"][6], full_hp(33_000.0, 67_000.0, 0.0));
}

#[test]
fn consumes_many_stacks_the_per_dispelled_effect_bonus_to_21_percent_when_all_three_are_dispelled()
{
    let thrill = mit_at("thrill", "s6", "synth.self_buff_20", 50.0);
    let damnation = mit_at("damn", "s6", "synth.dispellable_mit_40", 50.0);
    let blood = mit_at("blood", "s6", "synth.tiered_self_15", 50.0);
    let shake = mit_at("shake", "s6", "synth.multi_consumer", 55.0);
    // Hit at t=56: all three dispelled, cap back to base. Shake barrier =
    // (15 + 3×2)% = 21_000. 50_000 → 50_000 post-mit → 21_000 absorbed →
    // 29_000 to HP.
    let hit = hit_at("h", 56.0);
    let out = compute_damage_timeline(
        &[hit],
        &[boss_with_damage(50_000.0)],
        &[thrill, damnation, blood, shake],
        &lookup,
        &roster(),
        None,
    );
    assert_eq!(out["h"][6], full_hp(29_000.0, 71_000.0, 0.0));
}

#[test]
fn consumes_many_records_dispelled_at_on_each_dispelled_target_instance() {
    let damnation = mit_at("damn", "s6", "synth.dispellable_mit_40", 50.0);
    let shake = mit_at("shake", "s6", "synth.multi_consumer", 55.0);
    let mut states: HashMap<String, MitInstanceState> = HashMap::new();
    compute_damage_timeline(
        &[],
        &[],
        &[damnation, shake],
        &lookup,
        &roster(),
        Some(&mut states),
    );
    assert_eq!(states["damn"].dispelled_at, Some(55.0));
    assert_eq!(states.get("shake").and_then(|s| s.dispelled_at), None);
}

#[test]
fn consumes_many_sets_dispel_bonus_applied_on_the_consumer_when_at_least_one_type_was_dispelled() {
    let damnation = mit_at("damn", "s6", "synth.dispellable_mit_40", 50.0);
    let shake = mit_at("shake", "s6", "synth.multi_consumer", 55.0);
    let mut states: HashMap<String, MitInstanceState> = HashMap::new();
    compute_damage_timeline(
        &[],
        &[],
        &[damnation, shake],
        &lookup,
        &roster(),
        Some(&mut states),
    );
    assert_eq!(states["shake"].dispel_bonus_applied, Some(true));
}

#[test]
fn consumes_many_leaves_dispel_bonus_applied_unset_when_nothing_was_dispelled() {
    let shake = mit_at("shake", "s6", "synth.multi_consumer", 55.0);
    let mut states: HashMap<String, MitInstanceState> = HashMap::new();
    compute_damage_timeline(&[], &[], &[shake], &lookup, &roster(), Some(&mut states));
    assert_eq!(
        states.get("shake").and_then(|s| s.dispel_bonus_applied),
        None
    );
}

// `Iterator::sum` of f64 starts at -0.0, but a player without pools must report +0.
#[test]
fn active_shields_after_is_positive_zero_for_a_player_without_barrier_pools() {
    let result =
        compute_damage_per_player(&boss_instance(), &boss_type(), &[], &|_| None, &roster());
    for r in result.iter().flatten() {
        assert!(r.active_shields_after.is_sign_positive());
        assert_eq!(r.active_shields_after, 0.0);
    }
}
