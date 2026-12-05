//! The pure helpers behind placing a cast inside a bar, adding a child or a follow-up
//! and playing a card, against the real library. Roster: s0 DRK, s1 WAR, s2 SCH, s3
//! WHM, s4 AST, s5 DRG, s6 BLM, s7 RDM, every slot at 100,000 HP.

use ffxiv_timeline_core::data::mit_library::{get_gated_children_of, get_mit_by_id, mit_library};
use ffxiv_timeline_core::data::resources::resources_for_job;
use ffxiv_timeline_core::domain::evaluate_timeline::{evaluate_timeline, TimelineEvaluation};
use ffxiv_timeline_core::domain::placement::{
    child_zone, legal_row_placement, parent_window_for_child, ParentWindow,
};
use ffxiv_timeline_core::domain::types::{
    FirstDraw, Job, MitigationInstance, PlayerSlot, Roster, TimelineFile, TimelineMetadata,
    TIMELINE_SCHEMA_VERSION,
};
use ffxiv_timeline_core::logic::mit_bar::{
    bar_zone, child_add_time, free_child_row, open_zone_start_px, ChildAddArgs, Zone,
};
use ffxiv_timeline_core::logic::mit_sub_lane::{
    card_lane, draw_ghost_label, next_cast_again_sec, resolve_placement,
};

const AST: usize = 4;
const SCH: usize = 2;

fn roster(first_draw: Option<FirstDraw>) -> Roster {
    let jobs = [
        Job::DRK,
        Job::WAR,
        Job::SCH,
        Job::WHM,
        Job::AST,
        Job::DRG,
        Job::BLM,
        Job::RDM,
    ];
    let mut i = 0;
    jobs.map(|job| {
        let mut slot = PlayerSlot::new(format!("s{i}"), job);
        if job == Job::AST {
            slot.first_draw = first_draw;
        }
        i += 1;
        slot
    })
}

fn cast(id: &str, type_id: &str, slot: usize, at: f64) -> MitigationInstance {
    assert!(get_mit_by_id(type_id).is_some(), "{type_id}");
    MitigationInstance {
        id: id.into(),
        type_id: type_id.into(),
        player_slot_id: format!("s{slot}"),
        effect_time: at,
        ..Default::default()
    }
}

fn file(first_draw: Option<FirstDraw>, mits: Vec<MitigationInstance>) -> TimelineFile {
    TimelineFile {
        schema_version: TIMELINE_SCHEMA_VERSION,
        kind: "timeline".into(),
        metadata: TimelineMetadata {
            name: "t".into(),
            boss_name: "b".into(),
            fight_duration_sec: 600.0,
            pre_pull_duration_sec: None,
            created_at: String::new(),
            updated_at: String::new(),
        },
        roster: roster(first_draw),
        boss_ability_types: vec![],
        boss_ability_instances: vec![],
        mitigation_instances: mits,
        phases: vec![],
        freeform_notes: vec![],
    }
}

fn evaluate(tl: &TimelineFile) -> TimelineEvaluation {
    evaluate_timeline(tl, &|id| get_mit_by_id(id), &|job| resources_for_job(job))
}

// ─── Zones ──────────────────────────────────────────────────────────────────

#[test]
fn only_a_gcd_bar_longer_than_its_recast_has_an_open_zone() {
    // An oGCD bar (Rampart) is all cast zone, however long.
    assert_eq!(open_zone_start_px(false, 17.0, 90.0, 10.0, 200.0), None);
    // Adloquium: 2.5 s recast at 10 px/s is 25 px, past the icon (17 px).
    assert_eq!(open_zone_start_px(true, 17.0, 2.5, 10.0, 300.0), Some(25.0));
    // A wide icon wins over a short recast.
    assert_eq!(open_zone_start_px(true, 40.0, 2.5, 10.0, 300.0), Some(40.0));
    // A bar absorbed after 2 s ends before its recast: nothing is open.
    assert_eq!(open_zone_start_px(true, 17.0, 2.5, 10.0, 20.0), None);
}

#[test]
fn a_pointer_is_over_the_open_zone_only_between_its_start_and_the_drawn_end() {
    let start = Some(25.0);
    assert_eq!(bar_zone(0.0, start, 300.0), Zone::Cast);
    assert_eq!(bar_zone(24.9, start, 300.0), Zone::Cast);
    assert_eq!(bar_zone(25.0, start, 300.0), Zone::Open);
    assert_eq!(bar_zone(299.9, start, 300.0), Zone::Open);
    assert_eq!(bar_zone(300.0, start, 300.0), Zone::Cast);
    assert_eq!(bar_zone(100.0, None, 300.0), Zone::Cast);
}

// ─── Casting again inside a bar ─────────────────────────────────────────────

