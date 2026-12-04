//! Per-player damage math.
//!
//! Two layers:
//!   1. Per-hit % mitigation. Mits stack multiplicatively. Tanks also take a
//!      flat 20% all-source reduction (Tank Mastery) at this step.
//!   2. Time-ordered, stateful barrier (shield) pool. Each `MitigationInstance`
//!      whose type carries a `barrier` seeds a per-recipient pool at its
//!      effect_time, sized from the recipient's max HP. Pools stack additively;
//!      post-% damage drains pools in soonest-to-expire-first order (tiebroken
//!      oldest-applied-first) before hitting HP.
//!
//! Per-hit HP isolation: every hit is computed against the player's full max HP
//! (no carry-over between hits). Shields ARE stateful -- a partially-drained
//! shield from an earlier hit is what a later hit sees. A shield is removed only
//! when fully consumed by a hit, or when its duration expires.
//!
//! Roster max HP is sourced from `slot.hp`, falling back to `PLAYER_MAX_HP`. Mits carrying
//! `max_hp_buff_pct` scale the effective cap during their active window; stacking
//! is multiplicative. A `max_hp_pct` barrier seeded during a buff window is sized
//! off the buffed cap and stays at that size after the buff falls off (pool
//! locked at seed-time).

use std::cmp::Ordering;
use std::collections::HashMap;

use super::coverage::{hit_lands_on, mit_covers, resolve_hit};
use super::mit_windows::precompute_mit_windows;
use super::types::{
    derive_role, instance_active_duration_seconds, js_round, mit_percent_for, non_stacking_group,
    recipient_includes, resolve_boss_ability, BossAbilityInstance, BossAbilityType, MitAffects,
    MitigationInstance, MitigationType, Role, Roster, TargetPattern,
};

/// Injected mit-library lookup (the domain never imports the library itself).
/// Pass e.g. `&|id| get_mit_by_id(id)`.
pub type MitTypeLookup<'a> = &'a dyn Fn(&str) -> Option<&'a MitigationType>;

/// Fallback per-player max HP when a slot has no `hp` set.
pub const PLAYER_MAX_HP: f64 = 100_000.0;

/// Tank Mastery: tanks take 80% of post-% damage. Applied at the % mit step,
/// multiplicative with mit_per_type. Not a barrier -- sits on top of every hit a
/// tank takes.
const TANK_MASTERY_MULTIPLIER: f64 = 0.8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PerPlayerHitResult {
    /// Damage that landed on HP this hit (after % mits and barriers).
    pub damage_taken_to_hp: f64,
    /// The player's current HP immediately after this hit. Per-instance walk:
    /// `max_hp - damage`. After the Carried HP fold in
    /// [`aggregate_damage_by_time`]: the carried exit HP (enter - damage), which
    /// only differs from the walk value on chips the user marked no-Full-heal.
    pub hp_after: f64,
    /// The HP the player holds *entering* this chip. Per-instance walk = the
    /// effective cap (full heal). After the fold: the Carried HP for a marked
    /// chip, else the cap. Drives the contextual Lethal test
    /// (damage >= hp_before).
    pub hp_before: f64,
    /// Total barrier HP remaining across all of this player's active pools
    /// immediately after this hit.
    pub active_shields_after: f64,
    /// The recipient's effective max HP at this hit's effect_time -- base
    /// `slot.hp` (or `PLAYER_MAX_HP`) scaled by any active `max_hp_buff_pct` mits
    /// (multiplicative stacking). Drives the lethality threshold and the chip HP
    /// fill on the UI side; readers must NOT recompute their own cap.
    pub max_hp: f64,
}

/// Per-roster-slot results of one hit (index = slot index in the roster).
/// `None` means "this player wasn't targeted by this hit."
pub type PlayerResults = [Option<PerPlayerHitResult>; 8];

/// Per-mit-instance state produced by the damage walk. Optional out-parameter on
/// [`compute_damage_timeline`] -- callers that want CD-reduce-on-absorb display
/// or absorbed-state-aware conflict detection populate the map; callers that
/// just need per-hit damage can ignore it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MitInstanceState {
    /// Time (boss-hit effect_time) at which this mit's barrier pool was fully
    /// drained by a hit. Only set if drained by a hit during the active window --
    /// pools dropped by cross-type consume (e.g. Grassa dispelling Coat) or by
    /// duration expiry do NOT set this.
    pub absorbed_at: Option<f64>,
    /// For consumer mits with a `consumes` field: the source_instance_id of the
    /// consumed pool that this mit dispelled. `None` if no live consumed pool was
    /// found at fire time. Used to tie a Grassa back to the Coat instance it came
    /// from for mirrored cooldown rendering.
    pub consumed_from_instance_id: Option<String>,
    /// Cast-time snapshot result for entries whose type carries a
    /// `conditional_bonus`. `Some(true)` => the gate was satisfied at this
    /// instance's effect_time (never set to `Some(false)`). Drives the bar's
    /// static-marker render; the damage chip already reflects the actual reduction
    /// applied.
    pub conditional_bonus_applied: Option<bool>,
    /// Earliest moment a `consumes_many` consumer ended this instance's
    /// contribution on its caster slot. Set only when truncated; `None` => the
    /// instance runs its natural duration. Drives bar-render clipping of the
    /// active band (active runs [effect_time, dispelled_at); cooldown backfills
    /// from there to the natural CD end). Damage math uses the same value via the
    /// engine's precomputed dispel map.
    pub dispelled_at: Option<f64>,
    /// `Some(true)` for a `consumes_many` consumer whose cast actually dispelled
    /// at least one listed type on the caster slot. Drives the "+" bonus glyph on
    /// the consumer's bar; the damage chip already reflects the bigger barrier.
    pub dispel_bonus_applied: Option<bool>,
}

