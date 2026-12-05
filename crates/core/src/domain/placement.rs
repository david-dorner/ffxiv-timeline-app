//! Placement legality -- "where may this Bar go?"
//!
//! One module owns every rule about where a mitigation instance may sit on a
//! (player slot, mit type) sub-lane:
//!   * charge-row bucketing (sticky charge_row, derived fallback),
//!   * same-row neighbors blocking by their EFFECTIVE footprint (max of effective
//!     cooldown and active duration),
//!   * shared-recast partners blocking every charge-row for their effective
//!     cooldown window,
//!   * the drag clamp range for an existing Bar (row neighbors, partners,
//!     offset-glued children, the timeline edge),
//!   * the zone of a gated child ([`child_zone`]) and the 2s GCD-floor gap between
//!     its charges.
//!
//! The canvas hover ghost / click placement, the drag clamps, and the Simple
//! Timeline View's Mit picker availability are thin adapters over these
//! functions, so the two views can never disagree about what is legal -- by
//! construction, not by hand-kept parallel copies.
//!
//! Pure domain module: seconds in, seconds out -- no pixels. The mit-library
//! lookup is injected ([`MitTypeLookup`]), as in `damage`. Bounds-checking of a
//! raw cursor position and snapping are NOT this module's concern -- the canvas
//! snaps before calling; the Mit picker places at an exact hit time and never
//! snaps.

use std::collections::HashMap;

use super::cast_resolution::ResolvedCast;
use super::charges::assign_charge_rows_with;
use super::damage::{
    effective_bar_footprint_seconds, effective_cooldown_seconds, state_active_seconds,
    state_recast_seconds, MitInstanceState, MitTypeLookup,
};
use super::types::{
    instance_active_duration_seconds, FormRule, MitigationInstance, MitigationType,
};

/// Multi-charge gated children (today: SCH Consolation) must keep a 2s gap
/// between their casts -- the SCH GCD floor. If a future child adds itself with
/// `max_charges > 1`, lift this into a type-level field.
pub const GATED_CHILD_MIN_GAP_SECONDS: f64 = 2.0;

/// First time at or after `candidate` that is at least
/// [`GATED_CHILD_MIN_GAP_SECONDS`] away from every time in `taken`, so the default
/// positions of one parent's children do not stack on a single second. When no such
/// time fits at or before `latest_sec`, `candidate` is returned unchanged.
pub fn first_free_child_time(candidate: f64, taken: &[f64], latest_sec: f64) -> f64 {
    let mut time = candidate;
    while let Some(next) = taken
        .iter()
        .filter(|t| (time - **t).abs() < GATED_CHILD_MIN_GAP_SECONDS)
        .map(|t| t + GATED_CHILD_MIN_GAP_SECONDS)
        .reduce(f64::max)
    {
        time = next;
    }
    if time <= latest_sec {
        time
    } else {
        candidate
    }
}

/// A half-open `[start_sec, end_sec)` span that blocks placement: a same-(slot,
/// type) neighbor's effective footprint, or a shared-recast partner's effective
/// cooldown window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockingInterval {
    pub start_sec: f64,
    pub end_sec: f64,
}

/// A `[min_sec, max_sec]` clamp range in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SecRange {
    pub min_sec: f64,
    pub max_sec: f64,
}

/// Pure scalar core: the candidate placement occupies
/// `[candidate_sec, candidate_sec + footprint_sec)`; legal iff it overlaps no
/// blocker.
pub fn is_placement_legal(
    candidate_sec: f64,
    footprint_sec: f64,
    blockers: &[BlockingInterval],
) -> bool {
    let candidate_end = candidate_sec + footprint_sec;
    for b in blockers {
        if candidate_sec < b.end_sec && candidate_end > b.start_sec {
            return false;
        }
    }
    true
}

/// Bucket one sub-lane's placements into charge-rows. Sticky row-of-record:
/// `instance.charge_row` when set and in range (placements from the current
/// schema); derived chronologically when not (loaded saves pre-dating the field).
/// The derived fallback only fires when charge_row is `None` -- surviving
/// placements never re-flow onto other rows just because a neighbor was deleted.
/// Always returns `max(1, max_charges)` buckets.
pub fn charge_row_buckets(
    lane_instances: &[MitigationInstance],
    mit_type: &MitigationType,
) -> Vec<Vec<MitigationInstance>> {
    charge_row_buckets_with(lane_instances, mit_type, &|_| mit_type.cooldown_seconds)
}

/// [`charge_row_buckets`] with each placement's own recast for the derived rows.
fn charge_row_buckets_with(
    lane_instances: &[MitigationInstance],
    mit_type: &MitigationType,
    recast_of: &dyn Fn(&MitigationInstance) -> f64,
) -> Vec<Vec<MitigationInstance>> {
    let derived = assign_charge_rows_with(lane_instances, mit_type, recast_of);
    let max_row = (mit_type.max_charges as usize).max(1);
    let mut buckets: Vec<Vec<MitigationInstance>> = vec![Vec::new(); max_row];
    for inst in lane_instances {
        // `charge_row` is any non-negative number (hand-edited files): a fractional
        // in-range value indexes no bucket (there is no bucket 1.5), so the
        // placement lands on no row.
        let row_idx = match inst.charge_row {
            Some(sticky) if sticky >= 0.0 && sticky < max_row as f64 => {
                (sticky.fract() == 0.0).then_some(sticky as usize)
            }
            _ => Some(derived.get(&inst.id).map(|r| r.row_index).unwrap_or(0)),
        };
        if let Some(bucket) = row_idx.and_then(|i| buckets.get_mut(i)) {
            bucket.push(inst.clone());
        }
    }
    buckets
}

pub struct SubLanePlacementArgs<'a, 'l> {
    pub mit_type: &'a MitigationType,
    pub slot_id: &'a str,
    /// Same-(slot, type) placements on this sub-lane, resolved by the caller.
    pub lane_instances: &'a [MitigationInstance],
    /// Shared-recast partner types of `mit_type` (`get_shared_recast_partners` at
    /// the seam).
    pub partner_types: &'a [&'a MitigationType],
    pub all_mits: &'a [MitigationInstance],
    pub lookup_mit_type: MitTypeLookup<'l>,
    pub mit_states: &'a HashMap<String, MitInstanceState>,
}

/// A span of one slot's timeline in which a new cast of the sub-lane's type
/// takes a form with its own recast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FormRecastWindow {
    pub start_sec: f64,
    pub end_sec: f64,
    /// Whether a cast at `end_sec` itself still takes the form.
    pub end_inclusive: bool,
    pub recast_sec: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SubLanePlacement {
    /// Footprint a NEW placement of this type occupies: `max(cooldown, duration)`
    /// from the data values (just the cooldown for a GCD cast) -- worst case,
    /// since the new placement's eventual absorption state is unknown until a boss
    /// hit interacts with it. Where the new cast would take a form with its own
    /// recast, [`SubLanePlacement::footprint_at`] has the footprint instead.
    pub footprint_sec: f64,
    /// Where a new placement takes a form with its own recast, in the order the
    /// forms apply (the first window covering a time decides).
    pub form_recasts: Vec<FormRecastWindow>,
    /// The type's active length when it is not a GCD cast, else 0: the part of a
    /// new placement's footprint that no form changes.
    pub active_floor_sec: f64,
    /// Charge-row buckets ([`charge_row_buckets`]).
    pub rows: Vec<Vec<MitigationInstance>>,
    /// Per row, parallel to `rows[i]`: each placement's effective-footprint span.
    /// Effective = max(effective CD, active duration), so a shrunken bar (e.g. a
    /// Tempera Coat whose shield was absorbed) frees up the space behind it, and a
    /// buff whose active window exceeds its CD (Holy Sheltron) still blocks its
    /// entire active period.
    pub row_blockers: Vec<Vec<BlockingInterval>>,
    /// Shared-recast partner placements on this slot, parallel to
    /// `partner_windows`.
    pub partner_instances: Vec<MitigationInstance>,
    /// Each partner's effective cooldown window -- these block every charge-row.
    /// Partner active duration is irrelevant: the two mits never share an active
    /// window (one is always locked when the other is cast), so only its CD.
    pub partner_windows: Vec<BlockingInterval>,
}

