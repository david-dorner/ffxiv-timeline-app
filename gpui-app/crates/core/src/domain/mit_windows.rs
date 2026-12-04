//! Mit-window resolutions. Given the full set of mit instances, compute the
//! derived "when does each instance's effect apply" maps that the damage walk
//! (and any future analyses) consume. None of these functions touch boss hits,
//! HP, or barrier pools -- outputs depend only on the mit set's internal
//! structure.
//!
//! Single entry point: [`precompute_mit_windows`]. Sub-passes are also exported
//! individually for direct testing.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use super::damage::MitTypeLookup;
use super::types::{
    instance_active_duration_seconds, non_stacking_group, recipient_includes, MitAffects,
    MitigationInstance, MitigationType, Roster,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MitWindows {
    /// Earliest dispel time per instance id (caster slot). Sourced from
    /// `consumes_many` consumers and from held-ability truncation. Earliest wins.
    pub dispelled_ends: HashMap<String, f64>,
    /// Per `consumes_many` consumer: count of distinct types it actually
    /// dispelled on the caster slot. Drives the per-dispelled-effect barrier
    /// bonus and the `dispel_bonus_applied` UI marker.
    pub consumer_dispel_counts: HashMap<String, usize>,
    /// Per (instance id, recipient id): exclusive upper bound for this mit's
    /// effective active window on that recipient, when truncated by a same-group
    /// refresh or by dispel. Absent => natural window.
    pub effective_ends: HashMap<String, HashMap<String, f64>>,
    /// Per instance id with `conditional_bonus`: was the gate satisfied at cast
    /// time? Snapshot once; applies for the full active window when true.
    pub conditional_satisfied: HashMap<String, bool>,
}

pub fn precompute_mit_windows(
    all_mits: &[MitigationInstance],
    lookup_mit_type: MitTypeLookup<'_>,
    roster: &Roster,
) -> MitWindows {
    let DispelledEnds {
        instance_ends: dispelled_ends,
        consumer_counts: consumer_dispel_counts,
    } = compute_dispelled_ends(all_mits, lookup_mit_type);
    let effective_ends = compute_effective_ends(all_mits, lookup_mit_type, roster, &dispelled_ends);
    let conditional_satisfied =
        compute_conditional_satisfaction(all_mits, lookup_mit_type, &dispelled_ends);
    MitWindows {
        dispelled_ends,
        consumer_dispel_counts,
        effective_ends,
        conditional_satisfied,
    }
}

/// Result of [`compute_dispelled_ends`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DispelledEnds {
    /// Earliest dispel time on the caster slot, per target instance id.
    pub instance_ends: HashMap<String, f64>,
    /// Number of distinct `consumes_many` entries each consumer actually ended.
    pub consumer_counts: HashMap<String, usize>,
}

fn record_end(instance_ends: &mut HashMap<String, f64>, inst_id: &str, t: f64) {
    match instance_ends.get(inst_id) {
        Some(&existing) if t >= existing => {}
        _ => {
            instance_ends.insert(inst_id.to_string(), t);
        }
    }
}