/// In-flight barrier pool tracked while walking hits chronologically.
struct BarrierPool {
    /// Unique per (mit instance, recipient slot) -- multi-charge casts of the same
    /// ability produce separate instances and therefore separate pools, except
    /// when overwriting: the (group, recipient) pair has at most one pool at any
    /// time, where `group` is the type's `non_stacking_group`, or its id when unset (per FFXIV
    /// ability semantics -- re-applying the same buff refreshes it, not
    /// double-stacks; and across-job equivalents share the same slot).
    source_instance_id: String,
    type_id: String,
    group: String,
    /// mit.effect_time
    applied_at: f64,
    /// applied_at + duration
    expires_at: f64,
    hp_remaining: f64,
}

fn cmp_f64(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

/// Returns an 8-length array of per-player results. `None` continues to mean
/// "this player wasn't targeted by this hit." Players who were targeted get a
/// [`PerPlayerHitResult`]; fully-mitigated hits show `damage_taken_to_hp: 0` and
/// `hp_after` unchanged.
pub fn compute_damage_per_player(
    hit: &BossAbilityInstance,
    hit_type: &BossAbilityType,
    all_mits: &[MitigationInstance],
    lookup_mit_type: MitTypeLookup<'_>,
    roster: &Roster,
) -> PlayerResults {
    // Single-hit entry point preserved for callers that don't yet drive the
    // time-ordered walk themselves. Builds a one-hit timeline and pulls the
    // result for this hit out of the per-instance map.
    let mut map = compute_damage_timeline(
        std::slice::from_ref(hit),
        std::slice::from_ref(hit_type),
        all_mits,
        lookup_mit_type,
        roster,
        None,
    );
    map.remove(&hit.id).unwrap_or([None; 8])
}

/// Effective max HP at a given time for a given slot. Scales the base cap by
/// every max-HP buff mit whose window covers `t` and whose recipient resolution
/// includes the slot. Stacking is multiplicative. Window is
/// `[effect_time, effect_time + duration_seconds]` inclusive on both ends --
/// matches the seed-at-t-applies-before-hit-at-t convention used for shields. A
/// `consumes_many` dispel ends the buff's contribution to its caster slot at the
/// dispel time (half-open: still active *at* the dispel time, gone strictly
/// after).
struct MaxHpCalc<'r> {
    base_max_hp: Vec<f64>,
    roster: &'r Roster,
    /// The mits carrying `max_hp_buff_pct` (instance, type, buff %), in `all_mits`
    /// order: the only ones the cap scan ever needs.
    buffs: Vec<(&'r MitigationInstance, &'r MitigationType, f64)>,
    dispelled_ends: &'r HashMap<String, f64>,
}

impl MaxHpCalc<'_> {
    fn at(&self, slot_idx: usize, t: f64) -> f64 {
        let base = self
            .base_max_hp
            .get(slot_idx)
            .copied()
            .unwrap_or(PLAYER_MAX_HP);
        let Some(player) = self.roster.get(slot_idx) else {
            return base;
        };
        let mut mult = 1.0;
        for &(m, mt, buff) in &self.buffs {
            if t < m.effect_time {
                continue;
            }
            if t > m.effect_time + instance_active_duration_seconds(mt, Some(m)) {
                continue;
            }
            if !recipient_includes(mt.affects, m, &player.id) {
                continue;
            }
            if let Some(&dispel_end) = self.dispelled_ends.get(&m.id) {
                if m.player_slot_id == player.id && t >= dispel_end {
                    continue;
                }
            }
            mult *= 1.0 + buff / 100.0;
        }
        // HP is conceptually integer; round to avoid float drift like
        // 100_000 * 1.1 = 110000.00000000001 leaking into UI strings and tests.
        js_round(base * mult)
    }
}

/// Per-instance hit-window data resolved once per damage walk.
struct MitWindow {
    /// The truncated window end (exclusive) per roster slot; `None` = natural window.
    trunc: [Option<f64>; 8],
    /// Latest second any slot can still be covered (inclusive upper bound).
    window_end: f64,
}