impl SubLanePlacement {
    /// Footprint of a NEW placement at `candidate_sec`: [`Self::footprint_sec`],
    /// with the recast of the form the cast would take there.
    pub fn footprint_at(&self, candidate_sec: f64) -> f64 {
        self.form_recasts
            .iter()
            .find(|w| {
                w.start_sec <= candidate_sec
                    && if w.end_inclusive {
                        candidate_sec <= w.end_sec
                    } else {
                        candidate_sec < w.end_sec
                    }
            })
            .map_or(self.footprint_sec, |w| {
                w.recast_sec.max(self.active_floor_sec)
            })
    }
}

/// Where on `slot_id` a new cast of `mit_type` takes a form that has its own
/// recast: while an instance of the form's trigger type is active there. The
/// trigger's window is the one the walk reported in `mit_states`.
fn form_recast_windows(
    mit_type: &MitigationType,
    slot_id: &str,
    all_mits: &[MitigationInstance],
    lookup_mit_type: MitTypeLookup<'_>,
    mit_states: &HashMap<String, MitInstanceState>,
) -> Vec<FormRecastWindow> {
    let mut windows: Vec<FormRecastWindow> = Vec::new();
    for form in &mit_type.forms {
        let (Some(recast_sec), FormRule::WhileActive(trigger_id)) =
            (form.cooldown_seconds, &form.when)
        else {
            continue;
        };
        let Some(trigger_type) = lookup_mit_type(trigger_id) else {
            continue;
        };
        for m in all_mits {
            if m.player_slot_id != slot_id || m.type_id != *trigger_id {
                continue;
            }
            let whole_end = m.effect_time + state_active_seconds(mit_states, m, trigger_type);
            // A window that was cut short does not include its last second.
            let (end_sec, end_inclusive) = match mit_states.get(&m.id).and_then(|s| s.dispelled_at)
            {
                Some(cut_at) if cut_at <= whole_end => (cut_at, false),
                _ => (whole_end, true),
            };
            windows.push(FormRecastWindow {
                start_sec: m.effect_time,
                end_sec,
                end_inclusive,
                recast_sec,
            });
        }
    }
    windows
}

/// Resolve everything legality needs to know about one (slot, mit type)
/// sub-lane. The result is a plain value -- query it with
/// [`legal_row_placement`] / [`first_legal_row`] / [`blocked_until_sec`], or read
/// the intervals directly to paint.
pub fn resolve_sub_lane_placement(args: &SubLanePlacementArgs<'_, '_>) -> SubLanePlacement {
    let SubLanePlacementArgs {
        mit_type,
        slot_id,
        lane_instances,
        partner_types,
        all_mits,
        lookup_mit_type,
        mit_states,
    } = args;
    let rows = charge_row_buckets_with(lane_instances, mit_type, &|m| {
        state_recast_seconds(mit_states, m, mit_type)
    });
    let row_blockers: Vec<Vec<BlockingInterval>> = rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|m| BlockingInterval {
                    start_sec: m.effect_time,
                    end_sec: m.effect_time
                        + effective_bar_footprint_seconds(
                            m,
                            mit_type,
                            all_mits,
                            *lookup_mit_type,
                            mit_states,
                        ),
                })
                .collect()
        })
        .collect();
    let mut partner_instances: Vec<MitigationInstance> = Vec::new();
    let mut partner_windows: Vec<BlockingInterval> = Vec::new();
    if !partner_types.is_empty() {
        for m in all_mits.iter() {
            if m.player_slot_id != *slot_id {
                continue;
            }
            if !partner_types.iter().any(|p| p.id == m.type_id) {
                continue;
            }
            let Some(t) = lookup_mit_type(&m.type_id) else {
                continue;
            };
            partner_instances.push(m.clone());
            partner_windows.push(BlockingInterval {
                start_sec: m.effect_time,
                end_sec: m.effect_time
                    + effective_cooldown_seconds(m, t, all_mits, *lookup_mit_type, mit_states),
            });
        }
    }
    SubLanePlacement {
        footprint_sec: if mit_type.gcd {
            mit_type.cooldown_seconds
        } else {
            mit_type.cooldown_seconds.max(mit_type.duration_seconds)
        },
        form_recasts: form_recast_windows(
            mit_type,
            slot_id,
            all_mits,
            *lookup_mit_type,
            mit_states,
        ),
        active_floor_sec: if mit_type.gcd {
            0.0
        } else {
            mit_type.duration_seconds
        },
        rows,
        row_blockers,
        partner_instances,
        partner_windows,
    }
}

/// Is placing a NEW instance at `candidate_sec` legal on the given charge-row?
/// (An out-of-range `row_index` has no row blockers.)
pub fn legal_row_placement(
    placement: &SubLanePlacement,
    row_index: usize,
    candidate_sec: f64,
) -> bool {
    // Legal iff it overlaps no row blocker and no partner window.
    let row_blockers = placement
        .row_blockers
        .get(row_index)
        .map_or(&[][..], Vec::as_slice);
    let footprint_sec = placement.footprint_at(candidate_sec);
    is_placement_legal(candidate_sec, footprint_sec, row_blockers)
        && is_placement_legal(candidate_sec, footprint_sec, &placement.partner_windows)
}

/// First charge-row where a NEW placement at `candidate_sec` is legal (matches a
/// canvas click), or `None` when every row is blocked.
pub fn first_legal_row(placement: &SubLanePlacement, candidate_sec: f64) -> Option<usize> {
    (0..placement.rows.len()).find(|&i| legal_row_placement(placement, i, candidate_sec))
}

/// When a lane is blocked at `candidate_sec`: the soonest second it frees up --
/// the latest end among row blockers overlapping the candidate footprint. Returns
/// `candidate_sec` itself when nothing overlaps.
pub fn blocked_until_sec(placement: &SubLanePlacement, candidate_sec: f64) -> f64 {
    let mut until = candidate_sec;
    let footprint_sec = placement.footprint_at(candidate_sec);
    for row in &placement.row_blockers {
        for b in row {
            if candidate_sec < b.end_sec && candidate_sec + footprint_sec > b.start_sec {
                until = until.max(b.end_sec);
            }
        }
    }
    until
}

