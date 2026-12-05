//! Legal re-anchor targets for a gated
//! child in the Simple Timeline View, and the co-located stack recompute after a
//! re-anchor/removal.
//!
//! When a child chip is selected, the grid offers to move it onto a boss-hit row;
//! [`legal_child_anchor_rows`] computes which rows are valid. The zone bounds (+1s
//! from the parent's cast, -1s from the zone end, never past the timeline edge; a
//! follow-up up to the end of its parent's window) and
//! the 2s GCD-floor sibling gap come from the shared Placement module
//! (`domain::placement`): the same rules the canvas drag clamp uses, so the two
//! can't drift.
//!
//! Pure scalar module. Only the child's current Home row is excluded: every other
//! legal hit is a re-anchor target, including ones the child currently covers (the
//! view turns those rows' Coverage markers into slots).
//!
//! Two kinds of legal row:
//!   - Activation row: a hit inside the zone `[zone_min, zone_max]`. The child is
//!     placed at the hit itself (`effect_time == hit time`).
//!   - Coverage-only row: a hit just past the zone end (`zone_max < hit <= zone_max
//!     plus duration_sec`) that the child's active window can still reach. The child is
//!     placed inside the zone at `hit - duration_sec` (clamped into the zone), so the
//!     clicked hit lands at the TAIL of the active window. Offered only when no other
//!     hit falls between the placed time and the clicked hit, so the clicked hit is
//!     the child's First covered hit (its solid Home chip).
//!
//! Each legal row carries the `effect_time` the caller should write to the child's
//! `effect_time` when that row is clicked.

use crate::domain::placement::{ChildZone, GATED_CHILD_MIN_GAP_SECONDS};

#[derive(Clone, Debug, PartialEq)]
pub struct ChildAnchorParams {
    /// Where the child may be cast (`domain::placement::child_zone`).
    pub zone: ChildZone,
    /// Child's active window length (`duration_seconds`): reaches coverage-only rows.
    pub duration_sec: f64,
    /// Fight length, in seconds; placement never lands past it. `f64::INFINITY` if
    /// unset.
    pub fight_duration_sec: f64,
    /// effect_time of every OTHER charge of the same child (gap exclusion).
    pub sibling_effect_times: Vec<f64>,
    /// The child's current Home row index: excluded (it stays the solid selected
    /// chip). `None` when the child covers no hit. Every other legal hit is a target.
    pub home_hit_index: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnchorRow {
    pub hit_index: usize,
    pub effect_time: f64,
}

/// Returns the legal re-anchor targets, ascending by `hit_index`. Each carries the
/// effect_time to write to the child's `effect_time` when that row is clicked.
/// `hit_times` is ascending in display order (the caller sorts).
pub fn legal_child_anchor_rows(hit_times: &[f64], params: &ChildAnchorParams) -> Vec<AnchorRow> {
    let zone = params.zone.sec_range(params.fight_duration_sec);
    let (zone_min, zone_max) = (zone.min_sec, zone.max_sec);
    let sibling_too_close = |t: f64| {
        params
            .sibling_effect_times
            .iter()
            .any(|s| (t - s).abs() < GATED_CHILD_MIN_GAP_SECONDS)
    };
    let mut rows: Vec<AnchorRow> = Vec::new();
    for (i, &h) in hit_times.iter().enumerate() {
        if Some(i) == params.home_hit_index {
            continue;
        }
        if params.zone.contains(h) && h <= params.fight_duration_sec {
            // Activation row: placed at the hit itself.
            if sibling_too_close(h) {
                continue;
            }
            rows.push(AnchorRow {
                hit_index: i,
                effect_time: h,
            });
        } else if h > zone_max && h <= zone_max + params.duration_sec {
            // Coverage-only row: placed inside the zone so the hit lands at the tail
            // of the active window.
            let ef = zone_max.min(zone_min.max(h - params.duration_sec));
            // Clear gate: the clicked hit must be the child's First covered hit, so no
            // hit may fall between the placed time and it.
            if hit_times.iter().any(|&t| t >= ef && t < h) {
                continue;
            }
            if sibling_too_close(ef) {
                continue;
            }
            rows.push(AnchorRow {
                hit_index: i,
                effect_time: ef,
            });
        }
    }
    rows
}

/// One post-operation charge / one written update.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectTimeEntry {
    pub id: String,
    pub effect_time: f64,
}

/// The store's `apply_gated_restack` input type has the same two fields.
impl From<EffectTimeEntry> for crate::state::timeline_store::GatedRestackUpdate {
    fn from(e: EffectTimeEntry) -> Self {
        Self {
            id: e.id,
            effect_time: e.effect_time,
        }
    }
}

