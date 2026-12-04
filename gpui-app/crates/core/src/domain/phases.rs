//! Pure phase derivations. See CONTEXT.md "Phase" / "Phase ordinal".

use super::types::Phase;

/// Returns the 1-indexed ordinal of the phase whose interval
/// `[phase.start_time, next_phase.start_time)` contains `effect_time`. Returns
/// `None` when the timeline has no user-added phases (UI hides the prefix).
/// Caller guarantees `phases` is sorted ascending by `start_time` per the store
/// invariant; the first phase's `start_time` is structurally 0.
pub fn phase_ordinal_for(effect_time: f64, phases: &[Phase]) -> Option<usize> {
    if phases.is_empty() {
        return None;
    }
    let mut ordinal = 1;
    for (i, phase) in phases.iter().enumerate().skip(1) {
        if effect_time < phase.start_time {
            return Some(ordinal);
        }
        ordinal = i + 1;
    }
    Some(ordinal)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phase(id: &str, start_time: f64, name: &str) -> Phase {
        Phase {
            id: id.to_string(),
            start_time,
            name: name.to_string(),
        }
    }

    fn phases() -> Vec<Phase> {
        vec![
            phase("p1", 0.0, "Phase 1"),
            phase("p2", 100.0, "Adds"),
            phase("p3", 250.0, "Enrage"),
        ]
    }

    #[test]
    fn returns_null_when_no_phases_are_defined() {
        assert_eq!(phase_ordinal_for(50.0, &[]), None);
    }

    #[test]
    fn returns_1_for_times_inside_the_first_phase_including_0() {
        assert_eq!(phase_ordinal_for(0.0, &phases()), Some(1));
        assert_eq!(phase_ordinal_for(99.0, &phases()), Some(1));
    }

    #[test]
    fn treats_the_boundary_as_belonging_to_the_next_phase() {
        assert_eq!(phase_ordinal_for(100.0, &phases()), Some(2));
        assert_eq!(phase_ordinal_for(250.0, &phases()), Some(3));
    }

    #[test]
    fn returns_the_last_ordinal_for_times_past_the_final_boundary() {
        assert_eq!(phase_ordinal_for(9_999.0, &phases()), Some(3));
    }

    #[test]
    fn handles_a_2_phase_timeline() {
        let two = vec![phase("a", 0.0, "1"), phase("b", 60.0, "2")];
        assert_eq!(phase_ordinal_for(59.0, &two), Some(1));
        assert_eq!(phase_ordinal_for(60.0, &two), Some(2));
    }
}