pub struct BarDragRangeArgs<'a, 'l> {
    pub instance: &'a MitigationInstance,
    pub ty: &'a MitigationType,
    /// Other placements on this bar's charge-row -- bars on other charge-rows of
    /// the same ability are unrelated for drag purposes. May include the instance
    /// itself; it is filtered out.
    pub row_siblings: &'a [MitigationInstance],
    /// Shared-recast partner placements on the same slot.
    pub partner_instances: &'a [MitigationInstance],
    /// Gated children attached to this bar (offset-glued during drag).
    pub child_instances: &'a [MitigationInstance],
    pub fight_duration_sec: f64,
    /// Drag floor: 0 normally (`None`), `-pre_pull_duration_sec` when the timeline
    /// has a Pre-pull section (mits may sit before the pull; boss abilities may
    /// not).
    pub min_sec: Option<f64>,
    pub all_mits: &'a [MitigationInstance],
    pub lookup_mit_type: MitTypeLookup<'l>,
    pub mit_states: &'a HashMap<String, MitInstanceState>,
}

/// Legal `[min_sec, max_sec]` for an existing Bar's effect_time during drag. Row
/// neighbors and partner cooldown windows clamp from whichever side of the bar
/// they sit on; the dragged bar's own right edge uses its own EFFECTIVE footprint,
/// for the same absorbed-shield / long-active reasons as `row_blockers`.
/// Offset-glued children tighten the right edge so dragging never pushes a child
/// past `fight_duration_sec`.
pub fn bar_drag_range(args: &BarDragRangeArgs<'_, '_>) -> SecRange {
    let BarDragRangeArgs {
        instance,
        ty,
        row_siblings,
        partner_instances,
        child_instances,
        fight_duration_sec,
        all_mits,
        lookup_mit_type,
        mit_states,
        ..
    } = args;
    let fight_duration_sec = *fight_duration_sec;
    let this_footprint =
        effective_bar_footprint_seconds(instance, ty, all_mits, *lookup_mit_type, mit_states);
    let mut min_sec = args.min_sec.unwrap_or(0.0);
    let mut max_sec = fight_duration_sec;
    let mut clamp_against = |b: BlockingInterval| {
        // Bars sit on whole seconds, so a fractional footprint (a 2.5 s recast)
        // rounds the bound inward instead of leaving the bar off the grid.
        if b.start_sec < instance.effect_time {
            min_sec = min_sec.max(b.end_sec.ceil());
        } else {
            max_sec = max_sec.min((b.start_sec - this_footprint).floor());
        }
    };
    for n in row_siblings.iter() {
        if n.id == instance.id {
            continue;
        }
        clamp_against(BlockingInterval {
            start_sec: n.effect_time,
            end_sec: n.effect_time
                + effective_bar_footprint_seconds(n, ty, all_mits, *lookup_mit_type, mit_states),
        });
    }
    for p in partner_instances.iter() {
        let Some(p_type) = lookup_mit_type(&p.type_id) else {
            continue;
        };
        clamp_against(BlockingInterval {
            start_sec: p.effect_time,
            end_sec: p.effect_time
                + effective_cooldown_seconds(p, p_type, all_mits, *lookup_mit_type, mit_states),
        });
    }
    for child in child_instances.iter() {
        let offset = child.effect_time - instance.effect_time;
        max_sec = max_sec.min(fight_duration_sec - offset);
    }
    SecRange { min_sec, max_sec }
}

/// A gated parent's window as its children see it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParentWindow {
    /// End of the parent's active window.
    pub end: f64,
    /// Whether `end` itself still belongs to the window.
    pub end_inclusive: bool,
    /// The parent's early end, when it has one that comes before the window
    /// would otherwise end.
    pub early_end: Option<f64>,
}

/// The parent's window for placing or dragging one of its children: the
/// resolved window with every follow-up's cut left out (natural or extended
/// end, capped by the early end), so the child being moved does not bound
/// itself. Without a resolved cast: the natural window.
pub fn parent_window_for_child(
    parent: &MitigationInstance,
    parent_type: &MitigationType,
    resolved: Option<&ResolvedCast>,
) -> ParentWindow {
    match resolved {
        Some(r) => ParentWindow {
            end: r.end_without_follow_up,
            end_inclusive: r.end_without_follow_up_inclusive,
            early_end: (!r.end_without_follow_up_inclusive).then_some(r.end_without_follow_up),
        },
        None => ParentWindow {
            end: parent.effect_time + instance_active_duration_seconds(parent_type, Some(parent)),
            end_inclusive: true,
            early_end: None,
        },
    }
}

/// Where a gated child may be cast, in seconds on the fight clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChildZone {
    pub min_sec: f64,
    pub max_sec: f64,
    /// Whether a child at `max_sec` itself is still inside.
    pub max_inclusive: bool,
}

impl ChildZone {
    pub fn contains(&self, t: f64) -> bool {
        t >= self.min_sec
            && if self.max_inclusive {
                t <= self.max_sec
            } else {
                t < self.max_sec
            }
    }

    /// The zone as an inclusive clamp range for bars, which sit on whole
    /// seconds: an excluded end gives way to the last whole second before it.
    /// Never past the timeline edge.
    pub fn sec_range(&self, fight_duration_sec: f64) -> SecRange {
        let max_sec = if self.max_inclusive {
            self.max_sec
        } else {
            self.max_sec.ceil() - 1.0
        };
        SecRange {
            min_sec: self.min_sec,
            max_sec: max_sec.min(fight_duration_sec),
        }
    }
}

/// The zone of a gated child of `parent`.
///
/// An ordinary child sits from +1s after the parent's cast (it can't share the
/// parent's cast moment) to -1s before the end of its execution zone (players
/// can't realistically activate at the tail of the buff); the execution zone is
/// the child's `execution_zone_seconds`, else the parent type's duration. The
/// parent's early end closes the zone sooner: what a child needs is gone then.
///
/// A follow-up (a child that ends its parent) sits from +1s after the parent's
/// cast for as long as `parent_window` is open, its last second included when
/// the window ends on its own.
pub fn child_zone(
    parent: &MitigationInstance,
    parent_type: &MitigationType,
    child_type: &MitigationType,
    parent_window: &ParentWindow,
) -> ChildZone {
    let min_sec = parent.effect_time + 1.0;
    if child_type.ends_parent {
        return ChildZone {
            min_sec,
            max_sec: parent_window.end,
            max_inclusive: parent_window.end_inclusive,
        };
    }
    let exec_zone_sec = child_type
        .execution_zone_seconds
        .unwrap_or(parent_type.duration_seconds);
    let zone_end = parent.effect_time + exec_zone_sec - 1.0;
    match parent_window.early_end {
        Some(early_end) if early_end <= zone_end => ChildZone {
            min_sec,
            max_sec: early_end,
            max_inclusive: false,
        },
        _ => ChildZone {
            min_sec,
            max_sec: zone_end,
            max_inclusive: true,
        },
    }
}

pub struct ChildDragRangeArgs<'a> {
    pub child: &'a MitigationInstance,
    pub child_type: &'a MitigationType,
    /// The child's zone ([`child_zone`]).
    pub zone: ChildZone,
    pub fight_duration_sec: f64,
    /// All children currently on this parent. May include the child itself and
    /// other child types; only same-type siblings constrain the gap.
    pub siblings: &'a [MitigationInstance],
}