#[test]
fn the_next_cast_of_a_gcd_lane_is_the_first_free_second_after_the_cast() {
    let ty = get_mit_by_id("sch.adloquium").unwrap();
    let mits = vec![cast("a", "sch.adloquium", SCH, 10.0)];
    let lane: Vec<MitigationInstance> = mits.clone();
    let placement = resolve_placement(ty, "s2", &lane, &mits, &Default::default());
    // 2.5 s recast: 10 + 2.5 is inside second 12, so 13 is the first legal whole second.
    assert_eq!(next_cast_again_sec(&placement, 0, 10.0, 600.0), Some(13.0));
    assert!(!legal_row_placement(&placement, 0, 12.0));
    assert!(legal_row_placement(&placement, 0, 13.0));
    // Three casts inside each other's duration: each next cast clears the previous.
    let mits = vec![
        cast("a", "sch.adloquium", SCH, 10.0),
        cast("b", "sch.adloquium", SCH, 13.0),
    ];
    let placement = resolve_placement(ty, "s2", &mits, &mits, &Default::default());
    assert_eq!(next_cast_again_sec(&placement, 0, 13.0, 600.0), Some(16.0));
    // No room before the lane end.
    assert_eq!(next_cast_again_sec(&placement, 0, 13.0, 14.0), None);
}

// ─── Children and follow-ups ────────────────────────────────────────────────

/// Every library entry that gates another one, with its children.
fn parents() -> Vec<(&'static str, Vec<&'static str>)> {
    let mut out: Vec<(&'static str, Vec<&'static str>)> = Vec::new();
    for ty in mit_library() {
        let kids = get_gated_children_of(&ty.id);
        if !kids.is_empty() {
            out.push((ty.id.as_str(), kids.iter().map(|k| k.id.as_str()).collect()));
        }
    }
    out
}

#[test]
fn every_parent_in_the_library_takes_each_of_its_children_by_default_and_by_click() {
    let all = parents();
    assert!(all.len() >= 7, "the library has at least seven parents");
    for (parent_id, kids) in all {
        let parent_type = get_mit_by_id(parent_id).unwrap();
        let parent = MitigationInstance {
            id: "p".into(),
            type_id: parent_id.into(),
            player_slot_id: "s0".into(),
            effect_time: 100.0,
            ..Default::default()
        };
        let window = parent_window_for_child(&parent, parent_type, None);
        for kid in kids {
            let child_type = get_mit_by_id(kid).unwrap();
            let args = ChildAddArgs {
                parent: &parent,
                parent_type,
                child_type,
                parent_window: &window,
                siblings: &[],
                fight_duration_sec: 600.0,
            };
            let row = free_child_row(child_type, &[]).expect("a free row");
            let default = child_add_time(&args, row, None)
                .unwrap_or_else(|| panic!("{kid}: no default time under {parent_id}"));
            let zone = child_zone(&parent, parent_type, child_type, &window);
            assert!(zone.contains(default), "{kid}: {default} outside {zone:?}");
            // The same second, pointed at, is accepted.
            assert_eq!(child_add_time(&args, row, Some(default)), Some(default));
            // Before the parent and long after it are not.
            assert_eq!(child_add_time(&args, row, Some(50.0)), None, "{kid}");
            assert_eq!(child_add_time(&args, row, Some(599.0)), None, "{kid}");
        }
    }
}

#[test]
fn a_second_consolation_keeps_two_seconds_from_the_first() {
    let parent_type = get_mit_by_id("sch.summon_seraph").unwrap();
    let child_type = get_mit_by_id("sch.consolation").unwrap();
    let parent = MitigationInstance {
        id: "p".into(),
        type_id: "sch.summon_seraph".into(),
        player_slot_id: "s2".into(),
        effect_time: 100.0,
        ..Default::default()
    };
    let first = MitigationInstance {
        id: "c1".into(),
        type_id: "sch.consolation".into(),
        player_slot_id: "s2".into(),
        effect_time: 110.0,
        parent_instance_id: Some("p".into()),
        charge_row: Some(0.0),
        ..Default::default()
    };
    let window = parent_window_for_child(&parent, parent_type, None);
    let siblings = [first];
    let args = ChildAddArgs {
        parent: &parent,
        parent_type,
        child_type,
        parent_window: &window,
        siblings: &siblings,
        fight_duration_sec: 600.0,
    };
    assert_eq!(free_child_row(child_type, &siblings), Some(1));
    assert_eq!(child_add_time(&args, 1, Some(111.0)), None);
    assert_eq!(child_add_time(&args, 1, Some(112.0)), Some(112.0));
    assert_eq!(child_add_time(&args, 1, Some(108.0)), Some(108.0));
    // By default it lands clear of the first one.
    let default = child_add_time(&args, 1, None).unwrap();
    assert!((default - 110.0).abs() >= 2.0, "{default}");
    // Both rows used: no free row.
    let two = [
        siblings[0].clone(),
        MitigationInstance {
            id: "c2".into(),
            charge_row: Some(1.0),
            effect_time: 114.0,
            ..siblings[0].clone()
        },
    ];
    assert_eq!(free_child_row(child_type, &two), None);
}