/// Pre-compute dispel state for every `consumes_many` consumer AND every held
/// ability whose intended hold window is interrupted by another mit on the same
/// caster slot.
///
///   - `instance_ends[target_inst_id]` = earliest dispel time on the caster slot.
///     Earliest-dispel-wins across both sources (consumes_many and held-trunc); a
///     later event cannot un-end a buff.
///   - `consumer_counts[consumer_inst_id]` = number of distinct `consumes_many`
///     entries this consumer actually ended (live target instances at its
///     effect_time on its caster slot). Drives the per-consumer barrier bonus.
///     Held-truncation does not contribute to this count.
///
/// Held-truncation: a held ability locks the caster out of other actions during
/// its hold window (effect_time, effect_time + held_time). If another mit on the
/// same caster slot is placed inside that window, the hold ends at the blocker's
/// effect_time. The held mit's active window truncates to
/// (blocker.effect_time + min_duration_seconds) -- the residual after release
/// still plays out. Expressed via the same dispel-clip mechanic as
/// consumes_many so coverage, max-HP buff windows, conditional gates, and bar
/// visualization all honor it for free.
pub fn compute_dispelled_ends(
    all_mits: &[MitigationInstance],
    lookup_mit_type: MitTypeLookup<'_>,
) -> DispelledEnds {
    let mut instance_ends: HashMap<String, f64> = HashMap::new();
    let mut consumer_counts: HashMap<String, usize> = HashMap::new();
    for consumer in all_mits {
        let Some(consumer_type) = lookup_mit_type(&consumer.type_id) else {
            continue;
        };
        let Some(consumes_many) = consumer_type
            .consumes_many
            .as_ref()
            .filter(|v| !v.is_empty())
        else {
            continue;
        };
        let caster_id = consumer.player_slot_id.as_str();
        let t = consumer.effect_time;
        let mut dispelled_type_ids: HashSet<&str> = HashSet::new();
        for target in all_mits {
            if target.id == consumer.id {
                continue;
            }
            if target.player_slot_id != caster_id {
                continue;
            }
            if !consumes_many.contains(&target.type_id) {
                continue;
            }
            let Some(target_type) = lookup_mit_type(&target.type_id) else {
                continue;
            };
            if t < target.effect_time {
                continue;
            }
            if t > target.effect_time + instance_active_duration_seconds(target_type, Some(target))
            {
                continue;
            }
            record_end(&mut instance_ends, &target.id, t);
            dispelled_type_ids.insert(target.type_id.as_str());
        }
        if !dispelled_type_ids.is_empty() {
            consumer_counts.insert(consumer.id.clone(), dispelled_type_ids.len());
        }
    }
    for held in all_mits {
        let Some(held_type) = lookup_mit_type(&held.type_id) else {
            continue;
        };
        let Some(min_dur) = held_type.min_duration_seconds else {
            continue;
        };
        let active_dur = instance_active_duration_seconds(held_type, Some(held));
        let hold_time = active_dur - min_dur;
        if hold_time <= 0.0 {
            continue;
        }
        let hold_end = held.effect_time + hold_time;
        let caster_id = held.player_slot_id.as_str();
        let mut earliest_blocker_t: Option<f64> = None;
        for other in all_mits {
            if other.id == held.id {
                continue;
            }
            if other.player_slot_id != caster_id {
                continue;
            }
            // Gated children of this held instance are continuations, not
            // interruptions. (No held ability has children today -- guard is
            // future-proofing.)
            if other.parent_instance_id.as_deref() == Some(held.id.as_str()) {
                continue;
            }
            if other.effect_time <= held.effect_time {
                continue;
            }
            if other.effect_time >= hold_end {
                continue;
            }
            if earliest_blocker_t.is_none_or(|e| other.effect_time < e) {
                earliest_blocker_t = Some(other.effect_time);
            }
        }
        if let Some(blocker_t) = earliest_blocker_t {
            record_end(&mut instance_ends, &held.id, blocker_t + min_dur);
        }
    }
    DispelledEnds {
        instance_ends,
        consumer_counts,
    }
}

fn set_end(
    ends: &mut HashMap<String, HashMap<String, f64>>,
    inst_id: &str,
    recipient_id: &str,
    t: f64,
) {
    let inner = ends.entry(inst_id.to_string()).or_default();
    match inner.get(recipient_id) {
        Some(&existing) => {
            inner.insert(recipient_id.to_string(), existing.min(t));
        }
        None => {
            inner.insert(recipient_id.to_string(), t);
        }
    }
}

