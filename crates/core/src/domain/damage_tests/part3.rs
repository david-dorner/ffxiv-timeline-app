//! Part of the `damage` tests (see `mod.rs` for the fixtures): shields vs HP
//! across hits, max-HP buffs, cross-type non-stacking, the conflict / lethality edge cases
//! and `aggregate_damage_by_time` (including Carried HP).

use std::collections::HashMap;

use super::*;
use crate::domain::damage::{
    aggregate_damage_by_time, compute_damage_per_player, compute_damage_timeline,
    effective_cooldown_seconds, MitInstanceState,
};
use crate::domain::test_support::with_slot_job;
use crate::domain::types::JobOrUnset;

/// Shorthand for the expected `PerPlayerHitResult`.
fn res(
    damage_taken_to_hp: f64,
    hp_after: f64,
    active_shields_after: f64,
    hp_before: f64,
    max_hp: f64,
) -> PerPlayerHitResult {
    PerPlayerHitResult {
        damage_taken_to_hp,
        hp_after,
        active_shields_after,
        hp_before,
        max_hp,
        lethal: damage_taken_to_hp >= hp_before,
    }
}

// ─── Shields persist across hits, HP does not ───────────────────────────────

#[test]
fn partial_shield_drain_carries_to_the_next_hit() {
    // 30k shield. hit1 deals 10k -> shield absorbs 10k, HP untouched, shield=20k.
    // hit2 deals 10k -> shield (now 20k) absorbs 10k, HP untouched, shield=10k.
    let shield = MitigationInstance {
        effect_time: 60.0,
        ..mit("s6", "synth.self_shield_30")
    };
    let hit1 = BossAbilityInstance {
        id: "h1".to_string(),
        effect_time: 65.0,
        ..boss_instance()
    };
    let hit2 = BossAbilityInstance {
        id: "h2".to_string(),
        effect_time: 70.0,
        ..boss_instance()
    };
    let out = compute_damage_timeline(
        &[hit1, hit2],
        &[BossAbilityType {
            base_damage: 10_000.0,
            ..boss_type()
        }],
        &[shield],
        &lookup,
        &roster(),
        None,
    );
    assert_eq!(
        out["h1"][6],
        Some(res(0.0, 100_000.0, 20_000.0, 100_000.0, 100_000.0))
    );
    assert_eq!(
        out["h2"][6],
        Some(res(0.0, 100_000.0, 10_000.0, 100_000.0, 100_000.0))
    );
}

#[test]
fn hp_does_not_carry_between_hits_every_hit_assumes_full_hp() {
    // No shields, two raidwide 50k hits on a non-tank: each chip independently
    // reads 50k -> 50k HP remaining. The second hit is NOT lethal (it would be
    // under HP-carry semantics).
    let hit1 = BossAbilityInstance {
        id: "h1".to_string(),
        effect_time: 60.0,
        ..boss_instance()
    };
    let hit2 = BossAbilityInstance {
        id: "h2".to_string(),
        effect_time: 70.0,
        ..boss_instance()
    };
    let out = compute_damage_timeline(
        &[hit1, hit2],
        &[BossAbilityType {
            base_damage: 50_000.0,
            ..boss_type()
        }],
        &[],
        &lookup,
        &roster(),
        None,
    );
    assert_eq!(
        out["h1"][6],
        Some(res(50_000.0, 50_000.0, 0.0, 100_000.0, 100_000.0))
    );
    assert_eq!(
        out["h2"][6],
        Some(res(50_000.0, 50_000.0, 0.0, 100_000.0, 100_000.0))
    );
}

#[test]
fn a_hit_that_fully_consumes_the_shield_removes_it_for_later_hits() {
    // 30k shield. hit1 deals 50k -> shield absorbs 30k, HP takes 20k, shield=0.
    // hit2 deals 50k -> no shield, HP takes 50k.
    let shield = MitigationInstance {
        effect_time: 60.0,
        ..mit("s6", "synth.self_shield_30")
    };
    let hit1 = BossAbilityInstance {
        id: "h1".to_string(),
        effect_time: 65.0,
        ..boss_instance()
    };
    let hit2 = BossAbilityInstance {
        id: "h2".to_string(),
        effect_time: 70.0,
        ..boss_instance()
    };
    let out = compute_damage_timeline(
        &[hit1, hit2],
        &[BossAbilityType {
            base_damage: 50_000.0,
            ..boss_type()
        }],
        &[shield],
        &lookup,
        &roster(),
        None,
    );
    assert_eq!(
        out["h1"][6],
        Some(res(20_000.0, 80_000.0, 0.0, 100_000.0, 100_000.0))
    );
    assert_eq!(
        out["h2"][6],
        Some(res(50_000.0, 50_000.0, 0.0, 100_000.0, 100_000.0))
    );
}

// ─── Max-HP buffs ───────────────────────────────────────────────────────────

/// Run one hit `h` (with `base_damage`) against `mits` and return the results.
fn one_hit(effect_time: f64, base_damage: f64, mits: &[MitigationInstance]) -> PlayerResults {
    let hit = BossAbilityInstance {
        id: "h".to_string(),
        effect_time,
        ..boss_instance()
    };
    let mut out = compute_damage_timeline(
        &[hit],
        &[BossAbilityType {
            base_damage,
            ..boss_type()
        }],
        mits,
        &lookup,
        &roster(),
        None,
    );
    out.remove("h").expect("result for h")
}

