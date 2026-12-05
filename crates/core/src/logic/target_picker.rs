//! Pure rules of the target picker: the slot label, the header text, the slot
//! tooltip and the click-to-toggle selection rules. The view (popover chrome, grid,
//! Esc / click-outside dismissal) lives in the app crate.

use crate::domain::types::{JobOrUnset, PlayerSlot};

/// The slot's `name_label`, else "Unset" for an unset slot, else its job.
pub fn slot_label(slot: &PlayerSlot) -> String {
    match &slot.name_label {
        Some(label) => label.clone(),
        None => match slot.job {
            JobOrUnset::Unset => "Unset".to_string(),
            JobOrUnset::Job(job) => job.as_str().to_string(),
        },
    }
}

/// The header caption: `Pick target` for a single pick, `Pick targets (X/N)` when the
/// minimum equals the maximum, `Pick targets (X selected)` otherwise.
pub fn header_text(max_selections: usize, min_selections: usize, selected: usize) -> String {
    if max_selections == 1 {
        "Pick target".to_string()
    } else if min_selections == max_selections {
        format!("Pick targets ({selected}/{max_selections})")
    } else {
        format!("Pick targets ({selected} selected)")
    }
}

/// The header caption of the picker in its slot-limit form (the inspector's "Applies to").
pub fn limit_header_text(selected: usize, total: usize) -> String {
    format!("Applies to ({selected} of {total})")
}

/// The tooltip of a slot button (`Slot 3 · WHM`, with the caster suffix when excluded).
pub fn slot_title(index: usize, label: &str, excluded: bool) -> String {
    if excluded {
        format!("Slot {} · {} (caster — not targetable)", index + 1, label)
    } else {
        format!("Slot {} · {}", index + 1, label)
    }
}

/// The result of a slot click. `Some(ids)` is the new selection; `None` means
/// the click does nothing (an excluded slot, or a multi-pick already at its cap: the
/// user must deselect first).
pub fn toggle_selection(
    selected: &[String],
    slot_id: &str,
    max_selections: usize,
    excluded: &[String],
) -> Option<Vec<String>> {
    if excluded.iter().any(|id| id == slot_id) {
        return None;
    }
    if selected.iter().any(|id| id == slot_id) {
        return Some(
            selected
                .iter()
                .filter(|id| *id != slot_id)
                .cloned()
                .collect(),
        );
    }
    if max_selections == 1 {
        return Some(vec![slot_id.to_string()]);
    }
    if selected.len() < max_selections {
        let mut next = selected.to_vec();
        next.push(slot_id.to_string());
        return Some(next);
    }
    None
}

/// [`toggle_selection`] that never leaves fewer than `min` slots selected: clicking the
/// last `min` selected slots does nothing.
pub fn toggle_selection_keeping(
    selected: &[String],
    slot_id: &str,
    max_selections: usize,
    excluded: &[String],
    min: usize,
) -> Option<Vec<String>> {
    let next = toggle_selection(selected, slot_id, max_selections, excluded)?;
    if next.len() < selected.len() && next.len() < min {
        return None;
    }
    Some(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::Job;

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn slot(job: JobOrUnset, label: Option<&str>) -> PlayerSlot {
        PlayerSlot {
            id: "s".into(),
            job,
            name_label: label.map(str::to_string),
            hp: None,
            hp_manual: None,
            mind: None,
            mind_manual: None,
            strength: None,
            strength_manual: None,
            first_draw: None,
        }
    }

    #[test]
    fn label_prefers_the_name_then_the_job_then_unset() {
        assert_eq!(
            slot_label(&slot(JobOrUnset::Job(Job::WHM), Some("H1"))),
            "H1"
        );
        assert_eq!(slot_label(&slot(JobOrUnset::Job(Job::WHM), None)), "WHM");
        assert_eq!(slot_label(&slot(JobOrUnset::Unset, None)), "Unset");
        assert_eq!(slot_label(&slot(JobOrUnset::Unset, Some("Bob"))), "Bob");
    }

    #[test]
    fn header_reads_x_of_n_only_for_fixed_cardinality() {
        assert_eq!(header_text(1, 1, 0), "Pick target");
        assert_eq!(header_text(1, 0, 1), "Pick target");
        assert_eq!(header_text(8, 8, 3), "Pick targets (3/8)");
        assert_eq!(header_text(8, 1, 3), "Pick targets (3 selected)");
    }

    #[test]
    fn slot_title_numbers_from_one_and_marks_the_caster() {
        assert_eq!(slot_title(2, "WHM", false), "Slot 3 · WHM");
        assert_eq!(
            slot_title(0, "MT", true),
            "Slot 1 · MT (caster — not targetable)"
        );
    }

    #[test]
    fn excluded_slots_never_toggle() {
        assert_eq!(toggle_selection(&[], "a", 1, &ids(&["a"])), None);
        assert_eq!(toggle_selection(&ids(&["a"]), "a", 8, &ids(&["a"])), None);
    }

    #[test]
    fn clicking_a_selected_slot_deselects_it() {
        assert_eq!(
            toggle_selection(&ids(&["a", "b"]), "a", 8, &[]),
            Some(ids(&["b"]))
        );
        assert_eq!(toggle_selection(&ids(&["a"]), "a", 1, &[]), Some(vec![]));
    }

    #[test]
    fn a_single_pick_replaces_the_selection() {
        assert_eq!(
            toggle_selection(&ids(&["a"]), "b", 1, &[]),
            Some(ids(&["b"]))
        );
        assert_eq!(toggle_selection(&[], "b", 1, &[]), Some(ids(&["b"])));
    }

    #[test]
    fn a_multi_pick_appends_until_the_cap() {
        assert_eq!(
            toggle_selection(&ids(&["a"]), "b", 8, &[]),
            Some(ids(&["a", "b"]))
        );
        let full = ids(&["1", "2", "3", "4", "5", "6", "7", "8"]);
        assert_eq!(toggle_selection(&full, "9", 8, &[]), None);
        assert_eq!(toggle_selection(&ids(&["a", "b"]), "c", 2, &[]), None);
    }

    #[test]
    fn the_limit_header_counts_against_all_slots() {
        assert_eq!(limit_header_text(3, 8), "Applies to (3 of 8)");
        assert_eq!(limit_header_text(8, 8), "Applies to (8 of 8)");
    }

    #[test]
    fn the_last_selected_slot_cannot_be_unchecked_when_one_must_stay() {
        assert_eq!(
            toggle_selection_keeping(&ids(&["a", "b"]), "a", 8, &[], 1),
            Some(ids(&["b"]))
        );
        assert_eq!(toggle_selection_keeping(&ids(&["b"]), "b", 8, &[], 1), None);
        // Adding is never held back, and a pick below the minimum that was already
        // below it can still grow.
        assert_eq!(
            toggle_selection_keeping(&ids(&["b"]), "c", 8, &[], 1),
            Some(ids(&["b", "c"]))
        );
        assert_eq!(
            toggle_selection_keeping(&ids(&["a", "b", "c"]), "a", 8, &[], 3),
            None
        );
        // An excluded slot still never toggles.
        assert_eq!(
            toggle_selection_keeping(&ids(&["a", "b"]), "a", 8, &ids(&["a"]), 1),
            None
        );
    }
}
