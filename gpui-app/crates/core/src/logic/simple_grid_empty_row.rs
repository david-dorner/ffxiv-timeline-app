//! A Simple-view hit row is
//! "mitigation-free" when it renders no chip in any displayed slot -- WYSIWYG,
//! matching what the Image Share captures. A Home chip always counts as presence; a
//! Coverage marker counts only while the markers toggle is shown (with markers hidden
//! the row renders blank, carries nothing in the image, and so is auto-hidden).
//! Defining presence by active windows alone would make the toggle a near-no-op:
//! they blanket real fights, so almost every chip-less row would count as
//! "covered" and be kept. Drives the mitigation-free row marker that the
//! Image Share auto-hide filter reads.

/// The only chip property the check reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChipPresence {
    pub is_home: bool,
}

/// `chips_per_slot[i]` is `None` when slot i has no chips at this row; a chip array
/// may carry `None` holes (densified gaps).
pub fn is_row_mitigation_free(
    chips_per_slot: &[Option<Vec<Option<ChipPresence>>>],
    coverage_markers_shown: bool,
) -> bool {
    chips_per_slot.iter().all(|chips| match chips {
        None => true,
        Some(chips) => chips
            .iter()
            .all(|c| !matches!(c, Some(c) if c.is_home || coverage_markers_shown)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Option<ChipPresence> = Some(ChipPresence { is_home: true });
    const MARKER: Option<ChipPresence> = Some(ChipPresence { is_home: false });

    #[test]
    fn is_true_when_no_displayed_slot_has_chips_at_this_row_all_absent() {
        assert!(is_row_mitigation_free(&[None, None], true));
    }

    #[test]
    fn is_true_when_every_slots_chip_array_is_all_null_densified_holes() {
        assert!(is_row_mitigation_free(
            &[Some(vec![None, None]), None, Some(vec![None])],
            true
        ));
    }

    #[test]
    fn is_false_when_any_slot_has_a_home_chip_regardless_of_the_markers_toggle() {
        let slots = [None, Some(vec![None, HOME])];
        assert!(!is_row_mitigation_free(&slots, true));
        assert!(!is_row_mitigation_free(&slots, false));
    }

    #[test]
    fn counts_a_marker_only_chip_as_present_while_markers_are_shown() {
        assert!(!is_row_mitigation_free(&[Some(vec![MARKER])], true));
    }

    #[test]
    fn treats_a_marker_only_row_as_empty_when_markers_are_hidden_renders_blank() {
        assert!(is_row_mitigation_free(&[Some(vec![MARKER])], false));
    }

    #[test]
    fn is_true_for_zero_displayed_slots() {
        assert!(is_row_mitigation_free(&[], true));
    }
}