#[test]
fn baseline_lethal_hit_becomes_non_lethal_under_a_plus_20_percent_buff() {
    // Non-tank s6 takes a 100k hit. Without any buff that's exactly lethal
    // (damage_taken_to_hp >= max_hp). Under self_buff_20 (buff window 55..65)
    // the buffed cap is 120k, so 100k is no longer lethal -- and max_hp on the
    // result reflects 120k.
    let buff = MitigationInstance {
        effect_time: 55.0,
        ..mit("s6", "synth.self_buff_20")
    };
    let out = one_hit(60.0, 100_000.0, &[buff]);
    let r = out[6].expect("s6 result");
    assert_eq!(r.max_hp, 120_000.0);
    assert_eq!(r.damage_taken_to_hp, 100_000.0);
    assert_eq!(r.hp_after, 20_000.0);
    assert!(r.damage_taken_to_hp < r.max_hp);
}

#[test]
fn hit_outside_the_buff_window_uses_base_max_hp() {
    // Buff window 55..65; hit at 70 is post-expiry -> base 100k cap.
    let buff = MitigationInstance {
        effect_time: 55.0,
        ..mit("s6", "synth.self_buff_20")
    };
    let out = one_hit(70.0, 50_000.0, &[buff]);
    assert_eq!(out[6].map(|r| r.max_hp), Some(100_000.0));
}

#[test]
fn multiple_max_hp_buffs_on_the_same_recipient_stack_multiplicatively() {
    // Thrill-shape (+20%) self on s6 AND Protraction-shape (+10%) targeting s6.
    // Cap = 100k x 1.2 x 1.1 = 132k. Multiplicative, not additive (would be 130k).
    let thrill = MitigationInstance {
        effect_time: 55.0,
        ..mit("s6", "synth.self_buff_20")
    };
    let protraction = MitigationInstance {
        id: "prot".to_string(),
        target_slot_ids: strings(&["s6"]),
        effect_time: 55.0,
        ..mit("s2", "synth.tos_buff_10")
    };
    let out = one_hit(60.0, 50_000.0, &[thrill, protraction]);
    assert_eq!(out[6].map(|r| r.max_hp), Some(132_000.0));
}

#[test]
fn target_or_self_buff_only_resizes_the_picked_recipient() {
    // Protraction-shape cast by s2 targeting s6. s6's cap = 110k; s2's cap = 100k.
    let buff = MitigationInstance {
        target_slot_ids: strings(&["s6"]),
        effect_time: 55.0,
        ..mit("s2", "synth.tos_buff_10")
    };
    let out = one_hit(60.0, 50_000.0, &[buff]);
    assert_eq!(out[6].map(|r| r.max_hp), Some(110_000.0));
    assert_eq!(out[2].map(|r| r.max_hp), Some(100_000.0));
}

#[test]
fn max_hp_pct_barrier_seeded_during_a_buff_is_sized_off_the_buffed_cap() {
    // Buff at t=55 (active 55..65, +20%). Shield seeded at t=58 on s6 -- pool
    // sized off 120k cap -> 0.30 x 120k = 36k. Hit at t=60 deals 40k -> shield
    // absorbs 36k, HP takes 4k. Without the buff the shield would be 30k and
    // damage_to_hp would be 10k.
    let buff = MitigationInstance {
        id: "buff".to_string(),
        effect_time: 55.0,
        ..mit("s6", "synth.self_buff_20")
    };
    let shield = MitigationInstance {
        id: "shield".to_string(),
        effect_time: 58.0,
        ..mit("s6", "synth.self_shield_30")
    };
    let out = one_hit(60.0, 40_000.0, &[buff, shield]);
    assert_eq!(out[6].map(|r| r.damage_taken_to_hp), Some(4_000.0));
}

#[test]
fn pool_is_locked_at_seed_time_buff_falling_off_does_not_shrink_the_pool() {
    // Buff active 55..65. Shield seeded at t=58 during buff -> pool sized off
    // 120k -> 36k. Hit at t=70 is post-buff (cap reverts to 100k) but the
    // shield's 20s window still covers t=70 (shield expires t=78). The 40k
    // hit still drains the locked-at-seed 36k pool, leaving 4k to HP. If the
    // pool tracked the buff's lifetime, damage_to_hp would be 10k.
    let buff = MitigationInstance {
        id: "buff".to_string(),
        effect_time: 55.0,
        ..mit("s6", "synth.self_buff_20")
    };
    let shield = MitigationInstance {
        id: "shield".to_string(),
        effect_time: 58.0,
        ..mit("s6", "synth.self_shield_30")
    };
    let out = one_hit(70.0, 40_000.0, &[buff, shield]);
    let r = out[6].expect("s6 result");
    assert_eq!(r.max_hp, 100_000.0); // hit is outside buff window
    assert_eq!(r.damage_taken_to_hp, 4_000.0); // pool was 36k, not 30k
}

#[test]
fn pool_seeded_before_a_buff_does_not_grow_when_the_buff_comes_on() {
    // Shield seeded at t=40 (no buff active) -> pool sized off base 100k -> 30k.
    // Buff applied at t=50 (active 50..60). Hit at t=55 sees the buff (cap 120k)
    // but the pool stays 30k -> 40k hit -> 30k absorbed, 10k to HP.
    let shield = MitigationInstance {
        id: "shield".to_string(),
        effect_time: 40.0,
        ..mit("s6", "synth.self_shield_30")
    };
    let buff = MitigationInstance {
        id: "buff".to_string(),
        effect_time: 50.0,
        ..mit("s6", "synth.self_buff_20")
    };
    let out = one_hit(55.0, 40_000.0, &[shield, buff]);
    let r = out[6].expect("s6 result");
    assert_eq!(r.max_hp, 120_000.0);
    assert_eq!(r.damage_taken_to_hp, 10_000.0); // pool was 30k (pre-buff seed)
}

