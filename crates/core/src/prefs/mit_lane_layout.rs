//! App-global Mit lane layout. A sparse per-job record of the vertical order and
//! visibility of that job's mitigation Sub-lanes on the canvas. A personal
//! authoring preference -- NOT part of any TimelineFile, persisted to its own
//! AppData file (`mit-lane-layout.json`) and never serialized into a timeline.
//! Canvas-only visual lens: a hidden Sub-lane's instances still occupy the
//! timeline and still feed the survival math. Parallels the Job HP default /
//! Ability color default stores. See CONTEXT.md -> "Mit lane layout".

use std::collections::HashMap;

use serde_json::Value;

use crate::domain::types::{Job, ALL_JOBS};
use crate::json::Json;

/// File name in the AppData directory.
pub const MIT_LANE_LAYOUT_FILE: &str = "mit-lane-layout.json";

/// One entry per non-gated mit type the user has arranged for a job, and one
/// per gauge sub-lane the job has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MitLaneEntry {
    /// `MitigationType.id`, non-gated; or `gauge:<resource id>` for a gauge
    /// sub-lane (`gauge:ast.cards` for the cards), where only `hidden` counts and
    /// the entry's position does not. JSON key `typeId`.
    pub type_id: String,
    pub hidden: bool,
}

/// Sparse: a job absent from the map = library-default order, all visible.
pub type MitLaneLayout = HashMap<Job, Vec<MitLaneEntry>>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MitLaneLayoutStore {
    pub layout: MitLaneLayout,
}

impl MitLaneLayoutStore {
    /// Store one job's full ordered entry list. The moment a user reorders/hides a
    /// job, that job's complete list is stored; jobs still matching the library
    /// default stay absent (the modal's normalize-on-Save keeps the map sparse).
    pub fn set_job_layout(&mut self, job: Job, entries: Vec<MitLaneEntry>) {
        self.layout.insert(job, entries);
    }

    /// Drop one job's entry -> revert to library-default order, all visible.
    pub fn reset_job(&mut self, job: Job) {
        self.layout.remove(&job);
    }

    /// Replace the whole map (the modal's Save commit and the load at launch).
    pub fn set_all(&mut self, map: MitLaneLayout) {
        self.layout = map;
    }
}

// Shape-only parse of one job's entry array: keep only entries with a string
// `typeId`, coercing a missing/non-boolean `hidden` to false. Does NOT validate
// `typeId` against the live library -- that reconciliation lives in the derive
// helper (`logic::mit_lane_order`), so storage stays library-agnostic and a content
// patch can never make a stored layout unparseable.
fn parse_entries(value: &[Value]) -> Vec<MitLaneEntry> {
    value
        .iter()
        .filter_map(|entry| {
            let obj = entry.as_object()?;
            let type_id = obj.get("typeId")?.as_str()?.to_string();
            Some(MitLaneEntry {
                type_id,
                hidden: obj.get("hidden") == Some(&Value::Bool(true)),
            })
        })
        .collect()
}

/// Forgiving parse: drop job keys that aren't one of the 21 jobs, drop non-array
/// job values, drop malformed entries. A corrupt or hand-edited file degrades to a
/// partial/empty map rather than failing -- the layout is a convenience, never
/// load-blocking.
pub fn parse_mit_lane_layout(json: &str) -> MitLaneLayout {
    let mut out = MitLaneLayout::new();
    let Some(obj) = super::parse_object(json) else {
        return out;
    };
    for (key, value) in &obj {
        let Some(job) = Job::parse(key) else { continue };
        let Value::Array(arr) = value else { continue };
        out.insert(job, parse_entries(arr));
    }
    out
}