/// Recompute a gated child's co-located stack after a Simple-view re-anchor or
/// removal. The parent's Home hit T is the stable anchor: charges at or before it
/// (`effect_time <= T`) are "co-located" -- they ride the parent's row -- while
/// charges past it sit "away" on their own hit. The -2s-per-co-located-charge shift
/// is re-derived from how many charges remain co-located, so the parent slides up as
/// charges leave the stack and back down as they return (e.g. SCH Summon Seraph
/// rides T-4 with two Consolations and bumps to T-2 when one leaves). The parent
/// lands at `T - 2 * (co-located count)`; the co-located charges fill the tight 2s
/// stack ending exactly on T; away charges keep their time.
///
/// `charges` is the POST-operation set of this child type under the parent: the
/// moved charge carries its new effect_time; a removed charge is simply absent.
/// Returns the effect_time each affected instance should be written to, parent
/// included. This is the Simple-view-only inverse of the store's parent->child
/// gluing; the canvas never calls it.
pub fn restack_gated_children(
    parent_id: &str,
    parent_home_time: f64,
    charges: &[EffectTimeEntry],
) -> Vec<EffectTimeEntry> {
    let away = charges.iter().filter(|c| c.effect_time > parent_home_time);
    let mut co_located: Vec<&EffectTimeEntry> = charges
        .iter()
        .filter(|c| c.effect_time <= parent_home_time)
        .collect();
    co_located.sort_by(|a, b| a.effect_time.total_cmp(&b.effect_time));
    let parent_effect_time = parent_home_time - 2.0 * co_located.len() as f64;
    let mut updates = vec![EffectTimeEntry {
        id: parent_id.to_string(),
        effect_time: parent_effect_time,
    }];
    for (i, c) in co_located.iter().enumerate() {
        updates.push(EffectTimeEntry {
            id: c.id.clone(),
            effect_time: parent_effect_time + 2.0 * (i as f64 + 1.0),
        });
    }
    for c in away {
        updates.push(c.clone());
    }
    updates
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The zone of an ordinary child: parent + 1 to parent + execution zone - 1.
    fn zone(parent_effect_time: f64, exec_zone_seconds: f64) -> ChildZone {
        ChildZone {
            min_sec: parent_effect_time + 1.0,
            max_sec: parent_effect_time + exec_zone_seconds - 1.0,
            max_inclusive: true,
        }
    }

    fn params() -> ChildAnchorParams {
        ChildAnchorParams {
            zone: zone(100.0, 30.0),
            duration_sec: 0.0,
            fight_duration_sec: f64::INFINITY,
            sibling_effect_times: vec![],
            home_hit_index: None,
        }
    }

    fn row(hit_index: usize, effect_time: f64) -> AnchorRow {
        AnchorRow {
            hit_index,
            effect_time,
        }
    }

    #[test]
    fn activation_rows_hits_inside_the_zone_clamped_1s_at_the_start_and_1s_at_the_end() {
        // Zone [101, 129]. Hits at 100 (before) and 130 (after) are excluded. Each
        // activation row is placed at the hit itself.
        let rows = legal_child_anchor_rows(&[100.0, 105.0, 120.0, 129.0, 130.0], &params());
        assert_eq!(rows, vec![row(1, 105.0), row(2, 120.0), row(3, 129.0)]);
    }

    #[test]
    fn excludes_only_the_current_home_row_covered_later_rows_stay_re_anchor_targets() {
        // Home at index 0; the child also covers index 1, but it's still a target.
        let rows = legal_child_anchor_rows(
            &[105.0, 110.0, 120.0],
            &ChildAnchorParams {
                home_hit_index: Some(0),
                ..params()
            },
        );
        assert_eq!(rows, vec![row(1, 110.0), row(2, 120.0)]);
    }

    #[test]
    fn excludes_rows_within_the_2s_gap_of_a_sibling_charge() {
        // Sibling at 110 blocks hits within [108.001, 111.999]; 108 and 112 are clear.
        let rows = legal_child_anchor_rows(
            &[108.0, 110.0, 111.0, 112.0],
            &ChildAnchorParams {
                sibling_effect_times: vec![110.0],
                ..params()
            },
        );
        assert_eq!(rows, vec![row(0, 108.0), row(3, 112.0)]);
    }

    #[test]
    fn never_lands_past_the_fight_duration() {
        let rows = legal_child_anchor_rows(
            &[105.0, 115.0, 125.0],
            &ChildAnchorParams {
                fight_duration_sec: 116.0,
                ..params()
            },
        );
        assert_eq!(rows, vec![row(0, 105.0), row(1, 115.0)]);
    }

    #[test]
    fn zero_duration_child_has_no_coverage_only_rows_past_the_zone() {
        // Zone [101, 109]; 102, 108 are activation rows. 110 falls past the -1s end
        // clamp and the (109, 109] coverage range is empty, so it's not offered.
        let rows = legal_child_anchor_rows(
            &[102.0, 108.0, 110.0],
            &ChildAnchorParams {
                zone: zone(100.0, 10.0),
                ..params()
            },
        );
        assert_eq!(rows, vec![row(0, 102.0), row(1, 108.0)]);
    }

    #[test]
    fn coverage_only_row_a_hit_past_the_zone_is_placed_at_hit_minus_duration_sec() {
        // Sun Sign scenario: parent at 28, execution zone 30 -> activation zone
        // [29, 57]; active window 15s reaches the coverage range (57, 72]. Clicking
        // the t=61 hit places the child at 61 - 15 = 46 so the hit lands at the tail
        // of the active window [46, 61].
        let rows = legal_child_anchor_rows(
            &[30.0, 61.0],
            &ChildAnchorParams {
                zone: zone(28.0, 30.0),
                duration_sec: 15.0,
                ..params()
            },
        );
        assert_eq!(rows, vec![row(0, 30.0), row(1, 46.0)]);
    }

    #[test]
    fn coverage_only_row_is_withheld_when_an_intermediate_hit_would_steal_the_home_cell() {
        // Same zone, but a hit at 55 sits inside [46, 61). Placing at 46 would make
        // 55 the First covered hit, not the clicked 61, so the coverage-only row is
        // not offered (55 itself is an ordinary activation row instead).
        let rows = legal_child_anchor_rows(
            &[30.0, 55.0, 61.0],
            &ChildAnchorParams {
                zone: zone(28.0, 30.0),
                duration_sec: 15.0,
                ..params()
            },
        );
        assert_eq!(rows, vec![row(0, 30.0), row(1, 55.0)]);
    }

    #[test]
    fn coverage_only_placement_clamps_into_the_zone_when_duration_sec_exceeds_it() {
        // Zone [101, 109]; active window 30s. The t=110 hit would map to 110 - 30 =
        // 80, before the zone start, so it clamps up to zone_min (101): still
        // covering 110 since [101, 131] reaches it.
        let rows = legal_child_anchor_rows(
            &[110.0],
            &ChildAnchorParams {
                zone: zone(100.0, 10.0),
                duration_sec: 30.0,
                ..params()
            },
        );
        assert_eq!(rows, vec![row(0, 101.0)]);
    }

    // ─── restack_gated_children ─────────────────────────────────────────────

    fn e(id: &str, t: f64) -> EffectTimeEntry {
        EffectTimeEntry {
            id: id.to_string(),
            effect_time: t,
        }
    }

    // Anchor T = 100 throughout (the parent's Home hit).
    #[test]
    fn single_charge_co_located_to_away_parent_un_shifts_to_its_natural_t() {
        assert_eq!(
            restack_gated_children("p", 100.0, &[e("c", 130.0)]),
            vec![e("p", 100.0), e("c", 130.0)]
        );
    }

    #[test]
    fn single_charge_away_to_home_parent_re_applies_the_2s_shift() {
        assert_eq!(
            restack_gated_children("p", 100.0, &[e("c", 100.0)]),
            vec![e("p", 98.0), e("c", 100.0)]
        );
    }

    #[test]
    fn two_charges_both_co_located_parent_rides_t_minus_4_charges_stack_to_t() {
        assert_eq!(
            restack_gated_children("p", 100.0, &[e("c1", 98.0), e("c2", 100.0)]),
            vec![e("p", 96.0), e("c1", 98.0), e("c2", 100.0)]
        );
    }

    #[test]
    fn removing_consolation_1_bumps_seraph_up_to_t_minus_2_the_survivor_holds_t() {
        assert_eq!(
            restack_gated_children("p", 100.0, &[e("c2", 100.0)]),
            vec![e("p", 98.0), e("c2", 100.0)]
        );
    }

    #[test]
    fn removing_consolation_2_bumps_both_seraph_and_the_survivor_up_a_slot() {
        // Survivor was at T-2 (98); the stack re-tightens so it lands on T (100).
        assert_eq!(
            restack_gated_children("p", 100.0, &[e("c1", 98.0)]),
            vec![e("p", 98.0), e("c1", 100.0)]
        );
    }

    #[test]
    fn two_charges_one_moved_away_shift_halves_and_the_survivor_re_tightens_to_t() {
        assert_eq!(
            restack_gated_children("p", 100.0, &[e("c1", 98.0), e("c2", 130.0)]),
            vec![e("p", 98.0), e("c1", 100.0), e("c2", 130.0)]
        );
    }

    #[test]
    fn all_charges_away_parent_sits_at_its_natural_t_no_shift() {
        assert_eq!(
            restack_gated_children("p", 100.0, &[e("c1", 120.0), e("c2", 130.0)]),
            vec![e("p", 100.0), e("c1", 120.0), e("c2", 130.0)]
        );
    }
}