/// Barrier-seeding event; each fires at a mit's effect_time.
struct BarrierEvent<'a> {
    /// mit.effect_time
    at: f64,
    mit: &'a MitigationInstance,
    ty: &'a MitigationType,
}

fn ensure_state<'s>(
    states: &'s mut HashMap<String, MitInstanceState>,
    id: &str,
) -> &'s mut MitInstanceState {
    states.entry(id.to_string()).or_default()
}

#[allow(clippy::too_many_arguments)] // the walk's state is passed as separate arguments
fn apply_seeds(
    upto_t: f64,
    seed_idx: &mut usize,
    sorted_seeds: &[BarrierEvent<'_>],
    roster: &Roster,
    pools: &mut [Vec<BarrierPool>],
    max_hp: &MaxHpCalc<'_>,
    states: &mut HashMap<String, MitInstanceState>,
    consumer_dispel_counts: &HashMap<String, usize>,
) {
    while let Some(seed) = sorted_seeds.get(*seed_idx) {
        if seed.at > upto_t {
            break;
        }
        seed_barrier(
            seed.mit,
            seed.ty,
            roster,
            pools,
            max_hp,
            states,
            consumer_dispel_counts
                .get(&seed.mit.id)
                .copied()
                .unwrap_or(0),
        );
        *seed_idx += 1;
    }
}

/// Time-ordered walk over every boss hit in the timeline. Maintains per-player
/// HP and barrier pools across hits, so the second hit "sees" the leftover shield
/// from the first. Callers drive once per timeline snapshot.
///
/// Returns instance id -> 8-length per-slot results. `out_instance_states`, when
/// given, receives the per-mit-instance state (entries are inserted/overwritten).
pub fn compute_damage_timeline(
    hits: &[BossAbilityInstance],
    hit_types: &[BossAbilityType],
    all_mits: &[MitigationInstance],
    lookup_mit_type: MitTypeLookup<'_>,
    roster: &Roster,
    out_instance_states: Option<&mut HashMap<String, MitInstanceState>>,
) -> HashMap<String, PlayerResults> {
    let type_by_id: HashMap<&str, &BossAbilityType> =
        hit_types.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut out: HashMap<String, PlayerResults> = HashMap::new();

    // Per-player state walked in chronological order. Only shield pools carry
    // between hits; HP is computed per-hit against max HP.
    let base_max_hp: Vec<f64> = roster
        .iter()
        .map(|s| s.hp.unwrap_or(PLAYER_MAX_HP))
        .collect();
    let mut pools: Vec<Vec<BarrierPool>> = roster.iter().map(|_| Vec::new()).collect();

    // Mit-window resolutions computed once per snapshot. See mit_windows.rs.
    //   - dispelled_ends: earliest dispel time per instance (caster slot). Past
    //     this time, the instance's % mit, tiers, max-HP buff, and conditional
    //     gating all stop on its caster. Barriers seeded before are locked.
    //   - consumer_dispel_counts: per `consumes_many` consumer, how many distinct
    //     types it actually dispelled -- drives the per-effect barrier bonus.
    //   - effective_ends: per (instance, recipient), exclusive upper bound when a
    //     same-group refresh or a dispel truncates the natural window.
    //   - conditional_satisfied: per `conditional_bonus` instance, did the gate
    //     fire at cast time?
    let windows = precompute_mit_windows(all_mits, lookup_mit_type, roster);
    let dispelled_ends = &windows.dispelled_ends;
    let consumer_dispel_counts = &windows.consumer_dispel_counts;
    let effective_ends = &windows.effective_ends;
    let conditional_satisfied = &windows.conditional_satisfied;

    // Resolve every instance's library type once; the hit loop below would
    // otherwise repeat the lookup for each (hit, player, instance).
    let mit_types: Vec<Option<&MitigationType>> = all_mits
        .iter()
        .map(|m| lookup_mit_type(&m.type_id))
        .collect();

    let max_hp = MaxHpCalc {
        base_max_hp,
        roster,
        buffs: all_mits
            .iter()
            .zip(&mit_types)
            .filter_map(|(m, mt)| {
                let mt = (*mt)?;
                Some((m, mt, mt.max_hp_buff_pct?))
            })
            .collect(),
        dispelled_ends,
    };

    // Per instance: the truncated window end for each roster slot (the
    // `effective_ends` lookup the hit loop needs), and the latest second at which
    // the instance can cover any hit. A hit outside `[effect_time, window_end]` is
    // never covered by that instance, so the hit loop skips it without the
    // per-player checks.
    let windows_of: Vec<MitWindow> = all_mits
        .iter()
        .zip(&mit_types)
        .map(|(m, mt)| {
            let mut trunc = [None; 8];
            let mut window_end = f64::NEG_INFINITY;
            if let Some(mt) = mt {
                window_end = m.effect_time + instance_active_duration_seconds(mt, Some(m));
                if let Some(ends) = effective_ends.get(&m.id) {
                    for (slot_trunc, player) in trunc.iter_mut().zip(roster.iter()) {
                        *slot_trunc = ends.get(&player.id).copied();
                        if let Some(end) = *slot_trunc {
                            if end > window_end {
                                window_end = end;
                            }
                        }
                    }
                }
            }
            MitWindow { trunc, window_end }
        })
        .collect();

    // Internal per-instance state. Always tracked so cross-type consume can record
    // its parent association; copied to out_instance_states at the end if provided.
    let mut instance_states: HashMap<String, MitInstanceState> = HashMap::new();

    for (id, &satisfied) in conditional_satisfied {
        if satisfied {
            ensure_state(&mut instance_states, id).conditional_bonus_applied = Some(true);
        }
    }
    for (id, &t) in dispelled_ends {
        ensure_state(&mut instance_states, id).dispelled_at = Some(t);
    }
    for (id, &count) in consumer_dispel_counts {
        if count > 0 {
            ensure_state(&mut instance_states, id).dispel_bonus_applied = Some(true);
        }
    }

    // Pre-compute barrier-seeding events; each fires at a mit's effect_time. We
    // don't gate seeding on coverage of any single hit -- barriers apply
    // independently of any given hit (they wait for any hit during their window).
    // Consumer mits (those with `consumes`) emit a seed even if they have no
    // barrier themselves -- the seed handles the dispel side-effect on the
    // consumed pool.
    let mut barrier_events: Vec<BarrierEvent<'_>> = Vec::new();
    for (m, mt) in all_mits.iter().zip(&mit_types) {
        let Some(mt) = *mt else {
            continue;
        };
        if mt.barrier.is_none() && mt.consumes.is_none() {
            continue;
        }
        barrier_events.push(BarrierEvent {
            at: m.effect_time,
            mit: m,
            ty: mt,
        });
    }

    // Chronological order. Tiebreak hits and barrier-seeds by their natural input
    // order -- barrier seeds at t are applied before hit at t (so a shield and the
    // boss hit landing on the same second protects the player).
    let mut sorted_hits: Vec<&BossAbilityInstance> = hits.iter().collect();
    sorted_hits.sort_by(|a, b| cmp_f64(a.effect_time, b.effect_time));
    barrier_events.sort_by(|a, b| cmp_f64(a.at, b.at));
    let sorted_seeds = barrier_events;

    let mut seed_idx = 0usize;

    for inst in sorted_hits {
        apply_seeds(
            inst.effect_time,
            &mut seed_idx,
            &sorted_seeds,
            roster,
            &mut pools,
            &max_hp,
            &mut instance_states,
            consumer_dispel_counts,
        );
        expire_at(&mut pools, inst.effect_time);

        let Some(ty) = type_by_id.get(inst.type_id.as_str()).copied() else {
            out.insert(inst.id.clone(), [None; 8]);
            continue;
        };

        let resolved_hit = resolve_hit(inst, ty);
        // Stack splits the type's base damage evenly across the picked targets;
        // each player then applies their own mits to their share. Guarded against
        // zero targets (conflict-flagged as `unset_target`) -- the per-player loop
        // skips when no slots are picked, but the divisor stays safe regardless.
        let target_count = resolved_hit.target_slot_ids.len();
        let base_damage = if resolved_hit.target_pattern == TargetPattern::Stack && target_count > 0
        {
            resolve_boss_ability(inst, ty).damage / target_count as f64
        } else {
            resolve_boss_ability(inst, ty).damage
        };
        let mut result: PlayerResults = [None; 8];

        // The instances whose window contains this hit, in `all_mits` order (the
        // order the per-player product multiplies in).
        let live: Vec<usize> = windows_of
            .iter()
            .zip(all_mits)
            .enumerate()
            .filter(|(_, (w, m))| {
                !(resolved_hit.effect_time < m.effect_time
                    || resolved_hit.effect_time > w.window_end)
            })
            .map(|(mi, _)| mi)
            .collect();

        for (i, slot) in result.iter_mut().enumerate() {
            if !hit_lands_on(&resolved_hit, i, roster) {
                continue;
            }
            let mut post_mit = base_damage;
            for &mi in &live {
                let (m, Some(mt)) = (&all_mits[mi], mit_types[mi]) else {
                    continue;
                };
                // Untargetable boss: a boss_debuff can't land, so its % mit doesn't
                // apply. Single check at the per-hit level (boss_debuff mits never
                // seed barriers -- recipient_includes returns false -- so the
                // seeding path is already a no-op for them).
                if mt.affects == MitAffects::BossDebuff && !ty.boss_targetable {
                    continue;
                }
                let trunc = windows_of[mi].trunc[i];
                if mit_covers(m, mt, &resolved_hit, i, roster, trunc) {
                    post_mit *= 1.0 - mit_percent_for(mt, resolved_hit.damage_type) / 100.0;
                    // Tier boosts: each tier whose [offset, offset+duration] window
                    // contains the hit's instance-relative time applies
                    // multiplicatively on top of the outer reduction. Models tank
                    // tiered mits like PLD Holy Sheltron (15% x 15% for 0-4s, 15%
                    // for 4-8s).
                    if let Some(tiers) = &mt.tiers {
                        let rel = resolved_hit.effect_time - m.effect_time;
                        for tier in tiers {
                            if rel < tier.offset_seconds {
                                continue;
                            }
                            if rel > tier.offset_seconds + tier.duration_seconds {
                                continue;
                            }
                            let tier_pct = tier
                                .mitigation_per_type
                                .percent_for(resolved_hit.damage_type);
                            if tier_pct > 0.0 {
                                post_mit *= 1.0 - tier_pct / 100.0;
                            }
                        }
                    }
                    // Conditional bonus: cast-time gate snapshot; if satisfied,
                    // applies for every hit this instance covers (full duration,
                    // even if the gating entry falls off mid-window).
                    if let Some(cb) = &mt.conditional_bonus {
                        if conditional_satisfied.get(&m.id).copied().unwrap_or(false) {
                            let bonus_pct =
                                cb.mitigation_per_type.percent_for(resolved_hit.damage_type);
                            if bonus_pct > 0.0 {
                                post_mit *= 1.0 - bonus_pct / 100.0;
                            }
                        }
                    }
                }
            }
            let job = roster
                .get(i)
                .map(|s| s.job)
                .unwrap_or(super::types::JobOrUnset::Unset);
            if derive_role(job) == Role::Tank {
                post_mit *= TANK_MASTERY_MULTIPLIER;
            }

            let mut to_hp = post_mit;
            if let Some(player_pools) = pools.get_mut(i) {
                if !player_pools.is_empty() {
                    let order = sorted_pool_order(player_pools);
                    for idx in order {
                        if to_hp <= 0.0 {
                            break;
                        }
                        let p = &mut player_pools[idx];
                        if p.hp_remaining <= 0.0 {
                            continue;
                        }
                        let absorbed = p.hp_remaining.min(to_hp);
                        p.hp_remaining -= absorbed;
                        to_hp -= absorbed;
                        // Record absorption attribution exactly once, at the hit
                        // that drains this pool to zero. Pool-drop by duration
                        // expiry or by cross-type consume does not run through this
                        // path, so absorbed_at stays unset in those cases --
                        // matching CD-reduce-on-absorb's "absorbed by a boss hit"
                        // semantics.
                        if p.hp_remaining <= 0.0 {
                            let s = ensure_state(&mut instance_states, &p.source_instance_id);
                            if s.absorbed_at.is_none() {
                                s.absorbed_at = Some(inst.effect_time);
                            }
                        }
                    }
                    player_pools.retain(|p| p.hp_remaining > 0.0);
                }
            }

            let cap = max_hp.at(i, inst.effect_time);
            let new_hp = (cap - to_hp).max(0.0);
            let shields_after: f64 = pools
                .get(i)
                // fold from +0.0: `Iterator::sum` starts at -0.0 for f64
                .map(|ps| ps.iter().fold(0.0, |s, p| s + p.hp_remaining))
                .unwrap_or(0.0);
            *slot = Some(PerPlayerHitResult {
                damage_taken_to_hp: to_hp,
                hp_after: new_hp,
                hp_before: cap,
                active_shields_after: shields_after,
                max_hp: cap,
            });
        }

        out.insert(inst.id.clone(), result);
    }

    // Drain seeds past the last hit so cross-type consume records its parent
    // association even for placements that occur after every boss hit (or on
    // timelines with no hits at all). No barrier/HP math depends on this; only
    // state tracking does.
    apply_seeds(
        f64::INFINITY,
        &mut seed_idx,
        &sorted_seeds,
        roster,
        &mut pools,
        &max_hp,
        &mut instance_states,
        consumer_dispel_counts,
    );

    if let Some(out_states) = out_instance_states {
        for (id, s) in instance_states {
            out_states.insert(id, s);
        }
    }
    out
}

fn seed_barrier(
    mit: &MitigationInstance,
    ty: &MitigationType,
    roster: &Roster,
    pools: &mut [Vec<BarrierPool>],
    max_hp: &MaxHpCalc<'_>,
    states: &mut HashMap<String, MitInstanceState>,
    dispel_count: usize,
) {
    // Cross-type consume: dispel the consumed mit's barrier pool on the caster
    // slot before seeding this mit's own pool. Independent of whether this mit
    // itself carries a barrier (a future utility-only consumer still ends the
    // prior pool). The dispelled pool's source instance id is recorded on the
    // consumer for downstream cooldown-mirror / CD-reduce attribution.
    if let Some(consumed_id) = &ty.consumes {
        if let Some(caster_idx) = roster.iter().position(|s| s.id == mit.player_slot_id) {
            if let Some(prior) = pools.get_mut(caster_idx) {
                if !prior.is_empty() {
                    if let Some(dispelled) = prior.iter().find(|p| p.type_id == *consumed_id) {
                        ensure_state(states, &mit.id).consumed_from_instance_id =
                            Some(dispelled.source_instance_id.clone());
                    }
                    prior.retain(|p| p.type_id != *consumed_id);
                }
            }
        }
    }
    let Some(barrier) = &ty.barrier else {
        return;
    };
    // Per-dispelled-effect bonus: barrier value scales linearly with the count of
    // `consumes_many` types this cast actually dispelled. Applied uniformly to
    // every recipient -- the bonus is a property of the cast, not per-slot.
    let bonus_pct = ty.barrier_bonus_per_dispelled_pct.unwrap_or(0.0) * dispel_count as f64;
    let effective_value = barrier.value + bonus_pct;
    let group = non_stacking_group(ty);
    for i in 0..8 {
        let Some(player) = roster.get(i) else {
            continue;
        };
        if !recipient_includes(ty.affects, mit, &player.id) {
            continue;
        }
        // Overwrite per (group, recipient): drop any in-flight pool that shares
        // this mit's non-stacking group on this recipient before seeding the new
        // one. Any leftover hp on the prior pool is discarded; the new pool starts
        // fresh at full size. With no explicit group, this still overwrites per
        // (type_id, recipient) via the implicit type-id-as-group fallback.
        if let Some(prior) = pools.get_mut(i) {
            prior.retain(|p| p.group != group);
        }
        let cap = max_hp.at(i, mit.effect_time);
        let hp_pool = (cap * effective_value) / 100.0;
        if hp_pool <= 0.0 {
            continue;
        }
        if let Some(player_pools) = pools.get_mut(i) {
            player_pools.push(BarrierPool {
                source_instance_id: mit.id.clone(),
                type_id: ty.id.clone(),
                group: group.to_string(),
                applied_at: mit.effect_time,
                expires_at: mit.effect_time + instance_active_duration_seconds(ty, Some(mit)),
                hp_remaining: hp_pool,
            });
        }
    }
}

/// Blocking footprint (in seconds) for a single mit instance -- the period from
/// `inst.effect_time` during which no other instance of the same (type,
/// recipient) may be placed or dragged into. Equals
/// `max(effective_cooldown_seconds, active)`: the buff's active window is itself
/// blocking even when the cooldown is shorter than the duration (Holy Sheltron:
/// 5s CD, 8s active). For every other mit today CD > duration, so this is a
/// no-op. Held abilities feed their instance-resolved active window in (still
/// bounded by `type.duration_seconds`).
pub fn effective_bar_footprint_seconds(
    inst: &MitigationInstance,
    ty: &MitigationType,
    all_mits: &[MitigationInstance],
    lookup_mit_type: MitTypeLookup<'_>,
    per_instance_state: &HashMap<String, MitInstanceState>,
) -> f64 {
    effective_cooldown_seconds(inst, ty, all_mits, lookup_mit_type, per_instance_state)
        .max(instance_active_duration_seconds(ty, Some(inst)))
}

/// Effective cooldown (in seconds) for a single mit instance -- the length from
/// `inst.effect_time` to the end of this instance's footprint after applying
/// CD-reduce-on-absorb. Two cases:
///   1. Non-consumer mit (e.g. PCT Tempera Coat): self-absorb reduces self's CD;
///      additionally, any consumer instance that dispelled THIS instance and was
///      itself absorbed contributes its own reduction (Grassa-absorbed -> -30 to
///      Coat).
///   2. Consumer mit (e.g. PCT Tempera Grassa): the consumer's footprint ends at
///      the SAME absolute time as its parent's -- Grassa is a chained extension of
///      Coat, not an independent ability. The returned value is
///      `(parent.effect_time + parent_effective_cd) - inst.effect_time` so the
///      caller's bar ends at the parent's endpoint x-coordinate. Parent comes from
///      `consumed_from_instance_id` when recorded by the engine; for consumers
///      placed without a live consumed pool (gated/conflicted), the function
///      looks up the in-window consumed-type instance on the same caster slot --
///      its yellow-dashed bar still mirrors a Coat endpoint. Falls back to the
///      consumer's own data CD only when no candidate is found at all.
pub fn effective_cooldown_seconds(
    inst: &MitigationInstance,
    ty: &MitigationType,
    all_mits: &[MitigationInstance],
    lookup_mit_type: MitTypeLookup<'_>,
    per_instance_state: &HashMap<String, MitInstanceState>,
) -> f64 {
    if ty.consumes.is_some() {
        if let Some((parent_inst, parent_type)) =
            find_consumed_parent(inst, ty, all_mits, lookup_mit_type, per_instance_state)
        {
            let parent_cd = effective_cooldown_seconds(
                parent_inst,
                parent_type,
                all_mits,
                lookup_mit_type,
                per_instance_state,
            );
            return (parent_inst.effect_time + parent_cd - inst.effect_time).max(0.0);
        }
        return ty.cooldown_seconds;
    }
    let mut reduction = 0.0;
    let self_state = per_instance_state.get(&inst.id);
    if self_state.is_some_and(|s| s.absorbed_at.is_some()) {
        if let Some(r) = ty.cooldown_reduce_on_absorb {
            reduction += r;
        }
    }
    // Only a state that records `inst` as its consumed parent can contribute below;
    // the (usually tiny) state map is far cheaper to scan than hashing every mit id.
    let has_consumer = per_instance_state
        .values()
        .any(|s| s.consumed_from_instance_id.as_deref() == Some(inst.id.as_str()));
    let candidates = if has_consumer { all_mits } else { &[] };
    for other in candidates {
        if other.id == inst.id {
            continue;
        }
        let Some(other_state) = per_instance_state.get(&other.id) else {
            continue;
        };
        if other_state.consumed_from_instance_id.as_deref() != Some(inst.id.as_str()) {
            continue;
        }
        if other_state.absorbed_at.is_none() {
            continue;
        }
        if let Some(other_type) = lookup_mit_type(&other.type_id) {
            if let Some(r) = other_type.cooldown_reduce_on_absorb {
                reduction += r;
            }
        }
    }
    (ty.cooldown_seconds - reduction).max(0.0)
}

fn find_consumed_parent<'m, 't>(
    inst: &MitigationInstance,
    ty: &MitigationType,
    all_mits: &'m [MitigationInstance],
    lookup_mit_type: MitTypeLookup<'t>,
    per_instance_state: &HashMap<String, MitInstanceState>,
) -> Option<(&'m MitigationInstance, &'t MitigationType)> {
    if let Some(recorded_id) = per_instance_state
        .get(&inst.id)
        .and_then(|s| s.consumed_from_instance_id.as_deref())
        .filter(|id| !id.is_empty())
    {
        let rec = all_mits.iter().find(|m| m.id == recorded_id);
        let rec_type = rec.and_then(|r| lookup_mit_type(&r.type_id));
        if let (Some(rec), Some(rec_type)) = (rec, rec_type) {
            return Some((rec, rec_type));
        }
    }
    let consumed_id = ty.consumes.as_deref()?;
    let consumed_type = lookup_mit_type(consumed_id)?;
    // Latest in-window same-caster instance of the consumed type. Used for the
    // gated-consumer case (consumer placed when the consumed pool was already
    // absorbed) -- the bar still mirrors the would-be parent's endpoint.
    let mut best: Option<&'m MitigationInstance> = None;
    for other in all_mits {
        if other.type_id != consumed_id {
            continue;
        }
        if other.player_slot_id != inst.player_slot_id {
            continue;
        }
        let natural =
            other.effect_time + instance_active_duration_seconds(consumed_type, Some(other));
        if !(other.effect_time <= inst.effect_time && inst.effect_time < natural) {
            continue;
        }
        if best.is_none_or(|b| other.effect_time > b.effect_time) {
            best = Some(other);
        }
    }
    best.map(|b| (b, consumed_type))
}

/// Soonest-to-expire-first; equal-expiry tiebroken oldest-applied-first. Returns
/// the pool indices in that order (stable for full ties).
fn sorted_pool_order(pools: &[BarrierPool]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..pools.len()).collect();
    order.sort_by(|&a, &b| {
        let (pa, pb) = (&pools[a], &pools[b]);
        if pa.expires_at != pb.expires_at {
            return cmp_f64(pa.expires_at, pb.expires_at);
        }
        cmp_f64(pa.applied_at, pb.applied_at)
    });
    order
}