/// Two-space-indented JSON. Jobs are written in job order
/// ([`ALL_JOBS`]).
pub fn serialize_mit_lane_layout(layout: &MitLaneLayout) -> String {
    Json::Obj(
        ALL_JOBS
            .iter()
            .filter_map(|j| {
                layout.get(j).map(|entries| {
                    (
                        j.as_str().to_string(),
                        Json::Arr(
                            entries
                                .iter()
                                .map(|e| {
                                    Json::obj([
                                        ("typeId", Json::str(&e.type_id)),
                                        ("hidden", Json::Bool(e.hidden)),
                                    ])
                                })
                                .collect(),
                        ),
                    )
                })
            })
            .collect(),
    )
    .to_pretty_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(type_id: &str, hidden: bool) -> MitLaneEntry {
        MitLaneEntry {
            type_id: type_id.to_string(),
            hidden,
        }
    }

    // ─── Storage ────────────────────────────────────────────────────────────

    #[test]
    fn returns_an_empty_map_for_non_json() {
        assert!(parse_mit_lane_layout("not json {").is_empty());
    }

    #[test]
    fn returns_an_empty_map_for_a_non_object_json_value() {
        assert!(parse_mit_lane_layout("[1,2,3]").is_empty());
        assert!(parse_mit_lane_layout("42").is_empty());
    }

    #[test]
    fn keeps_known_jobs_with_well_formed_entries() {
        let map = parse_mit_lane_layout(
            r#"{"WAR": [
              {"typeId": "war.rampart", "hidden": false},
              {"typeId": "war.vengeance", "hidden": true}
            ]}"#,
        );
        assert_eq!(
            map.get(&Job::WAR),
            Some(&vec![
                entry("war.rampart", false),
                entry("war.vengeance", true)
            ])
        );
    }

    #[test]
    fn drops_job_keys_that_are_not_one_of_the_21_jobs() {
        let map = parse_mit_lane_layout(
            r#"{
              "WAR": [{"typeId": "war.rampart", "hidden": false}],
              "BOGUS": [{"typeId": "x", "hidden": false}]
            }"#,
        );
        assert_eq!(map.keys().copied().collect::<Vec<_>>(), vec![Job::WAR]);
    }

    #[test]
    fn drops_non_array_job_values() {
        let map = parse_mit_lane_layout(r#"{"WAR": {"typeId": "war.rampart"}, "PLD": 5}"#);
        assert!(map.is_empty());
    }

    #[test]
    fn drops_entries_with_a_missing_or_non_string_type_id() {
        let map = parse_mit_lane_layout(
            r#"{"WAR": [
              {"typeId": "war.rampart", "hidden": false},
              {"hidden": true},
              {"typeId": 42, "hidden": true},
              "nope",
              null
            ]}"#,
        );
        assert_eq!(map.get(&Job::WAR), Some(&vec![entry("war.rampart", false)]));
    }

    #[test]
    fn coerces_a_missing_or_non_boolean_hidden_to_false() {
        let map = parse_mit_lane_layout(
            r#"{"WAR": [
              {"typeId": "war.rampart"},
              {"typeId": "war.vengeance", "hidden": "yes"},
              {"typeId": "war.thrill", "hidden": true}
            ]}"#,
        );
        assert_eq!(
            map.get(&Job::WAR),
            Some(&vec![
                entry("war.rampart", false),
                entry("war.vengeance", false),
                entry("war.thrill", true),
            ])
        );
    }

    #[test]
    fn does_not_validate_type_id_against_the_library_stays_library_agnostic() {
        let map = parse_mit_lane_layout(
            r#"{"PLD": [{"typeId": "pld.totally_made_up", "hidden": false}]}"#,
        );
        assert_eq!(
            map.get(&Job::PLD),
            Some(&vec![entry("pld.totally_made_up", false)])
        );
    }

    #[test]
    fn keeps_gauge_entries_where_they_were_stored() {
        let json = r#"{"SCH": [
          {"typeId": "sch.adloquium", "hidden": false},
          {"typeId": "gauge:sch.aetherflow", "hidden": true},
          {"typeId": "gauge:sch.faerie_gauge", "hidden": false}
        ]}"#;
        let map = parse_mit_lane_layout(json);
        assert_eq!(
            map.get(&Job::SCH),
            Some(&vec![
                entry("sch.adloquium", false),
                entry("gauge:sch.aetherflow", true),
                entry("gauge:sch.faerie_gauge", false),
            ])
        );
        assert_eq!(parse_mit_lane_layout(&serialize_mit_lane_layout(&map)), map);
    }

    #[test]
    fn round_trips_a_configured_map_through_json() {
        let layout: MitLaneLayout = [
            (
                Job::WAR,
                vec![entry("war.rampart", false), entry("war.vengeance", true)],
            ),
            (Job::PLD, vec![entry("pld.sentinel", false)]),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            parse_mit_lane_layout(&serialize_mit_lane_layout(&layout)),
            layout
        );
    }

    #[test]
    fn serialize_matches_the_expected_shape_in_job_order() {
        let layout: MitLaneLayout = [
            (Job::WAR, vec![entry("war.rampart", true)]),
            (Job::PLD, vec![]),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            serialize_mit_lane_layout(&layout),
            "{\n  \"PLD\": [],\n  \"WAR\": [\n    {\n      \"typeId\": \"war.rampart\",\n      \"hidden\": true\n    }\n  ]\n}"
        );
    }

    // ─── Store actions ──────────────────────────────────────────────────────

    #[test]
    fn set_job_layout_stores_a_jobs_full_ordered_entry_list() {
        let mut s = MitLaneLayoutStore::default();
        s.set_job_layout(
            Job::WAR,
            vec![entry("war.rampart", false), entry("war.vengeance", true)],
        );
        assert_eq!(
            s.layout.get(&Job::WAR),
            Some(&vec![
                entry("war.rampart", false),
                entry("war.vengeance", true)
            ])
        );
    }

    #[test]
    fn set_job_layout_leaves_other_jobs_untouched() {
        let mut s = MitLaneLayoutStore::default();
        s.set_job_layout(Job::WAR, vec![entry("war.rampart", false)]);
        s.set_job_layout(Job::PLD, vec![entry("pld.rampart", false)]);
        let mut keys: Vec<&str> = s.layout.keys().map(|j| j.as_str()).collect();
        keys.sort_unstable();
        assert_eq!(keys, vec!["PLD", "WAR"]);
    }

    #[test]
    fn reset_job_removes_the_jobs_key_reverts_to_library_default() {
        let mut s = MitLaneLayoutStore::default();
        s.set_job_layout(Job::WAR, vec![entry("war.rampart", true)]);
        s.reset_job(Job::WAR);
        assert!(!s.layout.contains_key(&Job::WAR));
    }

    #[test]
    fn reset_job_on_an_absent_job_is_a_no_op() {
        let mut s = MitLaneLayoutStore::default();
        s.set_job_layout(Job::PLD, vec![entry("pld.rampart", false)]);
        s.reset_job(Job::WAR);
        assert_eq!(s.layout.keys().copied().collect::<Vec<_>>(), vec![Job::PLD]);
    }

    #[test]
    fn set_all_replaces_the_whole_map() {
        let mut s = MitLaneLayoutStore::default();
        s.set_job_layout(Job::WAR, vec![entry("war.rampart", false)]);
        let next: MitLaneLayout = [(Job::PLD, vec![entry("pld.sentinel", true)])]
            .into_iter()
            .collect();
        s.set_all(next.clone());
        assert_eq!(s.layout, next);
    }

    // The Mit lane layout is app-global, Canvas-only config, never serialized into
    // a timeline: configuring a layout must not change the serialized TimelineFile.
    #[test]
    fn does_not_affect_the_serialized_timeline() {
        use crate::persistence::serialize::{new_timeline, serialize};
        let tl = new_timeline("test");
        let before = serialize(&tl);
        let mut s = MitLaneLayoutStore::default();
        s.set_job_layout(
            Job::WAR,
            vec![entry("war.vengeance", false), entry("war.rampart", true)],
        );
        assert_eq!(serialize(&tl), before);
    }
}
