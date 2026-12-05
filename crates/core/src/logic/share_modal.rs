//! The pure parts of the Share modal: resolving the loaded timeline to the
//! scalars the Share renderer takes, the Discord length limit,
//! the phase quick-fill and the From / To range rules.

use std::collections::{HashMap, HashSet};

use super::mit_bar::bar_name;
use super::share_markdown::{
    PhaseBoundary, ShareInput, ShareMit, ShareOptions, ShareRow, ShareSlice, ShareSlot,
};
use super::simple_grid::cast_note;
use crate::data::mit_library::get_mit_by_id;
use crate::data::resources::resources_for_job;
use crate::domain::evaluate_timeline::resolve_timeline_mits;
use crate::domain::mit_windows::resolved_presence_seconds;
use crate::domain::types::{Phase, TimelineFile};
use crate::util::utf16_len;

/// Discord's per-message character limit.
pub const CHAR_LIMIT: usize = 2000;

/// Length of the rendered digest, counted in UTF-16 units.
pub fn markdown_length(markdown: &str) -> usize {
    utf16_len(markdown)
}

/// Whether a digest of this length exceeds [`CHAR_LIMIT`].
pub fn is_over_limit(length: usize) -> bool {
    length > CHAR_LIMIT
}

/// The footer count text: `{length} / 2000`, plus the warning when over.
pub fn count_label(length: usize) -> String {
    let warn = if is_over_limit(length) {
        " \u{26A0} over Discord's per-message limit"
    } else {
        ""
    };
    format!("{length} / {CHAR_LIMIT}{warn}")
}

/// The initial slice: the whole fight.
pub fn whole_fight_slice(timeline: &TimelineFile) -> ShareSlice {
    ShareSlice {
        from_sec: 0.0,
        to_sec: timeline.metadata.fight_duration_sec,
    }
}

/// Slots / rows / mits resolved to scalars for the renderer. `hidden_slot_ids` is the
/// view's hidden lanes; they are dropped unless `options.include_hidden_slots`.
pub fn build_share_input(
    timeline: &TimelineFile,
    hidden_slot_ids: &HashSet<String>,
    slice: ShareSlice,
    options: ShareOptions,
) -> ShareInput {
    let type_by_id: HashMap<&str, _> = timeline
        .boss_ability_types
        .iter()
        .map(|t| (t.id.as_str(), t))
        .collect();
    let displayed: Vec<_> = timeline
        .roster
        .iter()
        .filter(|s| options.include_hidden_slots || !hidden_slot_ids.contains(&s.id))
        .collect();
    let displayed_ids: HashSet<&str> = displayed.iter().map(|s| s.id.as_str()).collect();

    // effect_time asc, insertion order as the tiebreak (a stable sort by time alone).
    let mut ordered: Vec<_> = timeline.boss_ability_instances.iter().collect();
    ordered.sort_by(|a, b| a.effect_time.total_cmp(&b.effect_time));
    let rows = ordered
        .into_iter()
        .filter_map(|inst| {
            let ty = type_by_id.get(inst.type_id.as_str())?;
            Some(ShareRow {
                effect_time: inst.effect_time,
                name: ty.name.clone(),
                damage_type: ty.damage_type.as_str().to_string(),
                target_pattern: if ty.tank_buster.is_some() {
                    format!("{} tank buster", ty.target_pattern.as_str())
                } else {
                    ty.target_pattern.as_str().to_string()
                },
                base_damage: ty.base_damage,
            })
        })
        .collect();

    let resolved = resolve_timeline_mits(timeline, &|id| get_mit_by_id(id), &|job| {
        resources_for_job(job)
    });
    let mits = timeline
        .mitigation_instances
        .iter()
        .filter(|m| displayed_ids.contains(m.player_slot_id.as_str()))
        .filter(|m| !resolved.is_blocked(&m.id))
        .filter_map(|m| {
            let ty = get_mit_by_id(&m.type_id)?;
            Some(ShareMit {
                slot_id: m.player_slot_id.clone(),
                name: bar_name(ty, resolved.resolution.get(&m.id)).to_string(),
                note: cast_note(m, ty, resolved.windows.instance.get(&m.id)),
                effect_time: m.effect_time,
                duration_sec: resolved_presence_seconds(&resolved.windows, m, ty),
            })
        })
        .collect();

    ShareInput {
        fight_name: timeline.metadata.name.clone(),
        boss_name: timeline.metadata.boss_name.clone(),
        fight_duration_sec: timeline.metadata.fight_duration_sec,
        phase_boundaries: timeline
            .phases
            .iter()
            .map(|p| PhaseBoundary {
                start_time: p.start_time,
                name: p.name.clone(),
            })
            .collect(),
        slots: displayed
            .iter()
            .map(|s| ShareSlot {
                id: s.id.clone(),
                job: s.job.as_str().to_string(),
                name_label: s.name_label.clone(),
            })
            .collect(),
        rows,
        mits,
        slice,
        options,
    }
}

