//! Greedy row-packing for the boss-label strip.
//!
//! Walk instances in time order; place each label in the lowest existing row whose
//! rightmost neighbor doesn't horizontally collide with the new label. If no row
//! fits, push a new row on top. Row 0 is the bottom row.

use std::collections::HashMap;

use super::number_format::locale_compare;
use super::timeline_constants::{estimate_label_width, LABEL_HORIZONTAL_GAP};

#[derive(Clone, Debug, PartialEq)]
pub struct PackInput {
    pub id: String,
    pub effect_time: f64,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackResult {
    pub row_by_instance_id: HashMap<String, usize>,
    pub row_count: usize,
}

/// Keep a label fully inside the lane: a centered label near t=0 or t=end would
/// otherwise hang past the lane edge. The pin still anchors at the natural center;
/// only the label's render position shifts. Returns the natural center unchanged
/// when `lane_width_px` is `None`, so callers that don't care about lane bounds (and
/// tests) keep the unclamped behavior.
pub fn clamp_label_center(natural_center: f64, width: f64, lane_width_px: Option<f64>) -> f64 {
    let Some(lane) = lane_width_px else {
        return natural_center;
    };
    let half = width / 2.0;
    if lane < width {
        return lane / 2.0;
    }
    half.max((lane - half).min(natural_center))
}

pub fn pack_label_rows(
    items: &[PackInput],
    px_per_sec: f64,
    lane_width_px: Option<f64>,
) -> PackResult {
    let mut sorted: Vec<&PackInput> = items.iter().collect();
    sorted.sort_by(|a, b| {
        if a.effect_time == b.effect_time {
            locale_compare(&a.id, &b.id)
        } else {
            // `total_cmp` is only reached for NaN, which gets a deterministic
            // order (a NaN time has no meaningful position anyway).
            a.effect_time
                .partial_cmp(&b.effect_time)
                .unwrap_or_else(|| a.effect_time.total_cmp(&b.effect_time))
        }
    });

    // row_right_edges[i] is the right-edge px of the rightmost label placed in row i
    // so far.
    let mut row_right_edges: Vec<f64> = Vec::new();
    let mut row_by_instance_id: HashMap<String, usize> = HashMap::new();

    for item in sorted {
        let width = estimate_label_width(&item.name);
        let center = clamp_label_center(item.effect_time * px_per_sec, width, lane_width_px);
        let left = center - width / 2.0;
        let right = center + width / 2.0;

        let chosen = row_right_edges
            .iter()
            .position(|edge| edge + LABEL_HORIZONTAL_GAP <= left);
        let chosen = match chosen {
            Some(i) => {
                row_right_edges[i] = right;
                i
            }
            None => {
                row_right_edges.push(right);
                row_right_edges.len() - 1
            }
        };
        row_by_instance_id.insert(item.id.clone(), chosen);
    }

    PackResult {
        row_by_instance_id,
        row_count: row_right_edges.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::utf16_len;

    fn item(id: &str, t: f64, name: &str) -> PackInput {
        PackInput {
            id: id.to_string(),
            effect_time: t,
            name: name.to_string(),
        }
    }

    fn w1() -> f64 {
        estimate_label_width("X")
    }

    #[test]
    fn returns_an_empty_map_and_0_rows_for_no_instances() {
        let r = pack_label_rows(&[], 10.0, None);
        assert_eq!(r.row_by_instance_id.len(), 0);
        assert_eq!(r.row_count, 0);
    }

    #[test]
    fn places_a_single_label_in_row_0() {
        let r = pack_label_rows(&[item("a", 10.0, "X")], 10.0, None);
        assert_eq!(r.row_by_instance_id.get("a"), Some(&0));
        assert_eq!(r.row_count, 1);
    }

    #[test]
    fn packs_two_far_apart_labels_into_the_same_row() {
        // At 10 px/s with W1~21, t=10 spans ~89.5-110.5 and t=20 spans ~189.5-210.5.
        // 110.5 + gap <= 189.5, so the second fits in row 0.
        let r = pack_label_rows(&[item("a", 10.0, "X"), item("b", 20.0, "X")], 10.0, None);
        assert_eq!(r.row_by_instance_id.get("a"), Some(&0));
        assert_eq!(r.row_by_instance_id.get("b"), Some(&0));
        assert_eq!(r.row_count, 1);
    }

    #[test]
    fn pushes_a_colliding_neighbor_to_a_new_row_2_row_stack() {
        // t=10 and t=11 at 10 px/s overlap -> row 0, row 1.
        let r = pack_label_rows(&[item("a", 10.0, "X"), item("b", 11.0, "X")], 10.0, None);
        assert_eq!(r.row_by_instance_id.get("a"), Some(&0));
        assert_eq!(r.row_by_instance_id.get("b"), Some(&1));
        assert_eq!(r.row_count, 2);
    }

    #[test]
    fn builds_a_3_row_stack_when_three_labels_all_collide() {
        let r = pack_label_rows(
            &[
                item("a", 10.0, "X"),
                item("b", 11.0, "X"),
                item("c", 12.0, "X"),
            ],
            10.0,
            None,
        );
        assert_eq!(r.row_by_instance_id.get("a"), Some(&0));
        assert_eq!(r.row_by_instance_id.get("b"), Some(&1));
        assert_eq!(r.row_by_instance_id.get("c"), Some(&2));
        assert_eq!(r.row_count, 3);
    }

    #[test]
    fn reuses_the_lowest_fitting_row_when_a_later_label_clears_row_0() {
        // a (row 0), b overlaps a (row 1), c far enough that row 0 fits again.
        let r = pack_label_rows(
            &[
                item("a", 10.0, "X"),
                item("b", 11.0, "X"),
                item("c", 30.0, "X"),
            ],
            10.0,
            None,
        );
        assert_eq!(r.row_by_instance_id.get("a"), Some(&0));
        assert_eq!(r.row_by_instance_id.get("b"), Some(&1));
        assert_eq!(r.row_by_instance_id.get("c"), Some(&0));
        assert_eq!(r.row_count, 2);
    }

    #[test]
    fn sorts_by_time_so_input_order_doesnt_change_the_packing() {
        let out1 = pack_label_rows(
            &[
                item("a", 10.0, "X"),
                item("b", 11.0, "X"),
                item("c", 12.0, "X"),
            ],
            10.0,
            None,
        );
        let out2 = pack_label_rows(
            &[
                item("c", 12.0, "X"),
                item("a", 10.0, "X"),
                item("b", 11.0, "X"),
            ],
            10.0,
            None,
        );
        for id in ["a", "b", "c"] {
            assert_eq!(
                out1.row_by_instance_id.get(id),
                out2.row_by_instance_id.get(id)
            );
        }
    }

    #[test]
    fn widens_collisions_for_longer_label_names() {
        // Long names span much wider and force a new row even at large time gaps.
        let long = "A Very Long Boss Ability Name";
        let w = estimate_label_width(long);
        // Centers 5s apart at 10 px/s = 50 px apart; w is wider than 50 + gap, so they collide.
        assert!(w > 50.0 + LABEL_HORIZONTAL_GAP);
        let r = pack_label_rows(&[item("a", 10.0, long), item("b", 15.0, long)], 10.0, None);
        assert_eq!(r.row_by_instance_id.get("a"), Some(&0));
        assert_eq!(r.row_by_instance_id.get("b"), Some(&1));
        assert_eq!(r.row_count, 2);
    }

    #[test]
    fn ignores_zoom_independent_ordering_at_high_zoom_collisions_disappear() {
        // Same instances packed at 1 px/s vs 100 px/s. At 1 px/s the same-time
        // proximity collides; at 100 px/s they're spaced apart and fit in row 0.
        let items = [item("a", 10.0, "X"), item("b", 11.0, "X")];
        assert_eq!(pack_label_rows(&items, 1.0, None).row_count, 2);
        assert_eq!(pack_label_rows(&items, 100.0, None).row_count, 1);
    }

    // ─── width sanity (sized for W1~21 at AVG_CHAR_PX=7) ────────────────────

    #[test]
    fn estimates_a_one_character_label_around_21px() {
        // 1 * 7 + 5 * 2 + 4 = 21
        assert!((w1() - 21.0).abs() < 0.5);
    }

    // ─── emoji names ────────────────────────────────────────────────────────
    // Width estimation is by UTF-16 code-unit count, not grapheme count. Emoji are
    // 2+ code units per visible glyph, so estimate_label_width over-counts for emoji.
    // That's safe: labels never under-pack.

    #[test]
    fn never_reports_a_width_smaller_than_a_plain_ascii_char_for_a_single_emoji() {
        assert!(estimate_label_width("\u{1F525}") >= w1());
    }

    #[test]
    fn packs_two_emoji_labels_without_throwing_or_producing_nan_rows() {
        let r = pack_label_rows(
            &[item("a", 10.0, "\u{1F525}"), item("b", 30.0, "\u{1F4A5}")],
            10.0,
            None,
        );
        assert_eq!(r.row_by_instance_id.get("a"), Some(&0));
        assert_eq!(r.row_by_instance_id.get("b"), Some(&0));
        assert_eq!(r.row_count, 1);
    }

    #[test]
    fn treats_a_zwj_family_emoji_as_a_multi_codepoint_label_safe_over_estimation() {
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}";
        assert_eq!(utf16_len(family), 11);
        assert!(estimate_label_width(family) > w1() * 4.0);
    }

    // ─── additional cases ───────────────────────────────────────────────────

    #[test]
    fn clamp_label_center_keeps_a_label_inside_the_lane() {
        assert_eq!(clamp_label_center(5.0, 20.0, None), 5.0);
        assert_eq!(clamp_label_center(5.0, 20.0, Some(200.0)), 10.0);
        assert_eq!(clamp_label_center(195.0, 20.0, Some(200.0)), 190.0);
        assert_eq!(clamp_label_center(100.0, 20.0, Some(200.0)), 100.0);
        // lane narrower than the label: centered
        assert_eq!(clamp_label_center(100.0, 20.0, Some(10.0)), 5.0);
    }

    #[test]
    fn equal_times_tie_break_by_id() {
        let r = pack_label_rows(&[item("b", 10.0, "X"), item("a", 10.0, "X")], 10.0, None);
        assert_eq!(r.row_by_instance_id.get("a"), Some(&0));
        assert_eq!(r.row_by_instance_id.get("b"), Some(&1));
    }
}