#[test]
fn combo_entry_great_nebula_shape_mit_and_buff_both_apply_on_the_same_hit() {
    // 40% all-mit + 20% max-HP buff on s6 (non-tank -- keeps math clean).
    // 100k hit x 0.6 (mit) = 60k post-%. No shield -> 60k to HP.
    // Buffed cap = 120k -> not lethal, hp_after = 60k.
    let combo = MitigationInstance {
        effect_time: 55.0,
        ..mit("s6", "synth.combo_mit_buff")
    };
    let out = one_hit(60.0, 100_000.0, &[combo]);
    assert_eq!(
        out[6],
        Some(res(60_000.0, 60_000.0, 0.0, 120_000.0, 120_000.0))
    );
}

// ─── non_stacking_group: cross-type non-stacking ────────────────────────────

#[test]
fn two_reprisals_from_different_jobs_overlapping_later_truncates_earlier_10_percent_total_not_19() {
    // DRK Reprisal at t=0, WAR Reprisal at t=10. At a hit during the overlap
    // window (t=12), only the later instance covers -- non-tank takes
    // 100k x 0.9 = 90k, not 100k x 0.9 x 0.9 = 81k.
    let a = MitigationInstance {
        id: "rp-drk".to_string(),
        effect_time: 0.0,
        ..mit("s0", "drk.reprisal")
    };
    let b = MitigationInstance {
        id: "rp-war".to_string(),
        effect_time: 10.0,
        ..mit("s1", "war.reprisal")
    };
    let result = compute_damage_per_player(
        &BossAbilityInstance {
            effect_time: 12.0,
            ..boss_instance()
        },
        &BossAbilityType {
            base_damage: 100_000.0,
            ..boss_type()
        },
        &[a, b],
        &lookup,
        &roster(),
    );
    // Non-tank players: 90k (single 10% Reprisal). Tanks: 72k (Reprisal x TM).
    for r in result.iter().skip(2) {
        assert_eq!(r.map(|r| r.damage_taken_to_hp), Some(90_000.0));
    }
    assert_eq!(result[0].map(|r| r.damage_taken_to_hp), Some(72_000.0));
    assert_eq!(result[1].map(|r| r.damage_taken_to_hp), Some(72_000.0));
}

#[test]
fn two_reprisals_from_different_jobs_no_overlap_each_covers_its_own_window_independently() {
    // DRK Reprisal 0-15, WAR Reprisal 20-35. A hit at t=10 is covered only by
    // DRK's; a hit at t=25 only by WAR's. Each contributes 10% on its own.
    let a = MitigationInstance {
        id: "rp-drk".to_string(),
        effect_time: 0.0,
        ..mit("s0", "drk.reprisal")
    };
    let b = MitigationInstance {
        id: "rp-war".to_string(),
        effect_time: 20.0,
        ..mit("s1", "war.reprisal")
    };
    let out = compute_damage_timeline(
        &[
            BossAbilityInstance {
                id: "h1".to_string(),
                effect_time: 10.0,
                ..boss_instance()
            },
            BossAbilityInstance {
                id: "h2".to_string(),
                effect_time: 25.0,
                ..boss_instance()
            },
        ],
        &[BossAbilityType {
            base_damage: 100_000.0,
            ..boss_type()
        }],
        &[a, b],
        &lookup,
        &roster(),
        None,
    );
    assert_eq!(out["h1"][6].map(|r| r.damage_taken_to_hp), Some(90_000.0));
    assert_eq!(out["h2"][6].map(|r| r.damage_taken_to_hp), Some(90_000.0));
}

#[test]
fn same_type_id_non_stacking_still_works_no_behavior_change_for_existing_single_job_case() {
    // Sanity: two DRK Reprisals overlapping behave the same way with or
    // without a group field -- they fold via implicit type-id group.
    let a = MitigationInstance {
        id: "rp-1".to_string(),
        effect_time: 0.0,
        ..mit("s0", "drk.reprisal")
    };
    let b = MitigationInstance {
        id: "rp-2".to_string(),
        effect_time: 10.0,
        ..mit("s0", "drk.reprisal")
    };
    let result = compute_damage_per_player(
        &BossAbilityInstance {
            effect_time: 12.0,
            ..boss_instance()
        },
        &BossAbilityType {
            base_damage: 100_000.0,
            ..boss_type()
        },
        &[a, b],
        &lookup,
        &roster(),
    );
    assert_eq!(result[6].map(|r| r.damage_taken_to_hp), Some(90_000.0));
}

#[test]
fn grouped_barriers_from_different_jobs_overlapping_later_overwrites_earliers_pool() {
    // Two party barriers sharing a non-stacking group, seeded at t=0 (20% pool)
    // and t=5 (10% pool). The later seed drops the prior pool on every
    // recipient -- at a hit during overlap, only the 10% (10k) pool absorbs.
    let a = MitigationInstance {
        id: "ba".to_string(),
        effect_time: 0.0,
        ..mit("s0", "synth.grouped_barrier_a")
    };
    let b = MitigationInstance {
        id: "bb".to_string(),
        effect_time: 5.0,
        ..mit("s0", "synth.grouped_barrier_b")
    };
    // 30k hit on non-tank s6 at t=10: 10k absorbed by remaining pool, 20k to HP.
    let result = compute_damage_per_player(
        &BossAbilityInstance {
            effect_time: 10.0,
            ..boss_instance()
        },
        &BossAbilityType {
            base_damage: 30_000.0,
            ..boss_type()
        },
        &[a, b],
        &lookup,
        &roster(),
    );
    assert_eq!(
        result[6],
        Some(res(20_000.0, 80_000.0, 0.0, 100_000.0, 100_000.0))
    );
}

