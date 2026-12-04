//! Pixel snapping for stacks whose exact heights are fractional.
//!
//! An exact layout uses fractions (a row of 29.59px, a gap of 4px) and only rounds where
//! it paints, so a long stack ends where the sum of the exact heights says.
//! GPUI rounds every authored length first (29.59px becomes 30px), so each row of the same
//! stack drifts by a fraction and a column of fourteen rows ends several pixels late.
//! [`snap_stack`] hands out whole-pixel heights and gaps whose running edges follow the
//! exact positions instead.

/// One item of a snapped stack.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snapped {
    /// Space above the item (zero for the first one), in whole pixels.
    pub gap_before: f32,
    /// Height of the item, in whole pixels.
    pub height: f32,
}

/// Snaps a vertical stack of items with the exact `heights` separated by `gap`: every
/// item's top and bottom edge is rounded where it falls in the exact layout, and the gaps
/// and heights are the differences of the rounded edges.
pub fn snap_stack(heights: &[f32], gap: f32) -> Vec<Snapped> {
    let mut out = Vec::with_capacity(heights.len());
    let mut top = 0.0_f32;
    let mut prev_bottom = 0.0_f32;
    for (i, height) in heights.iter().enumerate() {
        if i > 0 {
            top += gap;
        }
        let (snapped_top, snapped_bottom) = (top.round(), (top + height).round());
        out.push(Snapped {
            gap_before: snapped_top - prev_bottom,
            height: snapped_bottom - snapped_top,
        });
        prev_bottom = snapped_bottom;
        top += height;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_follow_the_exact_positions() {
        // Fourteen rows of 29.6 with a 4px gap end at 14 * 29.6 + 13 * 4 = 466.4.
        let rows = snap_stack(&[29.6; 14], 4.0);
        let end: f32 = rows.iter().map(|r| r.gap_before + r.height).sum();
        assert_eq!(end, 466.0);
        // Rounding every row to 30 would end at 14 * 30 + 13 * 4 = 472.
        assert!(rows.iter().all(|r| (29.0..=30.0).contains(&r.height)));
        assert!(rows
            .iter()
            .skip(1)
            .all(|r| (3.0..=5.0).contains(&r.gap_before)));
    }

    #[test]
    fn first_item_has_no_gap() {
        let rows = snap_stack(&[10.0, 10.0], 2.0);
        assert_eq!(rows[0].gap_before, 0.0);
        assert_eq!(rows[1].gap_before, 2.0);
    }
}
