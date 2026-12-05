//! Charge-aware sub-lane assignment for multi-charge mits.
//!
//! Design: a `max_charges = N` ability renders as N independent rows. Each row
//! follows the exact same cooldown rules as a normal 1-charge mit. Charges are
//! not modeled as a shared pool -- by giving each charge its own row, the "charge
//! accumulation" behavior emerges naturally from per-row cooldowns.
//!
//! Pure function.

use std::cmp::Ordering;
use std::collections::HashMap;

use super::types::{MitigationInstance, MitigationType};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowAssignment {
    /// 0-based row index within the ability's sub-lane.
    pub row_index: usize,
    /// True when no row was free at this placement's effect_time -- i.e., more
    /// than `max_charges` placements landed within a single cooldown window for
    /// the same `(type_id, player_slot_id)`. The placement UI prevents this for
    /// new drops; this flag is the safety net for loaded saves and edits.
    pub overplaced: bool,
}

/// Greedy chronological row assignment for one (mit type, player slot) pair.
/// Caller passes placements already filtered to one `(type_id, player_slot_id)`.
/// Keyed by instance id.
pub fn assign_charge_rows(
    placements: &[MitigationInstance],
    mit_type: &MitigationType,
) -> HashMap<String, RowAssignment> {
    assign_charge_rows_with(placements, mit_type, &|_| mit_type.cooldown_seconds)
}

/// [`assign_charge_rows`] with each placement's own recast (`recast_of`), for
/// types whose recast depends on the form a cast took.
pub fn assign_charge_rows_with(
    placements: &[MitigationInstance],
    mit_type: &MitigationType,
    recast_of: &dyn Fn(&MitigationInstance) -> f64,
) -> HashMap<String, RowAssignment> {
    let mut out: HashMap<String, RowAssignment> = HashMap::new();
    let mut sorted: Vec<&MitigationInstance> = placements.iter().collect();
    sorted.sort_by(|a, b| {
        a.effect_time
            .partial_cmp(&b.effect_time)
            .unwrap_or(Ordering::Equal)
    });
    let mut row_free_at = vec![f64::NEG_INFINITY; (mit_type.max_charges as usize).max(1)];
    for p in sorted {
        let mut assigned: Option<usize> = None;
        for (i, free_at) in row_free_at.iter_mut().enumerate() {
            if p.effect_time >= *free_at {
                assigned = Some(i);
                *free_at = p.effect_time + recast_of(p);
                break;
            }
        }
        if let Some(row_index) = assigned {
            out.insert(
                p.id.clone(),
                RowAssignment {
                    row_index,
                    overplaced: false,
                },
            );
            continue;
        }
        // Overplaced: park on the row whose previous bar ends soonest so that
        // chronological visual order is preserved as best as possible.
        let mut earliest_row = 0;
        let mut earliest_time = row_free_at[0];
        for (i, &t) in row_free_at.iter().enumerate().skip(1) {
            if t < earliest_time {
                earliest_row = i;
                earliest_time = t;
            }
        }
        out.insert(
            p.id.clone(),
            RowAssignment {
                row_index: earliest_row,
                overplaced: true,
            },
        );
        row_free_at[earliest_row] = earliest_time.max(p.effect_time + recast_of(p));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::{Job, MitPerType};

    fn mit(id: &str, effect_time: f64) -> MitigationInstance {
        MitigationInstance {
            id: id.into(),
            type_id: "synth.charged".into(),
            player_slot_id: "s0".into(),
            effect_time,
            ..Default::default()
        }
    }

    fn type_2x() -> MitigationType {
        MitigationType {
            id: "synth.charged".into(),
            name: "Synth Charged".into(),
            job: Job::DRK,
            cooldown_seconds: 60.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            max_charges: 2,
            wiki_url: "https://example.com/charged".into(),
            ..MitigationType::base()
        }
    }

    fn row(row_index: usize, overplaced: bool) -> Option<RowAssignment> {
        Some(RowAssignment {
            row_index,
            overplaced,
        })
    }

    #[test]
    fn places_sequential_cooldown_separated_charges_on_row_0() {
        let a = mit("a", 0.0);
        let b = mit("b", 60.0); // exactly at row 0's free time
        let out = assign_charge_rows(&[a, b], &type_2x());
        assert_eq!(out.get("a").copied(), row(0, false));
        assert_eq!(out.get("b").copied(), row(0, false));
    }

    #[test]
    fn spills_the_second_within_cooldown_charge_onto_row_1() {
        let a = mit("a", 0.0);
        let b = mit("b", 30.0); // row 0 still busy until t=60 -> row 1
        let out = assign_charge_rows(&[a, b], &type_2x());
        assert_eq!(out.get("a").copied(), row(0, false));
        assert_eq!(out.get("b").copied(), row(1, false));
    }

    #[test]
    fn flags_overplaced_when_more_than_max_charges_land_within_one_cooldown_window() {
        let a = mit("a", 0.0);
        let b = mit("b", 10.0);
        let c = mit("c", 20.0); // both rows busy -> overplaced
        let out = assign_charge_rows(&[a, b, c], &type_2x());
        assert_eq!(out.get("a").copied(), row(0, false));
        assert_eq!(out.get("b").copied(), row(1, false));
        assert_eq!(out.get("c").map(|r| r.overplaced), Some(true));
    }

    #[test]
    fn assignment_is_order_independent_sorts_by_effect_time() {
        // Same placements as the spill test, but input order reversed.
        let a = mit("a", 0.0);
        let b = mit("b", 30.0);
        let out = assign_charge_rows(&[b, a], &type_2x());
        assert_eq!(out.get("a").map(|r| r.row_index), Some(0));
        assert_eq!(out.get("b").map(|r| r.row_index), Some(1));
    }
}