/// Per (mit instance, recipient) -> exclusive upper bound for the mit's active
/// window when the next same-(group, recipient) instance starts inside its
/// natural duration, or when a `consumes_many` consumer dispels this instance on
/// the caster slot. Absent entries -> no overwrite or dispel; `mit_covers` uses
/// the natural inclusive window. Dispel truncation is folded in only for the
/// caster slot for `consumes_many` (caster-only) -- held-truncation expands
/// across every recipient of the dispelled mit (party-wide instances lose
/// coverage on all 8 slots).
///
/// "Group" here is the type's `non_stacking_group`, or its id when unset: same-type-id instances
/// fold into the implicit group (two SCH Expedients refresh each other) and
/// cross-type entries sharing a `non_stacking_group` also coalesce (PLD Reprisal
/// + WAR Reprisal share the "reprisal" debuff slot).
pub fn compute_effective_ends(
    all_mits: &[MitigationInstance],
    lookup_mit_type: MitTypeLookup<'_>,
    roster: &Roster,
    dispelled_ends: &HashMap<String, f64>,
) -> HashMap<String, HashMap<String, f64>> {
    // Instances (with their type and recipients) by group key, in input order. An
    // instance with no recipient belongs to no (group, recipient) pair.
    type Member<'a> = (&'a MitigationInstance, &'a MitigationType, Vec<&'a str>);
    let mut by_group: HashMap<&str, Vec<Member<'_>>> = HashMap::new();
    for m in all_mits {
        let Some(mt) = lookup_mit_type(&m.type_id) else {
            continue;
        };
        let recipients = recipient_ids_for_overwrite(mt, m, roster);
        if recipients.is_empty() {
            continue;
        }
        by_group
            .entry(non_stacking_group(mt))
            .or_default()
            .push((m, mt, recipients));
    }

    let mut ends: HashMap<String, HashMap<String, f64>> = HashMap::new();
    for members in by_group.values() {
        // One stable time sort per group; each recipient's chain is that order
        // filtered to the members reaching it (an instance listing a recipient twice
        // appears twice, back to back).
        let mut sorted: Vec<&Member<'_>> = members.iter().collect();
        sorted.sort_by(|a, b| {
            a.0.effect_time
                .partial_cmp(&b.0.effect_time)
                .unwrap_or(Ordering::Equal)
        });
        let mut recipient_ids: Vec<&str> = Vec::new();
        for (_, _, recipients) in members {
            for r in recipients {
                if !recipient_ids.contains(r) {
                    recipient_ids.push(r);
                }
            }
        }
        for recipient_id in recipient_ids {
            let mut chain: Vec<(&MitigationInstance, &MitigationType)> = Vec::new();
            for (m, mt, recipients) in sorted.iter().copied() {
                for _ in recipients.iter().filter(|r| **r == recipient_id) {
                    chain.push((m, mt));
                }
            }
            for pair in chain.windows(2) {
                let ((cur, mt), (next, _)) = (pair[0], pair[1]);
                let natural = cur.effect_time + instance_active_duration_seconds(mt, Some(cur));
                if next.effect_time < natural {
                    set_end(&mut ends, &cur.id, recipient_id, next.effect_time);
                }
            }
        }
    }

    // Fold in dispel truncation. Expanded across every recipient of the dispelled
    // mit so party-wide instances (held-truncated Passage of Arms) lose coverage
    // on all 8 slots, not just the caster. For self-only dispelled instances (the
    // consumes_many case -- Damnation, Thrill, Bloodwhetting),
    // `recipient_ids_for_overwrite` returns just the caster, so
    // caster-only behavior is preserved. If an existing per-player overwrite
    // truncation is tighter, `set_end`'s min keeps it.
    for (inst_id, &dispel_end) in dispelled_ends {
        let Some(m) = all_mits.iter().find(|x| x.id == *inst_id) else {
            continue;
        };
        let Some(mt) = lookup_mit_type(&m.type_id) else {
            continue;
        };
        for rid in recipient_ids_for_overwrite(mt, m, roster) {
            set_end(&mut ends, inst_id, rid, dispel_end);
        }
    }

    ends
}

/// Cast-time snapshot for every instance whose type carries a `conditional_bonus`.
/// Returns a map keyed by instance id; value `true` => the bonus applies for the
/// entire active window. Gate passes when at least one entry whose id is in
/// `requires_active` (a) has its active window covering `inst.effect_time` and
/// (b) resolves to a recipient set that includes the caster of `inst`. The gating
/// window is the natural `[effect_time, effect_time + duration]`; no
/// re-evaluation happens during the per-hit walk.
pub fn compute_conditional_satisfaction(
    all_mits: &[MitigationInstance],
    lookup_mit_type: MitTypeLookup<'_>,
    dispelled_ends: &HashMap<String, f64>,
) -> HashMap<String, bool> {
    let mut out: HashMap<String, bool> = HashMap::new();
    for m in all_mits {
        let Some(mt) = lookup_mit_type(&m.type_id) else {
            continue;
        };
        let Some(cb) = &mt.conditional_bonus else {
            continue;
        };
        let required = &cb.requires_active;
        let caster_id = m.player_slot_id.as_str();
        let mut satisfied = false;
        for other in all_mits {
            if other.id == m.id {
                continue;
            }
            if !required.contains(&other.type_id) {
                continue;
            }
            let Some(ot) = lookup_mit_type(&other.type_id) else {
                continue;
            };
            if m.effect_time < other.effect_time {
                continue;
            }
            if m.effect_time > other.effect_time + instance_active_duration_seconds(ot, Some(other))
            {
                continue;
            }
            // A gating entry dispelled on its caster slot before this instance's
            // cast time no longer counts (exclusive at dispel time).
            if let Some(&dispel_end) = dispelled_ends.get(&other.id) {
                if other.player_slot_id == caster_id && m.effect_time >= dispel_end {
                    continue;
                }
            }
            if !recipient_includes(ot.affects, other, caster_id) {
                continue;
            }
            satisfied = true;
            break;
        }
        out.insert(m.id.clone(), satisfied);
    }
    out
}