/// The slice covering phase `n`, up to one second before the next phase (or
/// the fight end for the last one).
pub fn pick_phase_slice(phases: &[Phase], n: usize, fight_duration_sec: f64) -> ShareSlice {
    let start = phases.get(n).map_or(0.0, |p| p.start_time);
    let to = phases
        .get(n + 1)
        .map_or(fight_duration_sec, |next| next.start_time - 1.0);
    ShareSlice {
        from_sec: start,
        to_sec: to,
    }
}

/// The phase-pick button label: `P{n+1}: {name}`.
pub fn phase_pick_label(n: usize, phase: &Phase) -> String {
    format!("P{}: {}", n + 1, phase.name)
}

/// From field validity: `n >= 0 && n <= slice.to_sec`.
pub fn validate_from(n: f64, slice: ShareSlice) -> bool {
    n >= 0.0 && n <= slice.to_sec
}

/// From field commit: `max(0, min(n, to_sec))`.
pub fn commit_from(n: f64, slice: ShareSlice) -> ShareSlice {
    ShareSlice {
        from_sec: n.min(slice.to_sec).max(0.0),
        to_sec: slice.to_sec,
    }
}

/// To field validity: `n <= fight_duration_sec && n >= slice.from_sec`.
pub fn validate_to(n: f64, slice: ShareSlice, fight_duration_sec: f64) -> bool {
    n <= fight_duration_sec && n >= slice.from_sec
}