#[test]
fn ungrouped_different_type_id_barriers_stack_additively_control_case() {
    // Two party barriers with no non_stacking_group between them: they live in
    // separate implicit groups (their own ids) and both pools survive on each
    // recipient. party_shield_15 (15k) + self_shield_20 stand-in via different
    // shapes: use the existing party_shield_15 (15%) alongside grouped_barrier_a
    // (20%, "synth.grouped_barrier" group) -- different ids, different groups.
    let a = MitigationInstance {
        id: "p1".to_string(),
        effect_time: 0.0,
        ..mit("s0", "synth.party_shield_15")
    };
    let b = MitigationInstance {
        id: "p2".to_string(),
        effect_time: 5.0,
        ..mit("s1", "synth.grouped_barrier_a")
    };
    // 60k hit at t=10: both pools absorb (15k + 20k = 35k); 25k to HP.
    let result = compute_damage_per_player(
        &BossAbilityInstance {
            effect_time: 10.0,
            ..boss_instance()
        },
        &BossAbilityType {
            base_damage: 60_000.0,
            ..boss_type()
        },
        &[a, b],
        &lookup,
        &roster(),
    );
    assert_eq!(result[6].map(|r| r.damage_taken_to_hp), Some(25_000.0));
}

// ─── Conflict / lethality edge cases ────────────

#[test]
fn s9_1_baseline_hit_at_t_0_with_no_mits_computes_per_player_damage_normally() {
    // Tank Mastery still applies -- tanks take 80k, non-tanks 100k. Coverage
    // logic uses `hit.effect_time < mit.effect_time` so t=0 is a valid boundary.
    let result = compute_damage_per_player(
        &BossAbilityInstance {
            effect_time: 0.0,
            ..boss_instance()
        },
        &boss_type(),
        &[],
        &lookup,
        &roster(),
    );
    let mut expected = vec![Some(80_000.0), Some(80_000.0)];
    expected.extend(vec![Some(100_000.0); 6]);
    assert_eq!(dmg(&result), expected);
}

#[test]
fn s9_1_mit_at_t_0_covers_a_hit_at_t_0_inclusive_lower_boundary() {
    // Rampart on s0 at t=0; raidwide hit at t=0. Coverage temporal check is
    // hit.effect_time >= mit.effect_time, so the boundary is inclusive.
    // s0 (tank): 100k x 0.8 (Rampart) x 0.8 (TM) = 64k.
    let m = MitigationInstance {
        effect_time: 0.0,
        ..mit("s0", "drk.rampart")
    };
    let result = compute_damage_per_player(
        &BossAbilityInstance {
            effect_time: 0.0,
            ..boss_instance()
        },
        &boss_type(),
        &[m],
        &lookup,
        &roster(),
    );
    assert_eq!(result[0].map(|r| r.damage_taken_to_hp), Some(64_000.0));
}

#[test]
fn s9_1_barrier_seeded_at_t_0_absorbs_a_hit_at_t_0_seed_before_hit_tie_break() {
    // Engine's seed-then-hit ordering for ties at the same t: barrier seeds
    // apply before the hit at the same effect_time, so a 30k self-shield on s6
    // at t=0 absorbs a 30k hit at t=0 in full.
    let shield = MitigationInstance {
        effect_time: 0.0,
        ..mit("s6", "synth.self_shield_30")
    };
    let hit = BossAbilityInstance {
        id: "h0".to_string(),
        effect_time: 0.0,
        ..boss_instance()
    };
    let out = compute_damage_timeline(
        &[hit],
        &[BossAbilityType {
            base_damage: 30_000.0,
            ..boss_type()
        }],
        &[shield],
        &lookup,
        &roster(),
        None,
    );
    assert_eq!(
        out["h0"][6],
        Some(res(0.0, 100_000.0, 0.0, 100_000.0, 100_000.0))
    );
}

#[test]
fn s9_2_damage_engine_returns_none_for_every_player_when_target_list_is_empty() {
    // Per CONTEXT.md: stack with 0 picked targets is the same `unset_target`
    // shape as targeted with no pick. hit_lands_on returns false for every
    // player -> no result. Divisor-by-zero is guarded in the engine (the loop
    // skips when target_slot_ids is empty).
    let result = compute_damage_per_player(
        &BossAbilityInstance {
            target_slot_ids: vec![],
            ..boss_instance()
        },
        &BossAbilityType {
            target_pattern: TargetPattern::Stack,
            base_damage: 200_000.0,
            ..boss_type()
        },
        &[],
        &lookup,
        &roster(),
    );
    for r in result.iter() {
        assert!(r.is_none());
    }
}

#[test]
fn s9_4_does_not_apply_tank_mastery_to_an_unset_job_slot_even_on_a_raidwide_hit() {
    // Roster with s0 set to "unset" -- derive_role returns "unset" (not "tank"),
    // so the 0.8 multiplier is skipped. The slot takes full 100k of a raidwide.
    let unset_roster = with_slot_job(&roster(), 0, JobOrUnset::Unset);
    let result =
        compute_damage_per_player(&boss_instance(), &boss_type(), &[], &lookup, &unset_roster);
    assert_eq!(result[0].map(|r| r.damage_taken_to_hp), Some(100_000.0)); // unset -> no TM
    assert_eq!(result[1].map(|r| r.damage_taken_to_hp), Some(80_000.0)); // WAR -> TM
}

