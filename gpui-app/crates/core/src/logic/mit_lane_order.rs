//! Pure reconciliation of a job's Mit lane
//! layout against the live mit library. Single source of truth for resolving a
//! job's Sub-lane rows (order + visibility), consumed by the canvas
//! ([`ordered_visible_mits`]) and the Mitigation Layout modal
//! ([`resolve_job_mit_lanes`], which needs hidden rows too to show their toggles).
//!
//! The library lookup happens at the seam: callers pass the job's non-gated library
//! types in (`get_mits_for_job(job)` filtered to `gated_by.is_none()`, see
//! [`non_gated_mits_for_job`]); this module never imports the library, so its tests
//! need no real library.

use std::collections::{HashMap, HashSet};

use crate::data::mit_library::get_mits_for_job;
use crate::domain::types::{Job, JobOrUnset, MitigationType};
use crate::prefs::mit_lane_layout::{MitLaneEntry, MitLaneLayout};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResolvedMitLane<'a> {
    pub ty: &'a MitigationType,
    pub hidden: bool,
}

/// Full ordered row list for a job's non-gated mit types, reconciled against the
/// live library. `base_types` = the job's non-gated library types in library order.
///   1. stored entries first, in saved order, skipping ids no longer in `base_types`
///      (drop-stale: a removed/renamed type, or one that became gated -- gated types
///      are filtered out upstream, so they simply fall out here);
///   2. then any base type not already listed, in library order, `hidden = false`
///      (append-new-visible at bottom).
///
/// `stored == None` (untouched job) => pure library order, all visible.
pub fn resolve_job_mit_lanes<'a>(
    base_types: &[&'a MitigationType],
    stored: Option<&[MitLaneEntry]>,
) -> Vec<ResolvedMitLane<'a>> {
    let by_id: HashMap<&str, &'a MitigationType> =
        base_types.iter().map(|t| (t.id.as_str(), *t)).collect();
    let mut rows: Vec<ResolvedMitLane<'a>> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();

    if let Some(stored) = stored {
        for entry in stored {
            let Some(ty) = by_id.get(entry.type_id.as_str()) else {
                continue; // drop-stale
            };
            if seen.contains(entry.type_id.as_str()) {
                continue; // dedupe
            }
            rows.push(ResolvedMitLane {
                ty,
                hidden: entry.hidden,
            });
            seen.insert(ty.id.as_str());
        }
    }
    for ty in base_types {
        if seen.contains(ty.id.as_str()) {
            continue;
        }
        rows.push(ResolvedMitLane { ty, hidden: false }); // append-new-visible at bottom
        seen.insert(ty.id.as_str());
    }
    rows
}

/// Canvas convenience: the visible types in order. Replaces the bare
/// `get_mits_for_job(job).filter(gated_by == None)` call sites.
pub fn ordered_visible_mits<'a>(
    base_types: &[&'a MitigationType],
    stored: Option<&[MitLaneEntry]>,
) -> Vec<&'a MitigationType> {
    resolve_job_mit_lanes(base_types, stored)
        .into_iter()
        .filter(|r| !r.hidden)
        .map(|r| r.ty)
        .collect()
}

/// The job's non-gated library types in library order -- the base set the layout
/// reorders/filters over (`get_mits_for_job(job)` filtered to `gated_by.is_none()`).
/// Gated children render on their parent's bar and never get their own sub-lane.
pub fn non_gated_mits_for_job(job: Job) -> Vec<&'static MitigationType> {
    get_mits_for_job(job)
        .into_iter()
        .filter(|mt| mt.gated_by.is_none())
        .collect()
}