/// Drag clamp for a gated child: its zone, tightened by the 2s GCD-floor gap
/// against other charges of the same child type (multi-charge only -- today SCH
/// Consolation).
pub fn child_drag_range(args: &ChildDragRangeArgs<'_>) -> SecRange {
    let SecRange {
        mut min_sec,
        mut max_sec,
    } = args.zone.sec_range(args.fight_duration_sec);
    if args.child_type.max_charges > 1 {
        for s in args.siblings {
            if s.id == args.child.id {
                continue;
            }
            if s.type_id != args.child.type_id {
                continue;
            }
            if s.effect_time < args.child.effect_time {
                min_sec = min_sec.max(s.effect_time + GATED_CHILD_MIN_GAP_SECONDS);
            } else {
                max_sec = max_sec.min(s.effect_time - GATED_CHILD_MIN_GAP_SECONDS);
            }
        }
    }
    SecRange { min_sec, max_sec }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::mit_library::{get_mit_by_id, get_shared_recast_partners};
    use crate::domain::types::{Job, MitPerType};

    fn mit(id: &str, effect_time: f64) -> MitigationInstance {
        MitigationInstance {
            id: id.into(),
            type_id: "synth.mit".into(),
            player_slot_id: "s0".into(),
            effect_time,
            ..Default::default()
        }
    }

    fn mit_with(
        id: &str,
        effect_time: f64,
        f: impl FnOnce(&mut MitigationInstance),
    ) -> MitigationInstance {
        let mut m = mit(id, effect_time);
        f(&mut m);
        m
    }

    fn mit_type() -> MitigationType {
        MitigationType {
            id: "synth.mit".into(),
            name: "Synth Mit".into(),
            job: Job::DRK,
            cooldown_seconds: 60.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            wiki_url: "https://example.com/mit".into(),
            ..MitigationType::base()
        }
    }

    fn mit_type_with(f: impl FnOnce(&mut MitigationType)) -> MitigationType {
        let mut t = mit_type();
        f(&mut t);
        t
    }

    fn bi(start_sec: f64, end_sec: f64) -> BlockingInterval {
        BlockingInterval { start_sec, end_sec }
    }

    fn range(min_sec: f64, max_sec: f64) -> SecRange {
        SecRange { min_sec, max_sec }
    }

    fn no_states() -> HashMap<String, MitInstanceState> {
        HashMap::new()
    }

    // ─── is_placement_legal ───────────────────────────────────────────────────

    #[test]
    fn legal_when_there_are_no_blockers() {
        assert!(is_placement_legal(0.0, 30.0, &[]));
    }

    #[test]
    fn illegal_when_the_candidate_footprint_overlaps_a_blocker() {
        // Candidate [10, 40) vs blocker [30, 60): overlap on [30, 40).
        assert!(!is_placement_legal(10.0, 30.0, &[bi(30.0, 60.0)]));
    }

    #[test]
    fn legal_when_the_candidate_ends_exactly_where_a_blocker_starts_half_open() {
        // Candidate [0, 30) vs blocker [30, 60): touch at 30, no overlap.
        assert!(is_placement_legal(0.0, 30.0, &[bi(30.0, 60.0)]));
    }

    #[test]
    fn legal_when_the_candidate_starts_exactly_where_a_blocker_ends_half_open() {
        // Candidate [60, 90) vs blocker [30, 60): touch at 60, no overlap.
        assert!(is_placement_legal(60.0, 30.0, &[bi(30.0, 60.0)]));
    }

    #[test]
    fn illegal_when_any_one_of_several_blockers_overlaps() {
        let blockers = [bi(0.0, 5.0), bi(50.0, 80.0)];
        // Candidate [45, 75) clears the first, overlaps the second.
        assert!(!is_placement_legal(45.0, 30.0, &blockers));
    }

    #[test]
    fn illegal_when_the_candidate_is_fully_inside_a_blocker() {
        assert!(!is_placement_legal(40.0, 10.0, &[bi(30.0, 60.0)]));
    }

    // ─── charge_row_buckets ───────────────────────────────────────────────────

    fn type_2x() -> MitigationType {
        mit_type_with(|t| t.max_charges = 2)
    }

    #[test]
    fn respects_a_sticky_charge_row_over_the_derived_assignment() {
        // Chronologically "a" would derive to row 0, but its sticky row says 1.
        let a = mit_with("a", 0.0, |m| m.charge_row = Some(1.0));
        let buckets = charge_row_buckets(std::slice::from_ref(&a), &type_2x());
        assert_eq!(buckets[0], Vec::<MitigationInstance>::new());
        assert_eq!(buckets[1], vec![a]);
    }

    #[test]
    fn falls_back_to_derived_chronological_rows_when_charge_row_is_unset() {
        let a = mit("a", 0.0);
        let b = mit("b", 30.0); // within a's cooldown -> spills to row 1
        let buckets = charge_row_buckets(&[a.clone(), b.clone()], &type_2x());
        assert_eq!(buckets[0], vec![a]);
        assert_eq!(buckets[1], vec![b]);
    }

    #[test]
    fn treats_an_out_of_range_sticky_row_as_unset() {
        let a = mit_with("a", 0.0, |m| m.charge_row = Some(5.0));
        let buckets = charge_row_buckets(std::slice::from_ref(&a), &type_2x());
        assert_eq!(buckets[0], vec![a]);
    }

    #[test]
    fn a_fractional_in_range_sticky_row_matches_no_bucket_and_is_dropped() {
        // A fractional charge_row indexes no bucket: the bar lands on no row (it does
        // not fall back to the derived row, and is not truncated into row 1).
        let a = mit_with("a", 0.0, |m| m.charge_row = Some(1.5));
        let buckets = charge_row_buckets(std::slice::from_ref(&a), &type_2x());
        assert_eq!(buckets.len(), 2);
        assert!(buckets.iter().all(Vec::is_empty));
    }

    #[test]
    fn a_negative_sticky_row_is_treated_as_unset() {
        let a = mit_with("a", 0.0, |m| m.charge_row = Some(-1.0));
        let buckets = charge_row_buckets(std::slice::from_ref(&a), &type_2x());
        assert_eq!(buckets[0], vec![a]);
    }

    #[test]
    fn single_charge_types_always_produce_one_bucket() {
        let buckets = charge_row_buckets(&[mit("a", 0.0)], &mit_type());
        assert_eq!(buckets.len(), 1);
    }

    // ─── resolve_sub_lane_placement ────────────────────────────────────────────

    #[test]
    fn footprint_of_a_new_placement_is_max_cooldown_duration() {
        let long_active = mit_type_with(|t| {
            t.cooldown_seconds = 8.0;
            t.duration_seconds = 23.0;
        });
        let lookup = |_: &str| Some(&long_active);
        let p = resolve_sub_lane_placement(&SubLanePlacementArgs {
            mit_type: &long_active,
            slot_id: "s0",
            lane_instances: &[],
            partner_types: &[],
            all_mits: &[],
            lookup_mit_type: &lookup,
            mit_states: &no_states(),
        });
        assert_eq!(p.footprint_sec, 23.0);
    }

    fn gcd_type() -> MitigationType {
        mit_type_with(|t| {
            t.cooldown_seconds = 2.5;
            t.duration_seconds = 30.0;
            t.gcd = true;
        })
    }

    fn gcd_lane(a: &MitigationInstance, ty: &MitigationType) -> SubLanePlacement {
        let lookup = |_: &str| Some(ty);
        resolve_sub_lane_placement(&SubLanePlacementArgs {
            mit_type: ty,
            slot_id: "s0",
            lane_instances: std::slice::from_ref(a),
            partner_types: &[],
            all_mits: std::slice::from_ref(a),
            lookup_mit_type: &lookup,
            mit_states: &no_states(),
        })
    }

    #[test]
    fn footprint_of_a_new_gcd_placement_is_its_recast() {
        let ty = gcd_type();
        let p = gcd_lane(&mit("a", 100.0), &ty);
        assert_eq!(p.footprint_sec, 2.5);
        assert_eq!(p.row_blockers[0], vec![bi(100.0, 102.5)]);
    }

    #[test]
    fn a_gcd_lane_takes_a_second_cast_three_seconds_later_but_not_two() {
        let ty = gcd_type();
        let p = gcd_lane(&mit("a", 100.0), &ty);
        assert!(!legal_row_placement(&p, 0, 102.0));
        assert!(legal_row_placement(&p, 0, 103.0));
        assert!(!legal_row_placement(&p, 0, 98.0));
        assert!(legal_row_placement(&p, 0, 97.0));
        assert_eq!(blocked_until_sec(&p, 102.0), 102.5);
    }

    #[test]
    fn the_same_lane_without_the_gcd_flag_blocks_for_the_duration() {
        let ty = mit_type_with(|t| {
            t.cooldown_seconds = 2.5;
            t.duration_seconds = 30.0;
        });
        let p = gcd_lane(&mit("a", 100.0), &ty);
        assert_eq!(p.footprint_sec, 30.0);
        assert!(!legal_row_placement(&p, 0, 103.0));
    }

    #[test]
    fn row_blockers_span_each_placement_s_effective_footprint() {
        let ty = mit_type();
        let a = mit("a", 100.0);
        let lookup = |_: &str| Some(&ty);
        let p = resolve_sub_lane_placement(&SubLanePlacementArgs {
            mit_type: &ty,
            slot_id: "s0",
            lane_instances: std::slice::from_ref(&a),
            partner_types: &[],
            all_mits: std::slice::from_ref(&a),
            lookup_mit_type: &lookup,
            mit_states: &no_states(),
        });
        assert_eq!(p.row_blockers[0], vec![bi(100.0, 160.0)]);
    }

    #[test]
    fn an_absorbed_bar_with_cooldown_reduce_on_absorb_blocks_a_shorter_span() {
        let ty = mit_type_with(|t| t.cooldown_reduce_on_absorb = Some(30.0));
        let a = mit("a", 100.0);
        let lookup = |_: &str| Some(&ty);
        let states: HashMap<String, MitInstanceState> = HashMap::from([(
            "a".to_string(),
            MitInstanceState {
                absorbed_at: Some(105.0),
                ..Default::default()
            },
        )]);
        let p = resolve_sub_lane_placement(&SubLanePlacementArgs {
            mit_type: &ty,
            slot_id: "s0",
            lane_instances: std::slice::from_ref(&a),
            partner_types: &[],
            all_mits: std::slice::from_ref(&a),
            lookup_mit_type: &lookup,
            mit_states: &states,
        });
        // Effective CD 30, active duration 10 -> footprint max(30, 10) = 30.
        assert_eq!(p.row_blockers[0], vec![bi(100.0, 130.0)]);
    }

    #[test]
    fn collects_shared_recast_partner_cooldown_windows_on_the_same_slot_only() {
        let ty = mit_type();
        let partner_type = MitigationType {
            id: "synth.partner".into(),
            name: "Synth Partner".into(),
            ..mit_type()
        };
        let on_slot = mit_with("p1", 50.0, |m| m.type_id = "synth.partner".into());
        let other_slot = mit_with("p2", 200.0, |m| {
            m.type_id = "synth.partner".into();
            m.player_slot_id = "s1".into();
        });
        let all = [on_slot.clone(), other_slot];
        let lookup = |id: &str| {
            if id == "synth.partner" {
                Some(&partner_type)
            } else {
                Some(&ty)
            }
        };
        let partners = [&partner_type];
        let p = resolve_sub_lane_placement(&SubLanePlacementArgs {
            mit_type: &ty,
            slot_id: "s0",
            lane_instances: &[],
            partner_types: &partners,
            all_mits: &all,
            lookup_mit_type: &lookup,
            mit_states: &no_states(),
        });
        assert_eq!(p.partner_instances, vec![on_slot]);
        assert_eq!(p.partner_windows, vec![bi(50.0, 110.0)]);
    }

    // ─── a form with its own recast ───────────────────────────────────────────

    /// A 15s-recast, 1s-long type whose recast is 1s while `synth.trigger` (20s)
    /// is active on the slot, and that trigger.
    fn formed_types() -> [MitigationType; 2] {
        use crate::domain::types::{FormBarrier, MitForm};
        [
            mit_type_with(|t| {
                t.cooldown_seconds = 15.0;
                t.duration_seconds = 1.0;
                t.forms = vec![MitForm {
                    when: FormRule::WhileActive("synth.trigger".into()),
                    name: "Formed".into(),
                    icon: None,
                    barrier: FormBarrier::Keep,
                    cooldown_seconds: Some(1.0),
                    resource_effects: None,
                    wiki_url: None,
                }];
            }),
            mit_type_with(|t| {
                t.id = "synth.trigger".into();
                t.cooldown_seconds = 180.0;
                t.duration_seconds = 20.0;
            }),
        ]
    }

    /// The sub-lane of the formed type with `lane` on it and a trigger at 100.
    fn formed_lane(
        lane: &[MitigationInstance],
        states: &HashMap<String, MitInstanceState>,
    ) -> SubLanePlacement {
        let types = formed_types();
        let trigger = mit_with("trigger", 100.0, |m| m.type_id = "synth.trigger".into());
        let mut all = lane.to_vec();
        all.push(trigger);
        resolve_sub_lane_placement(&SubLanePlacementArgs {
            mit_type: &types[0],
            slot_id: "s0",
            lane_instances: lane,
            partner_types: &[],
            all_mits: &all,
            lookup_mit_type: &|id| types.iter().find(|t| t.id == id),
            mit_states: states,
        })
    }

    fn state_of(id: &str, state: MitInstanceState) -> HashMap<String, MitInstanceState> {
        HashMap::from([(id.to_string(), state)])
    }

    #[test]
    fn a_new_placement_has_the_recast_of_the_form_it_would_take() {
        let p = formed_lane(&[], &no_states());
        assert_eq!(p.footprint_sec, 15.0);
        assert_eq!(p.footprint_at(99.0), 15.0);
        // The trigger's window, both ends included.
        assert_eq!(p.footprint_at(100.0), 1.0);
        assert_eq!(p.footprint_at(120.0), 1.0);
        assert_eq!(p.footprint_at(121.0), 15.0);
    }

    #[test]
    fn a_trigger_window_that_was_cut_short_gives_the_form_only_up_to_the_cut() {
        let cut = state_of(
            "trigger",
            MitInstanceState {
                dispelled_at: Some(110.0),
                active_seconds: Some(10.0),
                ..Default::default()
            },
        );
        let p = formed_lane(&[], &cut);
        assert_eq!(p.footprint_at(109.0), 1.0);
        assert_eq!(p.footprint_at(110.0), 15.0);
        // An extended window gives it for longer, its end included.
        let extended = state_of(
            "trigger",
            MitInstanceState {
                active_seconds: Some(35.0),
                ..Default::default()
            },
        );
        let p = formed_lane(&[], &extended);
        assert_eq!(p.footprint_at(135.0), 1.0);
        assert_eq!(p.footprint_at(136.0), 15.0);
    }

    #[test]
    fn a_form_never_shrinks_the_footprint_below_the_active_length() {
        // The same lane with a 15s-long effect: the 1s recast does not free the
        // seconds the effect itself occupies.
        let mut types = formed_types();
        types[0].duration_seconds = 15.0;
        let trigger = mit_with("trigger", 100.0, |m| m.type_id = "synth.trigger".into());
        let p = resolve_sub_lane_placement(&SubLanePlacementArgs {
            mit_type: &types[0],
            slot_id: "s0",
            lane_instances: &[],
            partner_types: &[],
            all_mits: &[trigger],
            lookup_mit_type: &|id| types.iter().find(|t| t.id == id),
            mit_states: &no_states(),
        });
        assert_eq!(p.footprint_at(105.0), 15.0);
    }

    #[test]
    fn a_cast_in_a_short_recast_form_blocks_its_sub_lane_only_that_long() {
        // The cast at 105 took the 1s form; the one at 130 has the type's 15s.
        let formed = mit("formed", 105.0);
        let plain = mit("plain", 130.0);
        let states = state_of(
            "formed",
            MitInstanceState {
                recast_seconds: Some(1.0),
                ..Default::default()
            },
        );
        let p = formed_lane(&[formed, plain], &states);
        assert_eq!(p.row_blockers[0], vec![bi(105.0, 106.0), bi(130.0, 145.0)]);
        // One second on either side of the formed cast is free, inside the window.
        assert!(legal_row_placement(&p, 0, 104.0));
        assert!(!legal_row_placement(&p, 0, 105.0));
        assert!(legal_row_placement(&p, 0, 106.0));
        // Outside the window a new cast needs the whole 15s before the next one.
        assert!(!legal_row_placement(&p, 0, 125.0));
        assert_eq!(blocked_until_sec(&p, 125.0), 145.0);
        // Another slot's trigger gives no form here.
        let types = formed_types();
        let other_slot = resolve_sub_lane_placement(&SubLanePlacementArgs {
            mit_type: &types[0],
            slot_id: "s1",
            lane_instances: &[],
            partner_types: &[],
            all_mits: &[mit_with("trigger", 100.0, |m| {
                m.type_id = "synth.trigger".into()
            })],
            lookup_mit_type: &|id| types.iter().find(|t| t.id == id),
            mit_states: &no_states(),
        });
        assert!(other_slot.form_recasts.is_empty());
    }

    #[test]
    fn derived_charge_rows_use_each_cast_s_own_recast() {
        // Two charges, 60s recast. The cast at 0 took a 1s form, so the cast at 30
        // derives onto the first row again instead of spilling onto the second.
        let t2x = type_2x();
        let a = mit("a", 0.0);
        let b = mit("b", 30.0);
        let lane = [a.clone(), b.clone()];
        let resolve = |states: &HashMap<String, MitInstanceState>| {
            resolve_sub_lane_placement(&SubLanePlacementArgs {
                mit_type: &t2x,
                slot_id: "s0",
                lane_instances: &lane,
                partner_types: &[],
                all_mits: &lane,
                lookup_mit_type: &|_| Some(&t2x),
                mit_states: states,
            })
        };
        assert_eq!(
            resolve(&no_states()).rows,
            vec![vec![a.clone()], vec![b.clone()]]
        );
        let short = state_of(
            "a",
            MitInstanceState {
                recast_seconds: Some(1.0),
                ..Default::default()
            },
        );
        assert_eq!(resolve(&short).rows, vec![vec![a, b], vec![]]);
    }

    // ─── legal_row_placement / first_legal_row / blocked_until_sec ────────────────

    fn placement_with(
        lane_instances: &[MitigationInstance],
        partner: Option<&MitigationInstance>,
    ) -> SubLanePlacement {
        let t2x = type_2x();
        let partner_type = MitigationType {
            id: "synth.partner".into(),
            name: "Synth Partner".into(),
            ..mit_type()
        };
        let mut all: Vec<MitigationInstance> = lane_instances.to_vec();
        if let Some(p) = partner {
            all.push(p.clone());
        }
        let lookup = |id: &str| {
            if id == "synth.partner" {
                Some(&partner_type)
            } else {
                Some(&t2x)
            }
        };
        let partners: Vec<&MitigationType> = if partner.is_some() {
            vec![&partner_type]
        } else {
            vec![]
        };
        resolve_sub_lane_placement(&SubLanePlacementArgs {
            mit_type: &t2x,
            slot_id: "s0",
            lane_instances,
            partner_types: &partners,
            all_mits: &all,
            lookup_mit_type: &lookup,
            mit_states: &no_states(),
        })
    }

    #[test]
    fn a_row_is_blocked_by_its_own_placements_but_not_the_other_row_s() {
        let a = mit_with("a", 0.0, |m| m.charge_row = Some(0.0));
        let p = placement_with(&[a], None);
        assert!(!legal_row_placement(&p, 0, 30.0));
        assert!(legal_row_placement(&p, 1, 30.0));
    }

    #[test]
    fn first_legal_row_picks_the_first_free_charge_row_matching_a_canvas_click() {
        let a = mit_with("a", 0.0, |m| m.charge_row = Some(0.0));
        let p = placement_with(&[a], None);
        assert_eq!(first_legal_row(&p, 30.0), Some(1));
        assert_eq!(first_legal_row(&p, 60.0), Some(0));
    }

    #[test]
    fn a_shared_recast_partner_window_blocks_every_charge_row() {
        let partner = mit_with("p1", 20.0, |m| m.type_id = "synth.partner".into());
        let p = placement_with(&[], Some(&partner));
        assert_eq!(first_legal_row(&p, 30.0), None);
        assert_eq!(first_legal_row(&p, 80.0), Some(0));
    }

    #[test]
    fn blocked_until_sec_reports_the_latest_overlapping_blocker_end() {
        let a = mit_with("a", 0.0, |m| m.charge_row = Some(0.0));
        let b = mit_with("b", 10.0, |m| m.charge_row = Some(1.0));
        let p = placement_with(&[a, b], None);
        // Candidate at 30 overlaps a (ends 60) and b (ends 70).
        assert_eq!(blocked_until_sec(&p, 30.0), 70.0);
    }

    #[test]
    fn blocked_until_sec_returns_the_candidate_itself_when_nothing_overlaps() {
        let p = placement_with(&[], None);
        assert_eq!(blocked_until_sec(&p, 30.0), 30.0);
    }

    // ─── bar_drag_range ───────────────────────────────────────────────────────

    struct RangeIn<'a> {
        instance: &'a MitigationInstance,
        row_siblings: Vec<MitigationInstance>,
        partner_instances: Vec<MitigationInstance>,
        child_instances: Vec<MitigationInstance>,
        fight_duration_sec: f64,
        min_sec: Option<f64>,
    }

    fn range_in(instance: &MitigationInstance) -> RangeIn<'_> {
        RangeIn {
            instance,
            row_siblings: vec![],
            partner_instances: vec![],
            child_instances: vec![],
            fight_duration_sec: 600.0,
            min_sec: None,
        }
    }

    fn drag_range(a: RangeIn<'_>) -> SecRange {
        let ty = mit_type();
        let partner_type = MitigationType {
            id: "synth.partner".into(),
            name: "Synth Partner".into(),
            ..mit_type()
        };
        let lookup = |id: &str| {
            if id == "synth.partner" {
                Some(&partner_type)
            } else {
                Some(&ty)
            }
        };
        let mut all = vec![a.instance.clone()];
        all.extend(a.row_siblings.iter().cloned());
        all.extend(a.partner_instances.iter().cloned());
        all.extend(a.child_instances.iter().cloned());
        bar_drag_range(&BarDragRangeArgs {
            instance: a.instance,
            ty: &ty,
            row_siblings: &a.row_siblings,
            partner_instances: &a.partner_instances,
            child_instances: &a.child_instances,
            fight_duration_sec: a.fight_duration_sec,
            min_sec: a.min_sec,
            all_mits: &all,
            lookup_mit_type: &lookup,
            mit_states: &no_states(),
        })
    }

    #[test]
    fn an_unconstrained_bar_ranges_over_the_whole_fight() {
        let a = mit("a", 100.0);
        assert_eq!(drag_range(range_in(&a)), range(0.0, 600.0));
    }

    #[test]
    fn a_negative_min_sec_pre_pull_section_extends_the_floor_left_of_the_pull() {
        let a = mit("a", 100.0);
        let r = RangeIn {
            min_sec: Some(-15.0),
            ..range_in(&a)
        };
        assert_eq!(drag_range(r), range(-15.0, 600.0));
    }

    #[test]
    fn a_next_neighbor_still_clamps_a_bar_sitting_in_the_pre_pull_section() {
        let this = mit("b", -10.0);
        let next = mit("c", 100.0); // self's footprint (60) must end by 100
        let r = RangeIn {
            row_siblings: vec![this.clone(), next],
            min_sec: Some(-15.0),
            ..range_in(&this)
        };
        assert_eq!(drag_range(r), range(-15.0, 40.0));
    }

    #[test]
    fn clamps_against_the_previous_neighbor_s_footprint_end_and_the_next_neighbor_s_start() {
        let this = mit("b", 100.0);
        let prev = mit("a", 0.0); // footprint ends at 60
        let next = mit("c", 300.0); // self's footprint (60) must end by 300
        let r = RangeIn {
            row_siblings: vec![prev, this.clone(), next],
            ..range_in(&this)
        };
        assert_eq!(drag_range(r), range(60.0, 240.0));
    }

    #[test]
    fn clamps_against_a_shared_recast_partner_s_cooldown_window_on_either_side() {
        let this = mit("b", 100.0);
        let before = mit_with("p1", 20.0, |m| m.type_id = "synth.partner".into()); // CD ends at 80
        let after = mit_with("p2", 250.0, |m| m.type_id = "synth.partner".into());
        let r = RangeIn {
            partner_instances: vec![before, after],
            ..range_in(&this)
        };
        assert_eq!(drag_range(r), range(80.0, 190.0));
    }

    #[test]
    fn tightens_the_right_edge_so_offset_glued_children_stay_within_the_fight() {
        let this = mit("a", 100.0);
        let child = mit_with("k", 110.0, |m| {
            m.type_id = "synth.child".into();
            m.parent_instance_id = Some("a".into());
        });
        // Child rides at +10s -> parent may move to at most 600 - 10 = 590.
        let r = RangeIn {
            child_instances: vec![child],
            ..range_in(&this)
        };
        assert_eq!(drag_range(r), range(0.0, 590.0));
    }

    #[test]
    fn a_gcd_lane_drag_range_stays_on_whole_seconds_next_to_a_neighbor() {
        let ty = gcd_type();
        let lookup = |_: &str| Some(&ty);
        let first = mit("a", 10.0);
        let second = mit("b", 20.0);
        let all = vec![first.clone(), second.clone()];
        let range_of = |instance: &MitigationInstance| {
            bar_drag_range(&BarDragRangeArgs {
                instance,
                ty: &ty,
                row_siblings: &all,
                partner_instances: &[],
                child_instances: &[],
                fight_duration_sec: 600.0,
                min_sec: None,
                all_mits: &all,
                lookup_mit_type: &lookup,
                mit_states: &no_states(),
            })
        };
        // A 2.5 s recast leaves the earlier cast at most 17 and the later at least 13.
        assert_eq!(range_of(&second), range(13.0, 600.0));
        assert_eq!(range_of(&first), range(0.0, 17.0));
    }

    #[test]
    fn the_first_free_child_time_steps_past_taken_seconds() {
        assert_eq!(first_free_child_time(12.0, &[], 30.0), 12.0);
        assert_eq!(first_free_child_time(12.0, &[12.0], 30.0), 14.0);
        assert_eq!(first_free_child_time(12.0, &[11.0], 30.0), 13.0);
        assert_eq!(first_free_child_time(12.0, &[12.0, 14.0, 16.0], 30.0), 18.0);
        assert_eq!(first_free_child_time(12.0, &[10.0], 30.0), 12.0);
    }

    #[test]
    fn the_first_free_child_time_keeps_the_candidate_when_nothing_fits_in_the_zone() {
        assert_eq!(first_free_child_time(12.0, &[12.0, 14.0], 15.0), 12.0);
    }

    // ─── child_zone / child_drag_range ──────────────────────────────────────────

    fn child_type() -> MitigationType {
        MitigationType {
            id: "synth.child".into(),
            name: "Synth Child".into(),
            max_charges: 2,
            ..mit_type()
        }
    }

    /// A parent at `effect_time` whose type lasts 20 s.
    fn parent_at(effect_time: f64) -> (MitigationInstance, MitigationType) {
        (
            mit("p", effect_time),
            mit_type_with(|t| t.duration_seconds = 20.0),
        )
    }

    fn open_to(end: f64) -> ParentWindow {
        ParentWindow {
            end,
            end_inclusive: true,
            early_end: None,
        }
    }

    fn ended_early_at(end: f64) -> ParentWindow {
        ParentWindow {
            end,
            end_inclusive: false,
            early_end: Some(end),
        }
    }

    fn follow_up_type() -> MitigationType {
        MitigationType {
            ends_parent: true,
            max_charges: 1,
            ..child_type()
        }
    }

    /// The zone of an ordinary child of a parent at 100 lasting 20 s.
    fn zone_at_100() -> ChildZone {
        let (parent, parent_type) = parent_at(100.0);
        child_zone(&parent, &parent_type, &child_type(), &open_to(120.0))
    }

    #[test]
    fn zone_bounds_are_parent_plus_1_to_parent_plus_zone_minus_1_clipped_to_the_fight() {
        assert_eq!(zone_at_100().sec_range(600.0), range(101.0, 119.0));
        let (parent, parent_type) = parent_at(590.0);
        let zone = child_zone(&parent, &parent_type, &child_type(), &open_to(610.0));
        assert_eq!(zone.sec_range(600.0), range(591.0, 600.0));
    }

    #[test]
    fn an_ordinary_child_uses_its_own_execution_zone_when_it_has_one() {
        let (parent, parent_type) = parent_at(100.0);
        let child = MitigationType {
            execution_zone_seconds: Some(30.0),
            ..child_type()
        };
        let zone = child_zone(&parent, &parent_type, &child, &open_to(120.0));
        assert_eq!(zone.sec_range(600.0), range(101.0, 129.0));
        assert!(zone.contains(129.0) && !zone.contains(129.5) && !zone.contains(100.5));
    }

    #[test]
    fn the_parent_s_early_end_closes_an_ordinary_child_s_zone() {
        let (parent, parent_type) = parent_at(100.0);
        let zone = child_zone(&parent, &parent_type, &child_type(), &ended_early_at(108.0));
        // The end itself is outside: 107 is the last whole second.
        assert!(zone.contains(107.5) && !zone.contains(108.0));
        assert_eq!(zone.sec_range(600.0), range(101.0, 107.0));
        // A fractional early end keeps the whole second before it.
        let zone = child_zone(&parent, &parent_type, &child_type(), &ended_early_at(108.5));
        assert_eq!(zone.sec_range(600.0), range(101.0, 108.0));
        // An early end past the execution zone changes nothing.
        let late = ParentWindow {
            end: 119.5,
            end_inclusive: false,
            early_end: Some(119.5),
        };
        assert_eq!(
            child_zone(&parent, &parent_type, &child_type(), &late),
            zone_at_100()
        );
    }

    #[test]
    fn a_follow_up_may_sit_on_the_last_second_of_its_parent_s_window() {
        let (parent, parent_type) = parent_at(100.0);
        let zone = child_zone(&parent, &parent_type, &follow_up_type(), &open_to(120.0));
        assert_eq!(zone.sec_range(600.0), range(101.0, 120.0));
        assert!(zone.contains(120.0) && !zone.contains(120.5) && !zone.contains(100.0));
    }

    #[test]
    fn a_follow_up_s_zone_follows_an_extended_and_an_early_ended_window() {
        let (parent, parent_type) = parent_at(100.0);
        let follow_up = follow_up_type();
        // Extended to 135: the whole extension is open, its end included.
        let zone = child_zone(&parent, &parent_type, &follow_up, &open_to(135.0));
        assert_eq!(zone.sec_range(600.0), range(101.0, 135.0));
        // Ended early at 108: the end itself is outside.
        let zone = child_zone(&parent, &parent_type, &follow_up, &ended_early_at(108.0));
        assert_eq!(zone.sec_range(600.0), range(101.0, 107.0));
        assert!(!zone.contains(108.0));
        // A follow-up ignores the execution zone an ordinary child would have.
        let with_zone = MitigationType {
            execution_zone_seconds: Some(5.0),
            ..follow_up_type()
        };
        let zone = child_zone(&parent, &parent_type, &with_zone, &open_to(120.0));
        assert_eq!(zone.sec_range(600.0), range(101.0, 120.0));
    }

    #[test]
    fn the_parent_window_for_a_child_leaves_follow_up_cuts_out() {
        use crate::domain::cast_resolution::resolve_casts;
        use std::collections::HashSet;

        let parent_type = MitigationType {
            id: "synth.parent".into(),
            duration_seconds: 20.0,
            ..mit_type()
        };
        let follow_up = MitigationType {
            id: "synth.follow_up".into(),
            gated_by: Some("synth.parent".into()),
            ..follow_up_type()
        };
        let types = [parent_type.clone(), follow_up];
        let lookup = |id: &str| types.iter().find(|t| t.id == id);
        let parent = mit_with("p", 100.0, |m| m.type_id = "synth.parent".into());
        let child = mit_with("c", 106.0, |m| {
            m.type_id = "synth.follow_up".into();
            m.parent_instance_id = Some("p".into());
        });
        let roster = crate::domain::test_support::standard_roster();
        let resolve = |parent: &MitigationInstance| {
            resolve_casts(
                &[parent.clone(), child.clone()],
                &lookup,
                &roster,
                &HashSet::new(),
            )
        };

        // The follow-up ended the parent at 106, but may still be dragged to 120.
        let resolution = resolve(&parent);
        assert_eq!(resolution.get("p").map(|r| r.window_end), Some(106.0));
        assert_eq!(
            parent_window_for_child(&parent, &parent_type, resolution.get("p")),
            open_to(120.0)
        );
        // With an early end at 110 that is as far as it goes.
        let early = mit_with("p", 100.0, |m| {
            m.type_id = "synth.parent".into();
            m.end_after_seconds = Some(10.0);
        });
        let resolution = resolve(&early);
        assert_eq!(
            parent_window_for_child(&early, &parent_type, resolution.get("p")),
            ended_early_at(110.0)
        );
        // An unresolved parent has its natural window.
        assert_eq!(
            parent_window_for_child(&parent, &parent_type, None),
            open_to(120.0)
        );
    }

    #[test]
    fn multi_charge_siblings_tighten_the_range_by_the_gcd_floor_gap() {
        let this = mit_with("c2", 110.0, |m| m.type_id = "synth.child".into());
        let before = mit_with("c1", 105.0, |m| m.type_id = "synth.child".into());
        let ct = child_type();
        let siblings = [before, this.clone()];
        assert_eq!(
            child_drag_range(&ChildDragRangeArgs {
                child: &this,
                child_type: &ct,
                zone: zone_at_100(),
                fight_duration_sec: 600.0,
                siblings: &siblings,
            }),
            range(105.0 + GATED_CHILD_MIN_GAP_SECONDS, 119.0)
        );
    }

    #[test]
    fn single_charge_children_ignore_siblings_entirely() {
        let single = MitigationType {
            max_charges: 1,
            ..child_type()
        };
        let this = mit_with("c2", 110.0, |m| m.type_id = "synth.child".into());
        let other = mit_with("c1", 109.0, |m| m.type_id = "synth.child".into());
        let siblings = [other, this.clone()];
        assert_eq!(
            child_drag_range(&ChildDragRangeArgs {
                child: &this,
                child_type: &single,
                zone: zone_at_100(),
                fight_duration_sec: 600.0,
                siblings: &siblings,
            }),
            range(101.0, 119.0)
        );
    }

    #[test]
    fn other_child_types_never_constrain_the_gap() {
        let this = mit_with("c2", 110.0, |m| m.type_id = "synth.child".into());
        let other_type = mit_with("x1", 109.0, |m| m.type_id = "synth.other".into());
        let ct = child_type();
        let siblings = [other_type, this.clone()];
        assert_eq!(
            child_drag_range(&ChildDragRangeArgs {
                child: &this,
                child_type: &ct,
                zone: zone_at_100(),
                fight_duration_sec: 600.0,
                siblings: &siblings,
            }),
            range(101.0, 119.0)
        );
    }

    // ─── real-library partners through the public API ────────────

    #[test]
    fn real_library_shared_recast_partner_blocks_the_sub_lane() {
        let Some(bw) = get_mit_by_id("war.bloodwhetting") else {
            panic!("library has war.bloodwhetting");
        };
        let Some(nf) = get_mit_by_id("war.nascent_flash") else {
            panic!("library has war.nascent_flash");
        };
        let partners = get_shared_recast_partners(bw);
        assert_eq!(partners.len(), 1);
        let cast_nf = MitigationInstance {
            id: "nf1".into(),
            type_id: nf.id.clone(),
            player_slot_id: "s1".into(),
            effect_time: 100.0,
            ..Default::default()
        };
        let all = [cast_nf];
        let p = resolve_sub_lane_placement(&SubLanePlacementArgs {
            mit_type: bw,
            slot_id: "s1",
            lane_instances: &[],
            partner_types: &partners,
            all_mits: &all,
            lookup_mit_type: &|id| get_mit_by_id(id),
            mit_states: &no_states(),
        });
        // Nascent Flash's 25s recast blocks Bloodwhetting from 100 to 125.
        assert_eq!(p.partner_windows, vec![bi(100.0, 125.0)]);
        assert_eq!(first_legal_row(&p, 110.0), None);
        assert_eq!(first_legal_row(&p, 125.0), Some(0));
    }
}