#[test]
fn s9_5_dispel_only_consume_leaves_coats_absorbed_at_unset_and_cd_reduction_does_not_fire() {
    // Coat at t=50 on s6. Grassa at t=55 consumes it (dispels the pool). No
    // boss hit drains the pool. Coat's absorbed_at must stay None, and
    // effective_cooldown_seconds(Coat) must return the base 120s -- the -60s
    // self-absorb refund only fires when a hit drained the pool, not when a
    // cross-type consumer dispelled it.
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
        &[coat.clone(), grassa.clone()],
        &lookup,
        &roster(),
        Some(&mut states),
    );
    assert_eq!(states.get("coat").and_then(|s| s.absorbed_at), None);
    assert_eq!(states.get("grassa").and_then(|s| s.absorbed_at), None);
    let coat_type = &TYPES.tempera_coat;
    assert_eq!(
        effective_cooldown_seconds(&coat, coat_type, &[coat.clone(), grassa], &lookup, &states),
        120.0
    );
}

#[test]
fn s9_6_two_raidwide_hits_at_the_same_t_compute_independently_against_full_hp() {
    // Per CONTEXT.md "Mixed-distribution casts (e.g. a raidwide AoE *plus* a
    // tankbuster from the same boss action) are modeled as two instances at
    // the same effect_time". Per-hit HP isolation: each hit reads against full
    // max HP. No shields here; each non-tank takes 50k and reads 50k hp_after
    // independently -- neither chip carries HP state from the other.
    let hit1 = BossAbilityInstance {
        id: "h1".to_string(),
        effect_time: 60.0,
        ..boss_instance()
    };
    let hit2 = BossAbilityInstance {
        id: "h2".to_string(),
        effect_time: 60.0,
        ..boss_instance()
    };
    let out = compute_damage_timeline(
        &[hit1, hit2],
        &[BossAbilityType {
            base_damage: 50_000.0,
            ..boss_type()
        }],
        &[],
        &lookup,
        &roster(),
        None,
    );
    assert_eq!(out["h1"][6].map(|r| r.damage_taken_to_hp), Some(50_000.0));
    assert_eq!(out["h1"][6].map(|r| r.hp_after), Some(50_000.0));
    assert_eq!(out["h2"][6].map(|r| r.damage_taken_to_hp), Some(50_000.0));
    assert_eq!(out["h2"][6].map(|r| r.hp_after), Some(50_000.0));
}

#[test]
fn s9_6_barrier_state_carries_between_same_t_hits_in_input_order() {
    // 30k self-shield on s6 (non-tank). Two 20k hits at t=60. The engine sorts
    // by effect_time and preserves input order on ties -- hit1 drains 20k from
    // the 30k pool first; hit2 sees the 10k remainder.
    let shield = MitigationInstance {
        effect_time: 50.0,
        ..mit("s6", "synth.self_shield_30")
    };
    let hit1 = BossAbilityInstance {
        id: "h1".to_string(),
        effect_time: 60.0,
        ..boss_instance()
    };
    let hit2 = BossAbilityInstance {
        id: "h2".to_string(),
        effect_time: 60.0,
        ..boss_instance()
    };
    let out = compute_damage_timeline(
        &[hit1, hit2],
        &[BossAbilityType {
            base_damage: 20_000.0,
            ..boss_type()
        }],
        &[shield],
        &lookup,
        &roster(),
        None,
    );
    assert_eq!(
        out["h1"][6],
        Some(res(0.0, 100_000.0, 10_000.0, 100_000.0, 100_000.0))
    );
    assert_eq!(
        // 20k incoming, 10k remaining shield absorbs, 10k to HP
        out["h2"][6],
        Some(res(10_000.0, 90_000.0, 0.0, 100_000.0, 100_000.0))
    );
}

#[test]
fn s9_6_raidwide_plus_tankbuster_at_the_same_t_tank_result_merges_both_reductions_correctly() {
    // Mixed-distribution cast: raidwide AoE (100k) plus a tankbuster (200k)
    // both at t=60 targeting s0. s0 (DRK tank) is hit by both; non-tanks see
    // only the raidwide. Tank Mastery applies once per hit (each hit reads
    // post-mit-then-TM). Per-hit HP isolation: each chip reads against full
    // max HP, the second hit doesn't see HP lost by the first.
    let raidwide = BossAbilityInstance {
        id: "rw".to_string(),
        effect_time: 60.0,
        ..boss_instance()
    };
    let tankbuster = BossAbilityInstance {
        id: "tb".to_string(),
        type_id: "boss.tankbuster".to_string(),
        effect_time: 60.0,
        target_slot_ids: strings(&["s0"]),
        ..boss_instance()
    };
    let rw_type = BossAbilityType {
        id: "boss.replication-i".to_string(),
        base_damage: 100_000.0,
        ..boss_type()
    };
    let tb_type = BossAbilityType {
        id: "boss.tankbuster".to_string(),
        base_damage: 200_000.0,
        target_pattern: TargetPattern::Targeted,
        ..boss_type()
    };
    let out = compute_damage_timeline(
        &[raidwide, tankbuster],
        &[rw_type, tb_type],
        &[],
        &lookup,
        &roster(),
        None,
    );
    // s0 raidwide: 100k x 0.8 (TM) = 80k. Tankbuster: 200k x 0.8 (TM) = 160k.
    assert_eq!(out["rw"][0].map(|r| r.damage_taken_to_hp), Some(80_000.0));
    assert_eq!(out["tb"][0].map(|r| r.damage_taken_to_hp), Some(160_000.0));
    // s6 (non-tank) only sees the raidwide.
    assert_eq!(out["rw"][6].map(|r| r.damage_taken_to_hp), Some(100_000.0));
    assert!(out["tb"][6].is_none());
}

// ─── aggregate_damage_by_time ───────────────────────────────────────────────

