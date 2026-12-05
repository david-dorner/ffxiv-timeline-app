//! First-covered-hit projection for the
//! Simple Timeline View. Maps each mitigation instance to the boss-hit rows it
//! covers, so the grid knows where to draw a mit's editable Home cell and its
//! read-only Coverage markers.
//!
//! Pure scalar module: it takes pre-resolved hit times and per-instance
//! `{effect_time, duration_sec}` -- no `MitigationInstance`, no library lookups, no
//! damage helpers. The view resolves active durations (the resolved window:
//! `mit_windows::resolved_presence_seconds`) at the seam before calling.
//!
//! Presence here is TEMPORAL ONLY (active window contains the hit time): it does NOT
//! apply `coverage()`'s damage-type/reach checks. Utility entries and off-type mits
//! must still surface.

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectionInput {
    /// Stable instance id, echoed back on the result for the caller to join on.
    pub id: String,
    /// Instance effect_time, in seconds.
    pub effect_time: f64,
    /// Resolved active duration, in seconds (`mit_windows::resolved_presence_seconds`).
    pub duration_sec: f64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstanceProjection {
    pub id: String,
    /// Index into hit_times of the first covered hit: the Home cell row. `None` when
    /// the instance covers no hit (invisible in the grid).
    pub home_hit_index: Option<usize>,
    /// Indices into hit_times of every covered hit, ascending. The first entry is
    /// `home_hit_index`; the rest are Coverage markers. Empty when `home_hit_index`
    /// is `None`.
    pub covered_hit_indices: Vec<usize>,
}

/// `hit_times` is one entry per boss-instance row in display order: sorted
/// ascending, ties broken by insertion order (the caller sorts). Duplicate values
/// are expected for simultaneous hits: each is its own row/index, and a mit covering
/// that instant covers all of them, with the lowest index as Home.
pub fn project_instances_to_hits(
    hit_times: &[f64],
    instances: &[ProjectionInput],
) -> Vec<InstanceProjection> {
    instances
        .iter()
        .map(|inst| {
            let window_end = inst.effect_time + inst.duration_sec;
            let mut covered_hit_indices: Vec<usize> = Vec::new();
            // hit_times is ascending, so covered hits form one contiguous run that
            // starts at the first hit not before the instance.
            let first = hit_times.partition_point(|&h| h < inst.effect_time);
            for (i, &h) in hit_times.iter().enumerate().skip(first) {
                if h > window_end {
                    break;
                }
                covered_hit_indices.push(i);
            }
            InstanceProjection {
                id: inst.id.clone(),
                home_hit_index: covered_hit_indices.first().copied(),
                covered_hit_indices,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inst(id: &str, effect_time: f64, duration_sec: f64) -> ProjectionInput {
        ProjectionInput {
            id: id.to_string(),
            effect_time,
            duration_sec,
        }
    }

    fn proj(id: &str, home: Option<usize>, covered: &[usize]) -> InstanceProjection {
        InstanceProjection {
            id: id.to_string(),
            home_hit_index: home,
            covered_hit_indices: covered.to_vec(),
        }
    }

    #[test]
    fn home_cell_is_the_first_hit_inside_the_active_window_later_hits_are_coverage() {
        // Window [10, 25] covers hits at 10, 20.
        let r = project_instances_to_hits(&[0.0, 10.0, 20.0, 30.0], &[inst("a", 10.0, 15.0)]);
        assert_eq!(r[0], proj("a", Some(1), &[1, 2]));
    }

    #[test]
    fn boundaries_are_inclusive_on_both_ends() {
        // Window [5, 15]: hit at exactly effect_time (5) and exactly end (15) both count.
        let r = project_instances_to_hits(&[5.0, 10.0, 15.0, 20.0], &[inst("a", 5.0, 10.0)]);
        assert_eq!(r[0].covered_hit_indices, vec![0, 1, 2]);
        assert_eq!(r[0].home_hit_index, Some(0));
    }

    #[test]
    fn instance_covering_no_hit_is_invisible_null_home_empty_coverage() {
        // Window [12, 18] falls between hits at 10 and 20.
        let r = project_instances_to_hits(&[10.0, 20.0], &[inst("a", 12.0, 6.0)]);
        assert_eq!(r[0], proj("a", None, &[]));
    }

    #[test]
    fn off_hit_mit_projects_to_its_first_covered_hit_as_home_read_only_relocation_case() {
        // effect_time 13 sits between hits, but the window [13, 33] still covers 20, 30.
        let r = project_instances_to_hits(&[10.0, 20.0, 30.0], &[inst("a", 13.0, 20.0)]);
        assert_eq!(r[0].home_hit_index, Some(1));
        assert_eq!(r[0].covered_hit_indices, vec![1, 2]);
    }

    #[test]
    fn simultaneous_hits_every_duplicate_time_row_is_covered_lowest_index_is_home() {
        // Two rows at t=20; a mit active at 20 covers both, with the first as home.
        let r = project_instances_to_hits(&[10.0, 20.0, 20.0, 30.0], &[inst("a", 15.0, 10.0)]);
        assert_eq!(r[0].home_hit_index, Some(1));
        assert_eq!(r[0].covered_hit_indices, vec![1, 2]);
    }

    #[test]
    fn zero_duration_mit_covers_only_a_hit_landing_exactly_on_its_effect_time() {
        let hit = project_instances_to_hits(&[20.0], &[inst("a", 20.0, 0.0)]);
        assert_eq!(hit[0].home_hit_index, Some(0));
        let miss = project_instances_to_hits(&[21.0], &[inst("b", 20.0, 0.0)]);
        assert_eq!(miss[0].home_hit_index, None);
    }

    #[test]
    fn empty_inputs_are_handled() {
        assert_eq!(
            project_instances_to_hits(&[], &[inst("a", 0.0, 10.0)]),
            vec![proj("a", None, &[])]
        );
        assert_eq!(project_instances_to_hits(&[10.0, 20.0], &[]), vec![]);
    }

    #[test]
    fn projects_each_instance_independently_and_echoes_ids() {
        let result = project_instances_to_hits(
            &[0.0, 30.0, 60.0],
            &[
                inst("covers-first", 0.0, 5.0),
                inst("covers-none", 40.0, 5.0),
                inst("covers-last-two", 30.0, 40.0),
            ],
        );
        let got: Vec<(&str, Option<usize>)> = result
            .iter()
            .map(|r| (r.id.as_str(), r.home_hit_index))
            .collect();
        assert_eq!(
            got,
            vec![
                ("covers-first", Some(0)),
                ("covers-none", None),
                ("covers-last-two", Some(1)),
            ]
        );
    }
}