/// Drop pools whose expiry has passed by the time of the hit at `t`. A pool that
/// expires exactly at t is still active for a hit at t (inclusive end, matching
/// coverage's temporal window).
fn expire_at(pools: &mut [Vec<BarrierPool>], t: f64) {
    for p in pools.iter_mut() {
        p.retain(|x| x.expires_at >= t);
    }
}

/// Per-effect-time damage chips, in first-occurrence order of the effect times
/// among the input hits (insertion order). Look up one
/// time with [`DamageByTime::get`] or walk them with [`DamageByTime::iter`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DamageByTime {
    entries: Vec<(f64, PlayerResults)>,
    index: HashMap<u64, usize>,
}

/// Map key for an effect time: `+0` and `-0` must be the same key, so normalize
/// the zero sign before taking the bits.
fn time_key(t: f64) -> u64 {
    if t == 0.0 {
        0
    } else {
        t.to_bits()
    }
}

impl DamageByTime {
    /// Per-player results of the chip at exactly `t` (exact float equality).
    pub fn get(&self, t: f64) -> Option<&PlayerResults> {
        self.index.get(&time_key(t)).map(|&i| &self.entries[i].1)
    }

    /// `(effect_time, per-player results)` in first-occurrence order.
    pub fn iter(&self) -> impl Iterator<Item = (f64, &PlayerResults)> {
        self.entries.iter().map(|(t, r)| (*t, r))
    }