#[test]
fn sums_two_raidwides_at_the_same_t_into_one_combined_chip_per_player() {
    // Two raidwides at t=60: 30k + 90k. Non-tanks should report 120k summed,
    // hp_after = 100k - 120k clamped at 0, lethal vs 100k max HP.
    let a = BossAbilityInstance {
        id: "h1".to_string(),
        type_id: "boss.a".to_string(),
        effect_time: 60.0,
        ..boss_instance()
    };
    let b = BossAbilityInstance {
        id: "h2".to_string(),
        type_id: "boss.b".to_string(),
        effect_time: 60.0,
        ..boss_instance()
    };
    let a_type = BossAbilityType {
        id: "boss.a".to_string(),
        base_damage: 30_000.0,
        ..boss_type()
    };
    let b_type = BossAbilityType {
        id: "boss.b".to_string(),
        base_damage: 90_000.0,
        ..boss_type()
    };
    let hits = [a, b];
    let per_hit = compute_damage_timeline(&hits, &[a_type, b_type], &[], &lookup, &roster(), None);
    let by_time = aggregate_damage_by_time(&hits, &per_hit, &roster());
    assert_eq!(by_time.len(), 1);
    let s6 = by_time.get(60.0).and_then(|r| r[6]);
    assert_eq!(s6, Some(res(120_000.0, 0.0, 0.0, 100_000.0, 100_000.0)));
    // Tank: each hit takes x0.8 (Tank Mastery), so 24k + 72k = 96k; not lethal.
    let s0 = by_time.get(60.0).and_then(|r| r[0]);
    assert_eq!(s0.map(|r| r.damage_taken_to_hp), Some(96_000.0));
    assert_eq!(s0.map(|r| r.hp_after), Some(4_000.0));
}

#[test]
fn merges_raidwide_plus_targeted_at_the_same_t_only_the_picked_slot_sums_both() {
    // 50k raidwide hits everyone; 30k targeted hits s3 (WHM) only. Per CONTEXT
    // example: WHM takes 80k, other non-tanks take 50k, non-targeted tanks x0.8.
    let rw = BossAbilityInstance {
        id: "rw".to_string(),
        type_id: "boss.rw".to_string(),
        effect_time: 30.0,
        ..boss_instance()
    };
    let tb = BossAbilityInstance {
        id: "tb".to_string(),
        type_id: "boss.tgt".to_string(),
        effect_time: 30.0,
        target_slot_ids: strings(&["s3"]),
        ..boss_instance()
    };
    let rw_type = BossAbilityType {
        id: "boss.rw".to_string(),
        base_damage: 50_000.0,
        ..boss_type()
    };
    let tb_type = BossAbilityType {
        id: "boss.tgt".to_string(),
        base_damage: 30_000.0,
        target_pattern: TargetPattern::Targeted,
        ..boss_type()
    };
    let hits = [rw, tb];
    let per_hit =
        compute_damage_timeline(&hits, &[rw_type, tb_type], &[], &lookup, &roster(), None);
    let by_time = aggregate_damage_by_time(&hits, &per_hit, &roster());
    let row = by_time.get(30.0).expect("row at t=30");
    assert_eq!(row[3].map(|r| r.damage_taken_to_hp), Some(80_000.0)); // WHM: 50k + 30k
    assert_eq!(row[6].map(|r| r.damage_taken_to_hp), Some(50_000.0)); // BLM: just the raidwide
    assert_eq!(row[0].map(|r| r.damage_taken_to_hp), Some(40_000.0)); // DRK tank: 50k x 0.8
}

#[test]
fn single_hit_passes_through_unchanged_no_regression() {
    let h = BossAbilityInstance {
        id: "h1".to_string(),
        effect_time: 60.0,
        ..boss_instance()
    };
    let hits = [h];
    let per_hit = compute_damage_timeline(&hits, &[boss_type()], &[], &lookup, &roster(), None);
    let by_time = aggregate_damage_by_time(&hits, &per_hit, &roster());
    assert_eq!(by_time.get(60.0).and_then(|r| r[6]), per_hit["h1"][6]);
}

#[test]
fn carries_the_post_all_hits_shield_state_from_the_last_hit_at_this_time() {
    // 30k self-shield on s6. Two 20k hits at t=60 in input order.
    // hit1 drains 20k from the 30k pool -> leaves 10k; hit2 drains the remaining
    // 10k -> 0 and bleeds 10k to HP. Aggregated chip: 0 + 10k = 10k to HP,
    // shields_after = 0 (final state, not hit1's 10k mid-state).
    let shield = MitigationInstance {
        effect_time: 50.0,
        ..mit("s6", "synth.self_shield_30")
    };
    let h1 = BossAbilityInstance {
        id: "h1".to_string(),
        effect_time: 60.0,
        ..boss_instance()
    };
    let h2 = BossAbilityInstance {
        id: "h2".to_string(),
        effect_time: 60.0,
        ..boss_instance()
    };
    let hits = [h1, h2];
    let per_hit = compute_damage_timeline(
        &hits,
        &[BossAbilityType {
            base_damage: 20_000.0,
            ..boss_type()
        }],
        &[shield],
        &lookup,
        &roster(),
        None,
    );
    let by_time = aggregate_damage_by_time(&hits, &per_hit, &roster());
    assert_eq!(
        by_time.get(60.0).and_then(|r| r[6]),
        Some(res(10_000.0, 90_000.0, 0.0, 100_000.0, 100_000.0))
    );
}

// ─── Carried HP (the Full heal flag) ────────────────────────────────────────
// A chip whose slot is in an instance's no_full_heal_slot_ids enters at the
// previous chip's exit HP (Carried HP) instead of the cap; Lethal becomes
// damage >= entering HP.