/// To field commit: `min(fight_duration_sec, max(n, from_sec))`.
pub fn commit_to(n: f64, slice: ShareSlice, fight_duration_sec: f64) -> ShareSlice {
    ShareSlice {
        from_sec: slice.from_sec,
        to_sec: fight_duration_sec.min(n.max(slice.from_sec)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::{
        BossAbilityInstance, BossAbilityType, DamageType, Job, TargetPattern,
    };
    use crate::logic::share_markdown::render_share_markdown;
    use crate::persistence::serialize::new_timeline;

    fn phase(id: &str, start: f64, name: &str) -> Phase {
        Phase {
            id: id.into(),
            start_time: start,
            name: name.into(),
        }
    }

    fn slice(from: f64, to: f64) -> ShareSlice {
        ShareSlice {
            from_sec: from,
            to_sec: to,
        }
    }

    fn boss_type(id: &str, name: &str) -> BossAbilityType {
        BossAbilityType {
            id: id.into(),
            name: name.into(),
            base_damage: 80000.0,
            damage_type: DamageType::Magical,
            target_pattern: TargetPattern::Raidwide,
            boss_targetable: true,
            tank_buster: None,
            description: None,
        }
    }

    fn boss_inst(id: &str, type_id: &str, t: f64) -> BossAbilityInstance {
        BossAbilityInstance {
            id: id.into(),
            type_id: type_id.into(),
            effect_time: t,
            target_slot_ids: vec![],
            no_full_heal_slot_ids: vec![],
            observed_damage: vec![],
        }
    }

    #[test]
    fn count_label_warns_only_over_the_limit() {
        assert_eq!(count_label(0), "0 / 2000");
        assert_eq!(count_label(2000), "2000 / 2000");
        assert_eq!(
            count_label(2001),
            "2001 / 2000 \u{26A0} over Discord's per-message limit"
        );
        assert!(!is_over_limit(2000) && is_over_limit(2001));
    }

    #[test]
    fn markdown_length_counts_utf16_units() {
        assert_eq!(markdown_length("abc"), 3);
        // U+1F600 is two UTF-16 units.
        assert_eq!(markdown_length("\u{1F600}"), 2);
        assert_eq!(markdown_length("\u{26A0}"), 1);
    }

    #[test]
    fn pick_phase_runs_to_one_second_before_the_next_phase() {
        let phases = [
            phase("a", 0.0, "One"),
            phase("b", 60.0, "Two"),
            phase("c", 150.0, "Three"),
        ];
        assert_eq!(pick_phase_slice(&phases, 0, 300.0), slice(0.0, 59.0));
        assert_eq!(pick_phase_slice(&phases, 1, 300.0), slice(60.0, 149.0));
        assert_eq!(pick_phase_slice(&phases, 2, 300.0), slice(150.0, 300.0));
        assert_eq!(phase_pick_label(1, &phases[1]), "P2: Two");
    }

    #[test]
    fn from_field_rules() {
        let s = slice(10.0, 100.0);
        assert!(validate_from(0.0, s) && validate_from(100.0, s));
        assert!(!validate_from(-1.0, s) && !validate_from(100.5, s));
        assert_eq!(commit_from(50.0, s), slice(50.0, 100.0));
        assert_eq!(commit_from(500.0, s), slice(100.0, 100.0));
        assert_eq!(commit_from(-5.0, s), slice(0.0, 100.0));
    }

    #[test]
    fn to_field_rules() {
        let s = slice(10.0, 100.0);
        assert!(validate_to(10.0, s, 300.0) && validate_to(300.0, s, 300.0));
        assert!(!validate_to(9.0, s, 300.0) && !validate_to(301.0, s, 300.0));
        assert_eq!(commit_to(200.0, s, 300.0), slice(10.0, 200.0));
        assert_eq!(commit_to(500.0, s, 300.0), slice(10.0, 300.0));
        assert_eq!(commit_to(2.0, s, 300.0), slice(10.0, 10.0));
    }

    #[test]
    fn rows_sort_by_time_then_insertion_and_drop_unknown_types() {
        let mut tl = new_timeline("Fight");
        tl.boss_ability_types = vec![boss_type("t1", "Alpha"), boss_type("t2", "Beta")];
        tl.boss_ability_instances = vec![
            boss_inst("i1", "t2", 30.0),
            boss_inst("i2", "t1", 10.0),
            boss_inst("i3", "missing", 15.0),
            boss_inst("i4", "t1", 30.0),
        ];
        let input = build_share_input(
            &tl,
            &HashSet::new(),
            whole_fight_slice(&tl),
            ShareOptions::default(),
        );
        let names: Vec<_> = input
            .rows
            .iter()
            .map(|r| (r.name.as_str(), r.effect_time))
            .collect();
        assert_eq!(
            names,
            vec![("Alpha", 10.0), ("Beta", 30.0), ("Alpha", 30.0)]
        );
        assert_eq!(input.rows[0].damage_type, "magical");
        assert_eq!(input.rows[0].target_pattern, "raidwide");
    }

    #[test]
    fn hidden_slots_are_dropped_unless_included() {
        let mut tl = new_timeline("Fight");
        tl.roster[0].job = Job::PLD.into();
        tl.roster[1].job = Job::WHM.into();
        tl.roster[1].name_label = Some("Healer".into());
        let hidden: HashSet<String> = [tl.roster[0].id.clone()].into_iter().collect();

        let mut opts = ShareOptions::default();
        let input = build_share_input(&tl, &hidden, whole_fight_slice(&tl), opts);
        assert_eq!(input.slots.len(), 7);
        assert!(input.slots.iter().all(|s| s.id != tl.roster[0].id));
        assert_eq!(input.slots[0].job, "WHM");
        assert_eq!(input.slots[0].name_label.as_deref(), Some("Healer"));

        opts.include_hidden_slots = true;
        let input = build_share_input(&tl, &hidden, whole_fight_slice(&tl), opts);
        assert_eq!(input.slots.len(), 8);
        assert_eq!(input.slots[0].job, "PLD");
        assert_eq!(input.slots[0].name_label, None);
    }

    #[test]
    fn phases_and_metadata_carry_through_to_the_renderer() {
        let mut tl = new_timeline("My Fight");
        tl.metadata.boss_name = "Boss".into();
        tl.metadata.fight_duration_sec = 120.0;
        tl.phases = vec![phase("a", 0.0, "Intro"), phase("b", 60.0, "Burn")];
        tl.boss_ability_types = vec![boss_type("t1", "Alpha")];
        tl.boss_ability_instances = vec![boss_inst("i1", "t1", 10.0), boss_inst("i2", "t1", 70.0)];
        let input = build_share_input(
            &tl,
            &HashSet::new(),
            whole_fight_slice(&tl),
            ShareOptions::default(),
        );
        assert_eq!(input.fight_name, "My Fight");
        assert_eq!(input.fight_duration_sec, 120.0);
        assert_eq!(input.phase_boundaries.len(), 2);
        assert_eq!(input.phase_boundaries[1].name, "Burn");
        let md = render_share_markdown(&input);
        assert!(md.starts_with("**My Fight — Boss**"), "{md}");
    }

    #[test]
    fn mit_durations_use_the_active_window_and_hidden_slot_mits_are_dropped() {
        use crate::domain::types::MitigationInstance;
        let mut tl = new_timeline("Fight");
        tl.roster[0].job = Job::SCH.into();
        tl.roster[1].job = Job::PLD.into();
        let mit = |id: &str, type_id: &str, slot: &str, held: Option<f64>| MitigationInstance {
            id: id.into(),
            type_id: type_id.into(),
            player_slot_id: slot.into(),
            effect_time: 12.0,
            held_duration_seconds: held,
            ..MitigationInstance::default()
        };
        let (s0, s1, s2) = (
            tl.roster[0].id.clone(),
            tl.roster[1].id.clone(),
            tl.roster[2].id.clone(),
        );
        tl.mitigation_instances = vec![
            mit("a", "sch.sacred_soil", &s0, None),
            // A held ability: the instance's held duration wins over the type's floor.
            mit("b", "pld.passage_of_arms", &s1, Some(9.0)),
            mit("c", "sch.sacred_soil", &s2, None),
            mit("d", "no.such_mit", &s0, None),
        ];
        let hidden: HashSet<String> = [s2.clone()].into_iter().collect();
        let input = build_share_input(
            &tl,
            &hidden,
            whole_fight_slice(&tl),
            ShareOptions::default(),
        );
        let got: Vec<_> = input
            .mits
            .iter()
            .map(|m| (m.slot_id.as_str(), m.name.as_str(), m.duration_sec))
            .collect();
        assert_eq!(
            got,
            vec![
                (s0.as_str(), "Sacred Soil", 15.0),
                (s1.as_str(), "Passage of Arms", 9.0)
            ]
        );
    }

    #[test]
    fn a_gcd_shield_is_listed_for_its_whole_window_also_when_cast_again() {
        use crate::domain::types::MitigationInstance;
        let mut tl = new_timeline("Fight");
        tl.roster[0].job = Job::SCH.into();
        let s0 = tl.roster[0].id.clone();
        let cast = |id: &str, t: f64| MitigationInstance {
            id: id.into(),
            type_id: "sch.concitation".into(),
            player_slot_id: s0.clone(),
            effect_time: t,
            ..MitigationInstance::default()
        };
        tl.mitigation_instances = vec![cast("a", 20.0), cast("b", 25.0)];
        let input = build_share_input(
            &tl,
            &HashSet::new(),
            whole_fight_slice(&tl),
            ShareOptions::default(),
        );
        let durations: Vec<f64> = input.mits.iter().map(|m| m.duration_sec).collect();
        assert_eq!(durations, vec![30.0, 30.0]);
    }

    #[test]
    fn a_cast_that_ends_early_is_listed_up_to_its_early_end() {
        use crate::domain::types::MitigationInstance;
        let mut tl = new_timeline("Fight");
        tl.roster[0].job = Job::SCH.into();
        let s0 = tl.roster[0].id.clone();
        tl.mitigation_instances = vec![MitigationInstance {
            id: "a".into(),
            type_id: "sch.sacred_soil".into(),
            player_slot_id: s0,
            effect_time: 20.0,
            end_after_seconds: Some(6.0),
            ..MitigationInstance::default()
        }];
        let input = build_share_input(
            &tl,
            &HashSet::new(),
            whole_fight_slice(&tl),
            ShareOptions::default(),
        );
        // Just short of 6 s: a hit at 26 is no longer covered.
        let duration = input.mits[0].duration_sec;
        assert!(duration < 6.0 && duration > 5.99, "{duration}");
    }

    fn sch_cast(
        id: &str,
        type_id: &str,
        slot: &str,
        t: f64,
    ) -> crate::domain::types::MitigationInstance {
        crate::domain::types::MitigationInstance {
            id: id.into(),
            type_id: type_id.into(),
            player_slot_id: slot.into(),
            effect_time: t,
            ..Default::default()
        }
    }

    #[test]
    fn an_early_end_adds_its_time_to_the_listed_name() {
        use crate::domain::types::MitigationInstance;
        let mut tl = new_timeline("Fight");
        tl.metadata.fight_duration_sec = 120.0;
        tl.boss_ability_types = vec![boss_type("t", "Hit")];
        tl.boss_ability_instances = vec![boss_inst("h", "t", 24.0)];
        tl.roster[0].job = Job::SCH.into();
        let s0 = tl.roster[0].id.clone();
        tl.mitigation_instances = vec![MitigationInstance {
            end_after_seconds: Some(6.0),
            ..sch_cast("a", "sch.sacred_soil", &s0, 20.0)
        }];
        let input = build_share_input(
            &tl,
            &HashSet::new(),
            whole_fight_slice(&tl),
            ShareOptions::default(),
        );
        assert_eq!(input.mits[0].note, " (until 0:26)");
        let md = render_share_markdown(&input);
        assert!(md.contains("Sacred Soil (until 0:26)"), "{md}");
    }

    #[test]
    fn a_cast_under_seraphism_is_listed_by_its_form_name() {
        use crate::domain::types::MitigationInstance;
        let mut tl = new_timeline("Fight");
        tl.roster[0].job = Job::SCH.into();
        let s0 = tl.roster[0].id.clone();
        tl.mitigation_instances = vec![
            sch_cast("a", "sch.seraphism", &s0, 20.0),
            MitigationInstance {
                target_slot_ids: vec![s0.clone()],
                ..sch_cast("b", "sch.adloquium", &s0, 25.0)
            },
        ];
        let input = build_share_input(
            &tl,
            &HashSet::new(),
            whole_fight_slice(&tl),
            ShareOptions::default(),
        );
        let names: Vec<&str> = input.mits.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, vec!["Seraphism", "Manifestation"]);
    }

    #[test]
    fn a_blocked_cast_is_not_listed() {
        let mut tl = new_timeline("Fight");
        tl.roster[0].job = Job::SCH.into();
        let s0 = tl.roster[0].id.clone();
        tl.mitigation_instances = vec![
            sch_cast("a", "sch.seraphism", &s0, 20.0),
            sch_cast("b", "sch.dissipation", &s0, 25.0),
        ];
        let input = build_share_input(
            &tl,
            &HashSet::new(),
            whole_fight_slice(&tl),
            ShareOptions::default(),
        );
        let names: Vec<&str> = input.mits.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, vec!["Seraphism"]);
    }

    #[test]
    fn a_cast_limited_to_some_slots_says_how_many() {
        use crate::domain::types::MitigationInstance;
        let mut tl = new_timeline("Fight");
        tl.roster[0].job = Job::SCH.into();
        let s0 = tl.roster[0].id.clone();
        let only = vec![tl.roster[1].id.clone(), tl.roster[2].id.clone()];
        tl.mitigation_instances = vec![MitigationInstance {
            only_slot_ids: Some(only),
            ..sch_cast("a", "sch.sacred_soil", &s0, 20.0)
        }];
        let input = build_share_input(
            &tl,
            &HashSet::new(),
            whole_fight_slice(&tl),
            ShareOptions::default(),
        );
        assert_eq!(input.mits[0].note, " (2 slots)");
    }
}