/// The sub-lane mit types shown for a
/// slot -- empty for an `unset` slot, otherwise [`ordered_visible_mits`] over the
/// job's non-gated library types and that job's entry in the Mit lane layout pref.
pub fn ordered_slot_mits(job: JobOrUnset, layout: &MitLaneLayout) -> Vec<&'static MitigationType> {
    match job {
        JobOrUnset::Unset => Vec::new(),
        JobOrUnset::Job(j) => ordered_visible_mits(
            &non_gated_mits_for_job(j),
            layout.get(&j).map(Vec::as_slice),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Minimal library type -- the helper only reads `.id`.
    fn mt(id: &str) -> MitigationType {
        MitigationType {
            id: id.to_string(),
            name: id.to_string(),
            wiki_url: String::new(),
            ..MitigationType::base()
        }
    }

    fn entry(id: &str, hidden: bool) -> MitLaneEntry {
        MitLaneEntry {
            type_id: id.to_string(),
            hidden,
        }
    }

    fn ids(rows: &[ResolvedMitLane<'_>]) -> Vec<String> {
        rows.iter().map(|r| r.ty.id.clone()).collect()
    }

    fn base_fixture() -> Vec<MitigationType> {
        vec![mt("a"), mt("b"), mt("c")]
    }

    fn refs(v: &[MitigationType]) -> Vec<&MitigationType> {
        v.iter().collect()
    }

    // ─── resolve_job_mit_lanes ──────────────────────────────────────────────

    #[test]
    fn untouched_job_stored_undefined_library_order_all_visible() {
        let base = base_fixture();
        let rows = resolve_job_mit_lanes(&refs(&base), None);
        assert_eq!(ids(&rows), vec!["a", "b", "c"]);
        assert!(rows.iter().all(|r| !r.hidden));
    }

    #[test]
    fn respects_a_stored_reorder() {
        let base = base_fixture();
        let stored = vec![entry("c", false), entry("a", false), entry("b", false)];
        assert_eq!(
            ids(&resolve_job_mit_lanes(&refs(&base), Some(&stored))),
            vec!["c", "a", "b"]
        );
    }

    #[test]
    fn preserves_the_stored_hidden_flag() {
        let base = base_fixture();
        let stored = vec![entry("a", true), entry("b", false), entry("c", true)];
        let hidden: Vec<bool> = resolve_job_mit_lanes(&refs(&base), Some(&stored))
            .iter()
            .map(|r| r.hidden)
            .collect();
        assert_eq!(hidden, vec![true, false, true]);
    }

    #[test]
    fn drops_a_stored_id_no_longer_in_the_library_removed_renamed_now_gated() {
        let base = base_fixture();
        let stored = vec![entry("a", false), entry("gone", true), entry("b", false)];
        assert_eq!(
            ids(&resolve_job_mit_lanes(&refs(&base), Some(&stored))),
            vec!["a", "b", "c"]
        );
    }

    #[test]
    fn appends_a_library_added_type_visible_at_the_bottom_configured_before_add() {
        let base = base_fixture();
        let stored = vec![entry("b", false), entry("a", true)];
        let rows = resolve_job_mit_lanes(&refs(&base), Some(&stored));
        assert_eq!(ids(&rows), vec!["b", "a", "c"]);
        assert_eq!(
            rows.iter().find(|r| r.ty.id == "c").map(|r| r.hidden),
            Some(false)
        );
    }

    #[test]
    fn dedupes_a_stored_id_that_appears_twice() {
        let base = base_fixture();
        let stored = vec![entry("a", false), entry("a", true)];
        assert_eq!(
            ids(&resolve_job_mit_lanes(&refs(&base), Some(&stored))),
            vec!["a", "b", "c"]
        );
    }

    // ─── ordered_visible_mits ───────────────────────────────────────────────

    #[test]
    fn returns_visible_types_in_order_dropping_hidden_ones() {
        let base = base_fixture();
        let stored = vec![entry("c", false), entry("a", true), entry("b", false)];
        let ids: Vec<&str> = ordered_visible_mits(&refs(&base), Some(&stored))
            .iter()
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(ids, vec!["c", "b"]);
    }

    #[test]
    fn an_all_hidden_job_yields_an_empty_list() {
        let base = base_fixture();
        let stored = vec![entry("a", true), entry("b", true), entry("c", true)];
        assert!(ordered_visible_mits(&refs(&base), Some(&stored)).is_empty());
    }

    #[test]
    fn untouched_job_all_library_types_visible_in_order() {
        let base = base_fixture();
        let ids: Vec<&str> = ordered_visible_mits(&refs(&base), None)
            .iter()
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(ids, vec!["a", "b", "c"]);
    }

    // ─── seam helpers ────────────────────────────────────────────────────────

    #[test]
    fn ordered_slot_mits_is_empty_for_unset_and_excludes_gated_children() {
        let layout = MitLaneLayout::new();
        assert!(ordered_slot_mits(JobOrUnset::Unset, &layout).is_empty());
        let pct = ordered_slot_mits(Job::PCT.into(), &layout);
        assert!(!pct.is_empty());
        assert!(pct.iter().all(|t| t.gated_by.is_none()));
        assert!(pct.iter().any(|t| t.id == "pct.tempera_coat"));
        assert!(!pct.iter().any(|t| t.id == "pct.tempera_grassa"));
    }

    #[test]
    fn ordered_slot_mits_applies_the_stored_layout_for_that_job_only() {
        let first = non_gated_mits_for_job(Job::PLD);
        let mut layout = MitLaneLayout::new();
        layout.insert(Job::PLD, vec![entry(&first[0].id, true)]);
        let pld = ordered_slot_mits(Job::PLD.into(), &layout);
        assert_eq!(pld.len(), first.len() - 1);
        assert!(!pld.iter().any(|t| t.id == first[0].id));
        let war = ordered_slot_mits(Job::WAR.into(), &layout);
        assert_eq!(war.len(), non_gated_mits_for_job(Job::WAR).len());
    }
}