/// Recipient ids used when grouping instances for (type_id, recipient) overwrite.
/// boss_debuff folds into per-player groups because the engine evaluates coverage
/// per player; using each player's id keeps the per-hit lookup in the damage walk
/// uniform across affects kinds.
fn recipient_ids_for_overwrite<'a>(
    mt: &MitigationType,
    m: &'a MitigationInstance,
    roster: &'a Roster,
) -> Vec<&'a str> {
    match mt.affects {
        MitAffects::Self_ => vec![m.player_slot_id.as_str()],
        MitAffects::Target | MitAffects::TargetOrSelf => {
            m.target_slot_ids.iter().map(String::as_str).collect()
        }
        MitAffects::Party | MitAffects::BossDebuff => {
            roster.iter().map(|s| s.id.as_str()).collect()
        }
        MitAffects::None_ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::test_support::{lookup_in, roster_of};
    use crate::domain::types::{ConditionalBonus, Job, MitPerType};

    // ─── Fixtures ───────────────────────────────────────────────────────────

    fn roster() -> Roster {
        roster_of([
            Job::PLD.into(),
            Job::WAR.into(),
            Job::SCH.into(),
            Job::WHM.into(),
            Job::MNK.into(),
            Job::DRG.into(),
            Job::BLM.into(),
            Job::PCT.into(),
        ])
    }

    fn mit(id: &str, type_id: &str, player_slot_id: &str, effect_time: f64) -> MitigationInstance {
        MitigationInstance {
            id: id.into(),
            type_id: type_id.into(),
            player_slot_id: player_slot_id.into(),
            effect_time,
            ..Default::default()
        }
    }

    fn held(
        id: &str,
        slot: &str,
        effect_time: f64,
        held_duration: Option<f64>,
    ) -> MitigationInstance {
        MitigationInstance {
            held_duration_seconds: held_duration,
            ..mit(id, "pld.passage_of_arms", slot, effect_time)
        }
    }

    fn types() -> Vec<MitigationType> {
        let strs = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        vec![
            MitigationType {
                id: "drk.rampart".into(),
                name: "Rampart".into(),
                job: Job::DRK,
                cooldown_seconds: 90.0,
                duration_seconds: 20.0,
                mitigation_per_type: MitPerType::with_all(20.0),
                affects: MitAffects::Self_,
                wiki_url: "https://example.com/rampart".into(),
                ..MitigationType::base()
            },
            // Two job-distinct Reprisal shapes sharing a non_stacking_group: they fold
            // into one slot for effective-end overwrite math (FFXIV Reprisal debuff slot).
            MitigationType {
                id: "drk.reprisal".into(),
                name: "Reprisal".into(),
                job: Job::DRK,
                cooldown_seconds: 60.0,
                duration_seconds: 15.0,
                mitigation_per_type: MitPerType::with_all(10.0),
                affects: MitAffects::BossDebuff,
                non_stacking_group: Some("reprisal".into()),
                wiki_url: "https://example.com/reprisal-drk".into(),
                ..MitigationType::base()
            },
            MitigationType {
                id: "war.reprisal".into(),
                name: "Reprisal".into(),
                job: Job::WAR,
                cooldown_seconds: 60.0,
                duration_seconds: 15.0,
                mitigation_per_type: MitPerType::with_all(10.0),
                affects: MitAffects::BossDebuff,
                non_stacking_group: Some("reprisal".into()),
                wiki_url: "https://example.com/reprisal-war".into(),
                ..MitigationType::base()
            },
            // Passage of Arms shape: party mit, 5s floor extending to 23s by hold.
            // hold-time = active - min = 23 - 5 = 18s.
            MitigationType {
                id: "pld.passage_of_arms".into(),
                name: "Passage of Arms".into(),
                job: Job::PLD,
                cooldown_seconds: 120.0,
                duration_seconds: 23.0,
                min_duration_seconds: Some(5.0),
                mitigation_per_type: MitPerType::with_all(15.0),
                affects: MitAffects::Party,
                wiki_url: "https://example.com/passage-of-arms".into(),
                ..MitigationType::base()
            },
            // Damnation/Thrill/Bloodwhetting stand-in: self mit, 15s.
            MitigationType {
                id: "war.damnation".into(),
                name: "Damnation".into(),
                job: Job::WAR,
                cooldown_seconds: 120.0,
                duration_seconds: 15.0,
                mitigation_per_type: MitPerType::with_all(40.0),
                affects: MitAffects::Self_,
                wiki_url: "https://example.com/damnation".into(),
                ..MitigationType::base()
            },
            MitigationType {
                id: "war.thrill".into(),
                name: "Thrill of Battle".into(),
                job: Job::WAR,
                cooldown_seconds: 90.0,
                duration_seconds: 10.0,
                mitigation_per_type: MitPerType::NONE,
                affects: MitAffects::Self_,
                max_hp_buff_pct: Some(20.0),
                wiki_url: "https://example.com/thrill".into(),
                ..MitigationType::base()
            },
            // Shake It Off shape: dispels both above on the caster.
            MitigationType {
                id: "war.shake_it_off".into(),
                name: "Shake It Off".into(),
                job: Job::WAR,
                cooldown_seconds: 90.0,
                duration_seconds: 30.0,
                mitigation_per_type: MitPerType::NONE,
                affects: MitAffects::Party,
                consumes_many: Some(strs(&["war.damnation", "war.thrill"])),
                wiki_url: "https://example.com/shake-it-off".into(),
                ..MitigationType::base()
            },
            // PLD Intervention shape: target mit with a conditional bonus gated on
            // Rampart/Guardian being active on the caster.
            MitigationType {
                id: "pld.intervention".into(),
                name: "Intervention".into(),
                job: Job::PLD,
                cooldown_seconds: 10.0,
                duration_seconds: 8.0,
                mitigation_per_type: MitPerType::with_all(10.0),
                affects: MitAffects::Target,
                conditional_bonus: Some(ConditionalBonus {
                    requires_active: strs(&["pld.guardian", "drk.rampart"]),
                    mitigation_per_type: MitPerType::with_all(10.0),
                }),
                wiki_url: "https://example.com/intervention".into(),
                ..MitigationType::base()
            },
            MitigationType {
                id: "pld.guardian".into(),
                name: "Guardian".into(),
                job: Job::PLD,
                cooldown_seconds: 120.0,
                duration_seconds: 15.0,
                mitigation_per_type: MitPerType::with_all(40.0),
                affects: MitAffects::Self_,
                wiki_url: "https://example.com/guardian".into(),
                ..MitigationType::base()
            },
        ]
    }

    fn map(entries: &[(&str, f64)]) -> HashMap<String, f64> {
        entries.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    fn end_of(
        ends: &HashMap<String, HashMap<String, f64>>,
        inst: &str,
        recipient: &str,
    ) -> Option<f64> {
        ends.get(inst).and_then(|m| m.get(recipient)).copied()
    }

    // ─── compute_dispelled_ends — consumes_many ───────────────────────────────

    #[test]
    fn records_dispel_time_on_a_live_target_on_the_caster_slot() {
        let types = types();
        let lookup = lookup_in!(&types);
        let target = mit("t", "war.damnation", "s1", 50.0);
        let consumer = mit("c", "war.shake_it_off", "s1", 55.0);
        let DispelledEnds {
            instance_ends,
            consumer_counts,
        } = compute_dispelled_ends(&[target, consumer], &lookup);
        assert_eq!(instance_ends.get("t").copied(), Some(55.0));
        assert_eq!(consumer_counts.get("c").copied(), Some(1));
    }

    #[test]
    fn does_not_dispel_a_target_on_a_different_caster_slot() {
        let types = types();
        let lookup = lookup_in!(&types);
        let target = mit("t", "war.damnation", "s0", 50.0);
        let consumer = mit("c", "war.shake_it_off", "s1", 55.0);
        let DispelledEnds {
            instance_ends,
            consumer_counts,
        } = compute_dispelled_ends(&[target, consumer], &lookup);
        assert!(!instance_ends.contains_key("t"));
        assert!(!consumer_counts.contains_key("c"));
    }

    #[test]
    fn ignores_targets_whose_active_window_has_expired_by_the_consumer_s_cast() {
        // damnation: 15s active; consumer fires at 70 (> 50+15 = 65) -> expired.
        let types = types();
        let lookup = lookup_in!(&types);
        let target = mit("t", "war.damnation", "s1", 50.0);
        let consumer = mit("c", "war.shake_it_off", "s1", 70.0);
        let DispelledEnds {
            instance_ends,
            consumer_counts,
        } = compute_dispelled_ends(&[target, consumer], &lookup);
        assert!(!instance_ends.contains_key("t"));
        assert!(!consumer_counts.contains_key("c"));
    }

    #[test]
    fn counts_distinct_types_not_instance_count_on_the_consumer() {
        // Two damnations on the caster (both somehow live at the same time --
        // contrived, but the engine should count them as one TYPE).
        let types = types();
        let lookup = lookup_in!(&types);
        let t1 = mit("t1", "war.damnation", "s1", 50.0);
        let t2 = mit("t2", "war.thrill", "s1", 52.0);
        let consumer = mit("c", "war.shake_it_off", "s1", 55.0);
        let DispelledEnds {
            consumer_counts, ..
        } = compute_dispelled_ends(&[t1, t2, consumer], &lookup);
        assert_eq!(consumer_counts.get("c").copied(), Some(2));
    }

    #[test]
    fn earliest_dispel_wins_when_two_consumers_target_the_same_instance() {
        let types = types();
        let lookup = lookup_in!(&types);
        let target = mit("t", "war.damnation", "s1", 50.0);
        let early = mit("c1", "war.shake_it_off", "s1", 53.0);
        let late = mit("c2", "war.shake_it_off", "s1", 58.0);
        let DispelledEnds { instance_ends, .. } =
            compute_dispelled_ends(&[target, early, late], &lookup);
        assert_eq!(instance_ends.get("t").copied(), Some(53.0));
    }

    // ─── compute_dispelled_ends — held truncation ─────────────────────────────

    #[test]
    fn blocker_inside_the_hold_window_ends_the_held_mit_at_blocker_plus_min_duration() {
        // held active 23s, min 5s -> hold window = (60, 60+18=78).
        // Blocker at 70 -> end at 70 + 5 = 75.
        let types = types();
        let lookup = lookup_in!(&types);
        let h = held("h", "s0", 60.0, Some(23.0));
        let blocker = mit("b", "drk.rampart", "s0", 70.0);
        let DispelledEnds { instance_ends, .. } = compute_dispelled_ends(&[h, blocker], &lookup);
        assert_eq!(instance_ends.get("h").copied(), Some(75.0));
    }

    #[test]
    fn blocker_outside_the_hold_window_does_not_truncate() {
        let types = types();
        let lookup = lookup_in!(&types);
        let h = held("h", "s0", 60.0, Some(23.0));
        let blocker = mit("b", "drk.rampart", "s0", 90.0); // past hold_end = 78
        let DispelledEnds { instance_ends, .. } = compute_dispelled_ends(&[h, blocker], &lookup);
        assert!(!instance_ends.contains_key("h"));
    }

    #[test]
    fn held_instance_with_no_hold_active_equals_min_is_not_truncated() {
        // No held_duration_seconds -> active falls back to min (5s). hold_time = 0.
        let types = types();
        let lookup = lookup_in!(&types);
        let h = held("h", "s0", 60.0, None);
        let blocker = mit("b", "drk.rampart", "s0", 62.0);
        let DispelledEnds { instance_ends, .. } = compute_dispelled_ends(&[h, blocker], &lookup);
        assert!(!instance_ends.contains_key("h"));
    }

    #[test]
    fn a_blocker_on_a_different_slot_is_ignored() {
        let types = types();
        let lookup = lookup_in!(&types);
        let h = held("h", "s0", 60.0, Some(23.0));
        let blocker = mit("b", "drk.rampart", "s1", 70.0);
        let DispelledEnds { instance_ends, .. } = compute_dispelled_ends(&[h, blocker], &lookup);
        assert!(!instance_ends.contains_key("h"));
    }

    #[test]
    fn earliest_blocker_wins_among_multiple_in_the_hold_window() {
        let types = types();
        let lookup = lookup_in!(&types);
        let h = held("h", "s0", 60.0, Some(23.0));
        let early = mit("b1", "drk.rampart", "s0", 65.0);
        let late = mit("b2", "drk.rampart", "s0", 72.0);
        let DispelledEnds { instance_ends, .. } =
            compute_dispelled_ends(&[h, early, late], &lookup);
        // earliest blocker = 65 -> end at 65 + 5 = 70
        assert_eq!(instance_ends.get("h").copied(), Some(70.0));
    }

    // ─── compute_effective_ends ───────────────────────────────────────────────

    #[test]
    fn earlier_same_type_instance_truncates_at_the_next_instance_s_effect_time() {
        // Two Ramparts on the same caster; second starts inside the first's window.
        let types = types();
        let lookup = lookup_in!(&types);
        let a = mit("a", "drk.rampart", "s0", 60.0);
        let b = mit("b", "drk.rampart", "s0", 70.0);
        let ends = compute_effective_ends(&[a, b], &lookup, &roster(), &HashMap::new());
        assert_eq!(end_of(&ends, "a", "s0"), Some(70.0));
        assert_eq!(end_of(&ends, "b", "s0"), None);
    }

    #[test]
    fn cross_job_non_stacking_group_coalesces_reprisal_pair() {
        // DRK Reprisal and WAR Reprisal share the "reprisal" debuff slot.
        let types = types();
        let lookup = lookup_in!(&types);
        let drk = mit("drk", "drk.reprisal", "s0", 60.0);
        let war = mit("war", "war.reprisal", "s1", 65.0);
        let roster = roster();
        let ends = compute_effective_ends(&[drk, war], &lookup, &roster, &HashMap::new());
        // boss_debuff fans out across all recipients in roster.
        for slot in &roster {
            assert_eq!(end_of(&ends, "drk", &slot.id), Some(65.0));
        }
    }

    #[test]
    fn non_overlapping_instances_produce_no_truncation() {
        let types = types();
        let lookup = lookup_in!(&types);
        let a = mit("a", "drk.rampart", "s0", 60.0);
        let b = mit("b", "drk.rampart", "s0", 85.0); // a's natural end = 60+20 = 80; b starts at 85
        let ends = compute_effective_ends(&[a, b], &lookup, &roster(), &HashMap::new());
        assert!(!ends.contains_key("a"));
        assert!(!ends.contains_key("b"));
    }

    #[test]
    fn dispel_truncation_folds_in_for_the_caster_on_a_self_mit() {
        let types = types();
        let lookup = lookup_in!(&types);
        let target = mit("t", "war.damnation", "s1", 50.0);
        let dispelled = map(&[("t", 55.0)]);
        let ends = compute_effective_ends(&[target], &lookup, &roster(), &dispelled);
        assert_eq!(end_of(&ends, "t", "s1"), Some(55.0));
        // No other recipient is touched (affects=self).
        assert_eq!(end_of(&ends, "t", "s0"), None);
    }

    #[test]
    fn dispel_truncation_on_a_party_mit_expands_to_every_roster_slot() {
        // Held party mit truncated -> every party recipient loses coverage past t.
        let types = types();
        let lookup = lookup_in!(&types);
        let h = held("h", "s0", 60.0, Some(23.0));
        let dispelled = map(&[("h", 70.0)]);
        let roster = roster();
        let ends = compute_effective_ends(&[h], &lookup, &roster, &dispelled);
        for slot in &roster {
            assert_eq!(end_of(&ends, "h", &slot.id), Some(70.0));
        }
    }

    #[test]
    fn math_min_keeps_the_tighter_of_dispel_end_and_overwrite_end_per_recipient() {
        // Same-caster overwrite at 65; dispel folded in at 68 -> overwrite wins.
        let types = types();
        let lookup = lookup_in!(&types);
        let a = mit("a", "drk.rampart", "s0", 60.0);
        let b = mit("b", "drk.rampart", "s0", 65.0);
        let dispelled = map(&[("a", 68.0)]);
        let ends = compute_effective_ends(&[a, b], &lookup, &roster(), &dispelled);
        assert_eq!(end_of(&ends, "a", "s0"), Some(65.0));
    }

    // ─── compute_conditional_satisfaction ─────────────────────────────────────

    fn intervention(effect_time: f64) -> MitigationInstance {
        MitigationInstance {
            target_slot_ids: vec!["s1".into()],
            ..mit("i", "pld.intervention", "s0", effect_time)
        }
    }

    #[test]
    fn gate_active_on_caster_at_cast_time_satisfied() {
        let types = types();
        let lookup = lookup_in!(&types);
        let guard = mit("g", "pld.guardian", "s0", 50.0);
        let out = compute_conditional_satisfaction(
            &[guard, intervention(55.0)],
            &lookup,
            &HashMap::new(),
        );
        assert_eq!(out.get("i").copied(), Some(true));
    }

    #[test]
    fn gate_s_natural_window_ended_before_cast_not_satisfied() {
        // guardian: 15s active. Ended at 65. Cast at 70.
        let types = types();
        let lookup = lookup_in!(&types);
        let guard = mit("g", "pld.guardian", "s0", 50.0);
        let out = compute_conditional_satisfaction(
            &[guard, intervention(70.0)],
            &lookup,
            &HashMap::new(),
        );
        assert_eq!(out.get("i").copied(), Some(false));
    }

    #[test]
    fn gate_dispelled_on_caster_before_cast_not_satisfied() {
        let types = types();
        let lookup = lookup_in!(&types);
        let guard = mit("g", "pld.guardian", "s0", 50.0);
        let dispelled = map(&[("g", 53.0)]);
        let out =
            compute_conditional_satisfaction(&[guard, intervention(55.0)], &lookup, &dispelled);
        assert_eq!(out.get("i").copied(), Some(false));
    }

    #[test]
    fn gate_on_a_different_caster_slot_does_not_satisfy_self_affects() {
        let types = types();
        let lookup = lookup_in!(&types);
        let guard = mit("g", "pld.guardian", "s7", 50.0); // different caster
        let out = compute_conditional_satisfaction(
            &[guard, intervention(55.0)],
            &lookup,
            &HashMap::new(),
        );
        assert_eq!(out.get("i").copied(), Some(false));
    }

    #[test]
    fn instance_without_a_conditional_bonus_is_absent_from_the_map() {
        let types = types();
        let lookup = lookup_in!(&types);
        let rampart = mit("r", "drk.rampart", "s0", 60.0);
        let out = compute_conditional_satisfaction(&[rampart], &lookup, &HashMap::new());
        assert!(!out.contains_key("r"));
    }

    // ─── precompute_mit_windows — integration ─────────────────────────────────

    #[test]
    fn threads_dispelled_ends_into_both_effective_ends_and_conditional_satisfied() {
        // Scenario: Damnation on s1, Shake It Off dispels it at 55. Intervention
        // by s1 on s0 at 56 should NOT count Damnation-as-gate (damnation is not in
        // requires_active; this is just a structural check that the chain runs).
        // Plus a same-type Rampart pair on s0 -> tests overwrite folding.
        let types = types();
        let lookup = lookup_in!(&types);
        let damn = mit("d", "war.damnation", "s1", 50.0);
        let shake = mit("sh", "war.shake_it_off", "s1", 55.0);
        let ramp1 = mit("r1", "drk.rampart", "s0", 60.0);
        let ramp2 = mit("r2", "drk.rampart", "s0", 70.0);
        let result = precompute_mit_windows(&[damn, shake, ramp1, ramp2], &lookup, &roster());

        // Dispel from Shake It Off.
        assert_eq!(result.dispelled_ends.get("d").copied(), Some(55.0));
        assert_eq!(result.consumer_dispel_counts.get("sh").copied(), Some(1));

        // Effective ends: Damnation truncated on s1, Rampart pair on s0.
        assert_eq!(end_of(&result.effective_ends, "d", "s1"), Some(55.0));
        assert_eq!(end_of(&result.effective_ends, "r1", "s0"), Some(70.0));

        // No conditional-bonus mits in this scenario.
        assert_eq!(result.conditional_satisfied.len(), 0);
    }

    #[test]
    fn a_satisfied_conditional_bonus_survives_an_unrelated_dispel() {
        // Guardian gate on s0 (50-65), Intervention by s0 at 55 -> satisfied.
        // Concurrent Damnation on s1 dispelled by Shake It Off at 56 should not
        // change the conditional result.
        let types = types();
        let lookup = lookup_in!(&types);
        let guard = mit("g", "pld.guardian", "s0", 50.0);
        let damn = mit("d", "war.damnation", "s1", 50.0);
        let shake = mit("sh", "war.shake_it_off", "s1", 56.0);
        let result = precompute_mit_windows(
            &[guard, intervention(55.0), damn, shake],
            &lookup,
            &roster(),
        );
        assert_eq!(result.conditional_satisfied.get("i").copied(), Some(true));
        assert_eq!(result.dispelled_ends.get("d").copied(), Some(56.0));
    }
}