    /// The effect times, in first-occurrence order.
    pub fn times(&self) -> impl Iterator<Item = f64> + '_ {
        self.entries.iter().map(|(t, _)| *t)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn push(&mut self, t: f64, results: PlayerResults) {
        self.index.insert(time_key(t), self.entries.len());
        self.entries.push((t, results));
    }
}

/// Collapses the per-instance damage map into a per-effect-time map: every boss
/// hit landing at the same second is treated as one combined event for display
/// purposes. Per player, post-mit damages add together, lethality applies against
/// the summed total, and HP-after is recomputed from `max_hp - total`. Shield
/// state is carried from the engine's last-processed hit at each time -- the
/// engine already drains pools sequentially across simultaneous hits, so the
/// final `active_shields_after` for any given time is whatever the last hit at
/// that time reported.
///
/// Carried HP fold: after bucketing, the buckets are walked in ascending
/// effect-time order to thread each player's HP across their own chips. A chip
/// whose slot is flagged no-Full-heal by any contributing instance (OR-merge)
/// enters at the previous chip's exit HP (clamped to the current cap) instead of
/// resetting to max. A chip with no flag -- the default -- enters at the cap,
/// reproducing plain per-hit HP isolation exactly. The roster
/// supplies the index->slot-id map for the flag lookup.
pub fn aggregate_damage_by_time(
    hits: &[BossAbilityInstance],
    damage_by_instance: &HashMap<String, PlayerResults>,
    roster: &Roster,
) -> DamageByTime {
    // Preserve input order within each time bucket -- the engine processes
    // simultaneous hits in input order (stable sort), so the bucket's last entry
    // carries the post-all-hits shield state. The buckets keep the instances
    // themselves so the fold can OR-merge their no_full_heal flags.
    let mut bucket_index: HashMap<u64, usize> = HashMap::new();
    let mut buckets: Vec<(f64, Vec<&BossAbilityInstance>)> = Vec::new();
    for h in hits {
        match bucket_index.get(&time_key(h.effect_time)) {
            Some(&i) => buckets[i].1.push(h),
            None => {
                bucket_index.insert(time_key(h.effect_time), buckets.len());
                buckets.push((h.effect_time, vec![h]));
            }
        }
    }

    let mut out = DamageByTime::default();
    for (t, insts) in &buckets {
        let mut aggregated: PlayerResults = [None; 8];
        for (i, slot) in aggregated.iter_mut().enumerate() {
            let mut damage_sum = 0.0;
            let mut shields_after = 0.0;
            let mut cap = 0.0;
            let mut any = false;
            for h in insts {
                let Some(r) = damage_by_instance.get(&h.id).and_then(|v| v[i]) else {
                    continue;
                };
                damage_sum += r.damage_taken_to_hp;
                shields_after = r.active_shields_after;
                cap = r.max_hp;
                any = true;
            }
            if !any {
                continue;
            }
            // hp_before/hp_after are provisional here (full-heal values); the carry
            // fold below overwrites them for flagged chips.
            *slot = Some(PerPlayerHitResult {
                damage_taken_to_hp: damage_sum,
                hp_after: (cap - damage_sum).max(0.0),
                hp_before: cap,
                active_shields_after: shields_after,
                max_hp: cap,
            });
        }
        out.push(*t, aggregated);
    }

    // Carried HP fold. Walk buckets ascending (the entries above are
    // insertion-ordered, not time-ordered). `prev_exit`/`has_prev` track each
    // player's last chip independently -- a player's first chip has no
    // predecessor, so its flag is inert and it always enters at the cap.
    let mut sorted_idx: Vec<usize> = (0..out.entries.len()).collect();
    sorted_idx.sort_by(|&a, &b| cmp_f64(out.entries[a].0, out.entries[b].0));
    let mut prev_exit = [0.0_f64; 8];
    let mut has_prev = [false; 8];
    for ei in sorted_idx {
        let t = out.entries[ei].0;
        let insts_at_t: &[&BossAbilityInstance] = bucket_index
            .get(&time_key(t))
            .map(|&bi| buckets[bi].1.as_slice())
            .unwrap_or(&[]);
        for i in 0..8 {
            let Some(r) = out.entries[ei].1[i].as_mut() else {
                continue;
            };
            let cap = r.max_hp;
            let slot_id = roster.get(i).map(|s| s.id.as_str()).unwrap_or("");
            let no_full_heal = has_prev[i]
                && insts_at_t
                    .iter()
                    .any(|inst| inst.no_full_heal_slot_ids.iter().any(|s| s == slot_id));
            // Clamp the carry to the current cap -- a max-HP buff falling off
            // shrinks it; a buff coming up grants no free HP.
            let enter_hp = if no_full_heal {
                prev_exit[i].min(cap)
            } else {
                cap
            };
            let exit_hp = (enter_hp - r.damage_taken_to_hp).max(0.0);
            r.hp_before = enter_hp;
            r.hp_after = exit_hp;
            prev_exit[i] = exit_hp;
            has_prev[i] = true;
        }
    }
    out
}

#[cfg(test)]
#[path = "damage_tests/mod.rs"]
mod tests;