#[test]
fn an_empty_zone_takes_no_child() {
    let parent_type = get_mit_by_id("sch.summon_seraph").unwrap();
    let child_type = get_mit_by_id("sch.consolation").unwrap();
    let parent = MitigationInstance {
        id: "p".into(),
        type_id: "sch.summon_seraph".into(),
        player_slot_id: "s2".into(),
        effect_time: 100.0,
        ..Default::default()
    };
    // The parent's window ended the second after the cast: no room for a child.
    let window = ParentWindow {
        end: 100.5,
        end_inclusive: false,
        early_end: Some(100.5),
    };
    let args = ChildAddArgs {
        parent: &parent,
        parent_type,
        child_type,
        parent_window: &window,
        siblings: &[],
        fight_duration_sec: 600.0,
    };
    assert_eq!(child_add_time(&args, 0, None), None);
    assert_eq!(child_add_time(&args, 0, Some(101.0)), None);
}

// ─── Cards ──────────────────────────────────────────────────────────────────

#[test]
fn a_card_lane_knows_when_the_card_is_in_hand_and_why_not() {
    let tl = file(
        None,
        vec![
            cast("d1", "ast.draw", AST, 10.0),
            MitigationInstance {
                target_slot_ids: vec!["s0".into()],
                ..cast("arrow", "ast.the_arrow", AST, 20.0)
            },
        ],
    );
    let ev = evaluate(&tl);
    let arrow_ty = get_mit_by_id("ast.the_arrow").unwrap();
    let bole_ty = get_mit_by_id("ast.the_bole").unwrap();
    let arrow = card_lane(&tl.roster[AST], AST, arrow_ty).expect("a card lane");
    let bole = card_lane(&tl.roster[AST], AST, bole_ty).expect("a card lane");
    // Not a card, or not an Astrologian.
    assert!(card_lane(&tl.roster[AST], AST, get_mit_by_id("ast.draw").unwrap()).is_none());
    assert!(card_lane(&tl.roster[0], 0, arrow_ty).is_none());

    // The Arrow: in hand from the draw until it is played.
    assert_eq!(arrow.hand_spans(&ev, 600.0), vec![(10.0, 20.0)]);
    assert_eq!(arrow.refusal(&tl, &ev, 15.0), None);
    let before = arrow.refusal(&tl, &ev, 5.0).expect("nothing drawn yet");
    assert!(before.contains("nothing drawn"), "{before}");
    let after = arrow.refusal(&tl, &ev, 30.0).expect("already played");
    assert!(after.contains("already played at 0:20"), "{after}");
    // The Bole belongs to the other draw.
    assert!(bole.hand_spans(&ev, 600.0).is_empty());
    let other = bole.refusal(&tl, &ev, 15.0).expect("wrong draw");
    assert!(other.contains("Astral Draw"), "{other}");
}

#[test]
fn an_umbral_first_draw_swaps_which_cards_are_in_hand() {
    let tl = file(
        Some(FirstDraw::Umbral),
        vec![cast("d1", "ast.draw", AST, 10.0)],
    );
    let ev = evaluate(&tl);
    let bole = card_lane(&tl.roster[AST], AST, get_mit_by_id("ast.the_bole").unwrap()).unwrap();
    assert_eq!(bole.hand_spans(&ev, 600.0), vec![(10.0, 600.0)]);
}

#[test]
fn the_draw_lane_names_what_a_draw_there_would_put_in_hand() {
    let tl = file(None, vec![cast("d1", "ast.draw", AST, 10.0)]);
    let ev = evaluate(&tl);
    let draw = get_mit_by_id("ast.draw").unwrap();
    let slot = &tl.roster[AST];
    assert_eq!(
        draw_ghost_label(&tl, &ev, slot, draw, 5.0).as_deref(),
        Some("Astral Draw: The Arrow, The Spire")
    );
    assert_eq!(
        draw_ghost_label(&tl, &ev, slot, draw, 70.0).as_deref(),
        Some("Umbral Draw: The Bole, The Ewer")
    );
    // Not a Draw.
    let arrow = get_mit_by_id("ast.the_arrow").unwrap();
    assert_eq!(draw_ghost_label(&tl, &ev, slot, arrow, 70.0), None);
    let umbral = file(Some(FirstDraw::Umbral), vec![]);
    let ev = evaluate(&umbral);
    assert_eq!(
        draw_ghost_label(&umbral, &ev, &umbral.roster[AST], draw, 0.0).as_deref(),
        Some("Umbral Draw: The Bole, The Ewer")
    );
}