/// Build buckets for a set of raidwide hits (one boss type per id, given
/// base_damage) plus optional mits, then return the per-time aggregation.
fn aggregate_raidwides(
    hits: &[BossAbilityInstance],
    damage_by_id: &[(&str, f64)],
    mits: &[MitigationInstance],
) -> crate::domain::damage::DamageByTime {
    let types: Vec<BossAbilityType> = damage_by_id
        .iter()
        .map(|(id, dmg)| BossAbilityType {
            id: id.to_string(),
            base_damage: *dmg,
            ..boss_type()
        })
        .collect();
    let per_hit = compute_damage_timeline(hits, &types, mits, &lookup, &roster(), None);
    aggregate_damage_by_time(hits, &per_hit, &roster())
}

/// s6 (BLM, non-tank) so Tank Mastery doesn't muddy the carry numbers.
const S6: &str = "s6";

/// Assert `hp_before` and `hp_after` on the s6 chip at `t`.
fn assert_s6_hp(
    by_time: &crate::domain::damage::DamageByTime,
    t: f64,
    hp_before: f64,
    hp_after: f64,
) {
    let r = by_time
        .get(t)
        .and_then(|row| row[6])
        .unwrap_or_else(|| panic!("no s6 chip at t={t}"));
    assert_eq!(r.hp_before, hp_before);
    assert_eq!(r.hp_after, hp_after);
}

#[test]
fn carries_hp_forward_into_a_no_full_heal_chip_and_makes_it_lethal_ac2() {
    let a = BossAbilityInstance {
        id: "a".to_string(),
        type_id: "t.a".to_string(),
        effect_time: 10.0,
        ..boss_instance()
    };
    let b = BossAbilityInstance {
        id: "b".to_string(),
        type_id: "t.b".to_string(),
        effect_time: 20.0,
        no_full_heal_slot_ids: strings(&[S6]),
        ..boss_instance()
    };
    let by_time = aggregate_raidwides(&[a, b], &[("t.a", 50_000.0), ("t.b", 50_000.0)], &[]);

    let at10 = by_time.get(10.0).and_then(|r| r[6]).expect("chip at 10");
    assert_eq!(at10.damage_taken_to_hp, 50_000.0);
    assert_eq!(at10.hp_before, 100_000.0);
    assert_eq!(at10.hp_after, 50_000.0);
    // A is judged from full -- not lethal.
    assert!(at10.damage_taken_to_hp < at10.hp_before);

    let at20 = by_time.get(20.0).and_then(|r| r[6]).expect("chip at 20");
    // Enters at carried 50k, eats 50k -> dead. Lethal contextually.
    assert_eq!(at20.damage_taken_to_hp, 50_000.0);
    assert_eq!(at20.hp_before, 50_000.0);
    assert_eq!(at20.hp_after, 0.0);
    assert!(at20.damage_taken_to_hp >= at20.hp_before);
}

#[test]
fn contains_the_cascade_a_full_heal_chip_after_a_lethal_one_resets_to_cap_ac3() {
    let a = BossAbilityInstance {
        id: "a".to_string(),
        type_id: "t.a".to_string(),
        effect_time: 10.0,
        ..boss_instance()
    };
    let b = BossAbilityInstance {
        id: "b".to_string(),
        type_id: "t.b".to_string(),
        effect_time: 20.0,
        no_full_heal_slot_ids: strings(&[S6]),
        ..boss_instance()
    };
    let c = BossAbilityInstance {
        id: "c".to_string(),
        type_id: "t.c".to_string(),
        effect_time: 30.0,
        ..boss_instance()
    }; // Full heal
    let by_time = aggregate_raidwides(
        &[a, b, c],
        &[("t.a", 50_000.0), ("t.b", 50_000.0), ("t.c", 50_000.0)],
        &[],
    );

    assert_s6_hp(&by_time, 20.0, 50_000.0, 0.0);
    // C is a Full heal chip -- enters at cap regardless of B killing the player.
    assert_s6_hp(&by_time, 30.0, 100_000.0, 50_000.0);
    let at30 = by_time.get(30.0).and_then(|r| r[6]).expect("chip at 30");
    assert!(at30.damage_taken_to_hp < at30.hp_before);
}

#[test]
fn first_chip_is_inert_a_flag_on_the_earliest_chip_enters_at_cap_ac4() {
    let a = BossAbilityInstance {
        id: "a".to_string(),
        type_id: "t.a".to_string(),
        effect_time: 10.0,
        no_full_heal_slot_ids: strings(&[S6]), // marked, but no predecessor
        ..boss_instance()
    };
    let b = BossAbilityInstance {
        id: "b".to_string(),
        type_id: "t.b".to_string(),
        effect_time: 20.0,
        ..boss_instance()
    };
    let by_time = aggregate_raidwides(&[a, b], &[("t.a", 50_000.0), ("t.b", 50_000.0)], &[]);
    // First chip: still enters at the cap.
    assert_s6_hp(&by_time, 10.0, 100_000.0, 50_000.0);
}

#[test]
fn an_untargeted_hit_between_two_raidwides_doesnt_break_a_non_tanks_carry_ac5() {
    let rw1 = BossAbilityInstance {
        id: "rw1".to_string(),
        type_id: "t.rw1".to_string(),
        effect_time: 10.0,
        ..boss_instance()
    };
    // Tankbuster at t=15 hits only s0 -- never touches s6's chain.
    let tb = BossAbilityInstance {
        id: "tb".to_string(),
        type_id: "t.tb".to_string(),
        effect_time: 15.0,
        target_slot_ids: strings(&["s0"]),
        ..boss_instance()
    };
    let rw2 = BossAbilityInstance {
        id: "rw2".to_string(),
        type_id: "t.rw2".to_string(),
        effect_time: 20.0,
        no_full_heal_slot_ids: strings(&[S6]),
        ..boss_instance()
    };
    let types = [
        BossAbilityType {
            id: "t.rw1".to_string(),
            base_damage: 50_000.0,
            ..boss_type()
        },
        BossAbilityType {
            id: "t.tb".to_string(),
            base_damage: 90_000.0,
            target_pattern: TargetPattern::Targeted,
            ..boss_type()
        },
        BossAbilityType {
            id: "t.rw2".to_string(),
            base_damage: 50_000.0,
            ..boss_type()
        },
    ];
    let hits = [rw1, tb, rw2];
    let per_hit = compute_damage_timeline(&hits, &types, &[], &lookup, &roster(), None);
    let by_time = aggregate_damage_by_time(&hits, &per_hit, &roster());

    // s6 has no chip at t=15 (untargeted), and its carry spans rw1 -> rw2.
    assert!(by_time.get(15.0).expect("row at t=15")[6].is_none());
    assert_s6_hp(&by_time, 20.0, 50_000.0, 0.0);
}

