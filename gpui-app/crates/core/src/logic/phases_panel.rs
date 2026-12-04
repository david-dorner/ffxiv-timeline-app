//! Pure rules of the phases panel: the row pill, the delete button's title and
//! whether it is enabled. The panel view lives in the app crate.

/// The `P{ordinal}` pill (`ordinal` is 1-based).
pub fn pill_text(ordinal: usize) -> String {
    format!("P{ordinal}")
}

/// The delete button's tooltip.
pub fn delete_title(is_first: bool) -> &'static str {
    if is_first {
        "Phase 1 cannot be deleted directly"
    } else {
        "Delete this phase"
    }
}

/// The first phase can only go away with the others (deleting
/// the second one collapses the panel to its empty state).
pub fn delete_enabled(is_first: bool) -> bool {
    !is_first
}

/// Name commit: a draft equal to the current name commits nothing.
pub fn name_commit(draft: &str, current: &str) -> Option<String> {
    (draft != current).then(|| draft.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pills_are_one_based() {
        assert_eq!(pill_text(1), "P1");
        assert_eq!(pill_text(12), "P12");
    }

    #[test]
    fn only_the_first_phase_is_protected() {
        assert!(!delete_enabled(true));
        assert!(delete_enabled(false));
        assert_eq!(delete_title(true), "Phase 1 cannot be deleted directly");
        assert_eq!(delete_title(false), "Delete this phase");
    }

    #[test]
    fn an_unchanged_name_commits_nothing() {
        assert_eq!(name_commit("Adds", "Adds"), None);
        assert_eq!(name_commit("Adds ", "Adds"), Some("Adds ".to_string()));
        assert_eq!(name_commit("", "Adds"), Some(String::new()));
    }
}