#[test]
fn clamps_carried_hp_down_when_a_max_hp_buff_falls_off_ac6() {
    // +10% max HP on s6 active [5,15]. A 0-damage chip at t=10 (cap 110k) exits
    // at 110k; B at t=20 (buff gone, cap 100k) carries -> clamps to 100k.
    let buff = MitigationInstance {
        effect_time: 5.0,
        target_slot_ids: strings(&[S6]),
        ..mit("s2", "synth.tos_buff_10")
    };
    let a = BossAbilityInstance {
        id: "a".to_string(),
        type_id: "t.a".to_string(),
        effect_time: 10.0,
        ..boss_instance()
    };
    let b = BossAbilityInstance {
        id: "b".to_string(),
        type_id: "t.b".to_string(),
        effect_time: 20.0,
        no_full_heal_slot_ids: strings(&[S6]),
        ..boss_instance()
    };
    let types = [
        BossAbilityType {
            id: "t.a".to_string(),
            base_damage: 0.0,
            ..boss_type()
        },
        BossAbilityType {
            id: "t.b".to_string(),
            base_damage: 50_000.0,
            ..boss_type()
        },
    ];
    let hits = [a, b];
    let per_hit = compute_damage_timeline(&hits, &types, &[buff], &lookup, &roster(), None);
    let by_time = aggregate_damage_by_time(&hits, &per_hit, &roster());

    assert_s6_hp(&by_time, 10.0, 110_000.0, 110_000.0);
    // Carry of 110k is clamped to the now-100k cap, not free HP above it.
    assert_s6_hp(&by_time, 20.0, 100_000.0, 50_000.0);
}

#[test]
fn or_merges_the_flag_across_simultaneous_hits_damage_sums_reset_once_ac7() {
    let a = BossAbilityInstance {
        id: "a".to_string(),
        type_id: "t.a".to_string(),
        effect_time: 10.0,
        ..boss_instance()
    };
    // Two hits at t=20; only h2 flags s6. Merged bucket carries for s6.
    let h1 = BossAbilityInstance {
        id: "h1".to_string(),
        type_id: "t.h1".to_string(),
        effect_time: 20.0,
        ..boss_instance()
    };
    let h2 = BossAbilityInstance {
        id: "h2".to_string(),
        type_id: "t.h2".to_string(),
        effect_time: 20.0,
        no_full_heal_slot_ids: strings(&[S6]),
        ..boss_instance()
    };
    let by_time = aggregate_raidwides(
        &[a, h1, h2],
        &[("t.a", 50_000.0), ("t.h1", 30_000.0), ("t.h2", 20_000.0)],
        &[],
    );

    let at20 = by_time.get(20.0).and_then(|r| r[6]).expect("chip at 20");
    // Carries from 50k, sums 30k+20k=50k -> 0, single reset at the bucket.
    assert_eq!(at20.damage_taken_to_hp, 50_000.0);
    assert_eq!(at20.hp_before, 50_000.0);
    assert_eq!(at20.hp_after, 0.0);
}

#[test]
fn contextual_lethal_a_from_full_survivable_hit_kills_on_a_carried_chip_ac8() {
    let a = BossAbilityInstance {
        id: "a".to_string(),
        type_id: "t.a".to_string(),
        effect_time: 10.0,
        ..boss_instance()
    };
    let b = BossAbilityInstance {
        id: "b".to_string(),
        type_id: "t.b".to_string(),
        effect_time: 20.0,
        no_full_heal_slot_ids: strings(&[S6]),
        ..boss_instance()
    };
    let by_time = aggregate_raidwides(&[a, b], &[("t.a", 70_000.0), ("t.b", 40_000.0)], &[]);

    let at20 = by_time.get(20.0).and_then(|r| r[6]).expect("chip at 20");
    // 40k < 100k max -- survivable from full -- but >= the carried 30k -> lethal.
    assert_eq!(at20.max_hp, 100_000.0);
    assert!(at20.damage_taken_to_hp < at20.max_hp);
    assert!(at20.damage_taken_to_hp >= at20.hp_before);
    assert_eq!(at20.hp_before, 30_000.0);
}

#[test]
fn default_no_flags_is_byte_identical_to_full_heal_isolation_ac1() {
    let a = BossAbilityInstance {
        id: "a".to_string(),
        type_id: "t.a".to_string(),
        effect_time: 10.0,
        ..boss_instance()
    };
    let b = BossAbilityInstance {
        id: "b".to_string(),
        type_id: "t.b".to_string(),
        effect_time: 20.0,
        ..boss_instance()
    };
    let by_time = aggregate_raidwides(&[a, b], &[("t.a", 50_000.0), ("t.b", 50_000.0)], &[]);
    // Every chip enters at the cap; exit = cap - damage.
    assert_s6_hp(&by_time, 10.0, 100_000.0, 50_000.0);
    assert_s6_hp(&by_time, 20.0, 100_000.0, 50_000.0);
}
