//! Tests of the gauge evaluation, on fixture types and fixture gauges. The
//! gauges hang on jobs of the standard roster: s2 (SCH) holds the stack and
//! number gauges, s3 (WHM) the two timer gauges, and an AST slot the cards.

use super::*;
use crate::domain::cast_resolution::resolve_casts;
use crate::domain::test_support::{lookup_in, standard_roster, with_slot_job};
use crate::domain::types::{
    FormBarrier, FormRule, GaugeTone, MitForm, Prime, PrimeEffect, ResourceEffect, Roster,
    TimelineMetadata, TIMELINE_SCHEMA_VERSION,
};

// ─── fixtures ───────────────────────────────────────────────────────────────

fn def(id: &str, name: &str, job: Job, max: u32, start: u32) -> ResourceDef {
    ResourceDef {
        id: id.into(),
        job,
        name: name.into(),
        max,
        start,
        start_alt: None,
        timer: None,
        display: GaugeDisplay::Pips,
        required: false,
        tone: GaugeTone::Default,
        icon: String::new(),
        card_draw: None,
    }
}

fn every_20s(from_pull_only: bool) -> Option<ResourceTimer> {
    Some(ResourceTimer {
        every_seconds: 20.0,
        amount: 1,
        from_pull_only,
    })
}

fn card(id: &str, name: &str, letter: &str, start_alt: Option<u32>) -> ResourceDef {
    ResourceDef {
        start_alt,
        display: GaugeDisplay::Flag {
            group: "g.cards".into(),
            letter: letter.into(),
        },
        ..def(id, name, Job::AST, 1, 0)
    }
}

/// Every fixture gauge; the lookup hands out the ones of the asked job.
fn gauge_table() -> Vec<Vec<ResourceDef>> {
    vec![
        vec![
            def("g.stacks", "Stacks", Job::SCH, 3, 0),
            ResourceDef {
                display: GaugeDisplay::Number,
                ..def("g.faerie", "Faerie", Job::SCH, 100, 0)
            },
        ],
        vec![ResourceDef {
            timer: every_20s(false),
            ..def("g.gall", "Gall", Job::SGE, 3, 3)
        }],
        vec![
            ResourceDef {
                timer: every_20s(true),
                ..def("g.lily", "Lily", Job::WHM, 3, 3)
            },
            def("g.blood", "Blood Lily", Job::WHM, 3, 3),
        ],
        vec![
            card("g.arrow", "The Arrow", "A", Some(1)),
            card("g.spire", "The Spire", "S", Some(1)),
            card("g.bole", "The Bole", "B", None),
            card("g.ewer", "The Ewer", "E", None),
        ],
    ]
}

macro_rules! gauges_in {
    ($table:expr) => {{
        let table: &[Vec<ResourceDef>] = $table;
        move |job: Job| -> &[ResourceDef] {
            table
                .iter()
                .find(|defs| defs[0].job == job)
                .map_or(&[], |defs| defs.as_slice())
        }
    }};
}

fn eff(resource: &str, op: ResourceOp) -> ResourceEffect {
    ResourceEffect {
        resource: resource.into(),
        op,
        not_during: Vec::new(),
    }
}

fn ty(id: &str, cooldown: f64, duration: f64, effects: Vec<ResourceEffect>) -> MitigationType {
    MitigationType {
        id: id.into(),
        name: id.trim_start_matches("t.").into(),
        cooldown_seconds: cooldown,
        duration_seconds: duration,
        resource_effects: effects,
        ..MitigationType::base()
    }
}

/// Spends one stack and feeds the number gauge, except during the drain window.
fn stack_spender(id: &str, cooldown: f64) -> MitigationType {
    ty(
        id,
        cooldown,
        0.0,
        vec![
            eff("g.stacks", ResourceOp::Spend(1)),
            ResourceEffect {
                not_during: vec!["t.dissipation".into()],
                ..eff("g.faerie", ResourceOp::Gain(10))
            },
        ],
    )
}

fn types() -> Vec<MitigationType> {
    let set = |a: u32, s: u32, b: u32, e: u32| {
        vec![
            eff("g.arrow", ResourceOp::Set(a)),
            eff("g.spire", ResourceOp::Set(s)),
            eff("g.bole", ResourceOp::Set(b)),
            eff("g.ewer", ResourceOp::Set(e)),
        ]
    };
    vec![
        // Stack gauge and number gauge.
        ty(
            "t.refill",
            60.0,
            0.0,
            vec![eff("g.stacks", ResourceOp::Set(3))],
        ),
        ty(
            "t.dissipation",
            180.0,
            30.0,
            vec![eff("g.stacks", ResourceOp::Set(3))],
        ),
        stack_spender("t.soil", 30.0),
        stack_spender("t.indom", 30.0),
        stack_spender("t.excog", 45.0),
        stack_spender("t.lustrate", 1.0),
        MitigationType {
            primes: vec![Prime {
                targets: vec!["t.indom".into(), "t.excog".into()],
                effect: PrimeEffect::FreeCost,
                base_form_only: false,
            }],
            ..ty("t.recitation", 60.0, 15.0, vec![])
        },
        MitigationType {
            amount: Some(AmountRule {
                step: 10,
                min: 10,
                max: 100,
                default: 10,
            }),
            locked_out_by: vec!["t.dissipation".into()],
            ..ty(
                "t.union",
                3.0,
                0.0,
                vec![eff("g.faerie", ResourceOp::SpendAmount)],
            )
        },
        // Timer gauge that also charges before the pull.
        ty(
            "t.kerachole",
            30.0,
            15.0,
            vec![eff("g.gall", ResourceOp::Spend(1))],
        ),
        ty(
            "t.ixochole",
            30.0,
            0.0,
            vec![eff("g.gall", ResourceOp::Spend(1))],
        ),
        ty(
            "t.taurochole",
            45.0,
            15.0,
            vec![eff("g.gall", ResourceOp::Spend(1))],
        ),
        ty(
            "t.druochole",
            1.0,
            0.0,
            vec![eff("g.gall", ResourceOp::Spend(1))],
        ),
        ty(
            "t.rhizomata",
            90.0,
            0.0,
            vec![eff("g.gall", ResourceOp::Gain(1))],
        ),
        // Timer gauge from the pull on, feeding a second gauge.
        ty(
            "t.solace",
            2.5,
            0.0,
            vec![
                eff("g.lily", ResourceOp::Spend(1)),
                eff("g.blood", ResourceOp::Gain(1)),
            ],
        ),
        ty(
            "t.rapture",
            2.5,
            0.0,
            vec![
                eff("g.lily", ResourceOp::Spend(1)),
                eff("g.blood", ResourceOp::Gain(1)),
            ],
        ),
        ty(
            "t.misery",
            2.5,
            0.0,
            vec![eff("g.blood", ResourceOp::Spend(3))],
        ),
        // Cards: one draw entry that alternates between two hands.
        MitigationType {
            forms: vec![MitForm {
                when: FormRule::Alternate,
                name: "Umbral Draw".into(),
                icon: None,
                barrier: FormBarrier::Keep,
                cooldown_seconds: None,
                resource_effects: Some(set(0, 0, 1, 1)),
                wiki_url: None,
            }],
            ..ty("t.draw", 55.0, 0.0, set(1, 1, 0, 0))
        },
        ty(
            "t.the_arrow",
            1.0,
            15.0,
            vec![eff("g.arrow", ResourceOp::Spend(1))],
        ),
        ty(
            "t.the_spire",
            1.0,
            15.0,
            vec![eff("g.spire", ResourceOp::Spend(1))],
        ),
        ty(
            "t.the_bole",
            1.0,
            15.0,
            vec![eff("g.bole", ResourceOp::Spend(1))],
        ),
    ]
}

fn mit(id: &str, type_id: &str, slot: &str, effect_time: f64) -> MitigationInstance {
    MitigationInstance {
        id: id.into(),
        type_id: type_id.into(),
        player_slot_id: slot.into(),
        effect_time,
        ..Default::default()
    }
}

fn with_amount(m: MitigationInstance, amount: u32) -> MitigationInstance {
    MitigationInstance {
        amount: Some(amount),
        ..m
    }
}

fn timeline(roster: Roster, mits: Vec<MitigationInstance>, pre_pull: f64) -> TimelineFile {
    TimelineFile {
        schema_version: TIMELINE_SCHEMA_VERSION,
        kind: "timeline".into(),
        metadata: TimelineMetadata {
            name: "t".into(),
            boss_name: "b".into(),
            fight_duration_sec: 130.0,
            pre_pull_duration_sec: (pre_pull > 0.0).then_some(pre_pull),
            created_at: String::new(),
            updated_at: String::new(),
        },
        roster,
        boss_ability_types: vec![],
        boss_ability_instances: vec![],
        mitigation_instances: mits,
        phases: vec![],
        freeform_notes: vec![],
    }
}

struct Run {
    gauges: ResourceEvaluation,
    conflicts: Vec<Conflict>,
}

impl Run {
    /// (time, value) of every step of one gauge.
    fn steps(&self, slot_index: usize, resource: &str) -> Vec<(f64, u32)> {
        self.track(slot_index, resource)
            .steps
            .iter()
            .map(|s| (s.time, s.value))
            .collect()
    }

    fn track(&self, slot_index: usize, resource: &str) -> &GaugeTrack {
        self.gauges
            .track(slot_index, resource)
            .expect("the slot has that gauge")
    }

    fn short(&self, id: &str) -> Option<(&str, u32, u32)> {
        self.gauges
            .short
            .get(id)
            .map(|s| (s.resource.as_str(), s.needed, s.available))
    }

    fn message(&self, id: &str) -> Option<&str> {
        self.conflicts
            .iter()
            .find(|c| c.mit_instance_id() == Some(id))
            .map(Conflict::message)
    }
}

/// Resolve the casts, then evaluate the gauges, the way the evaluation does.
fn run_blocked(timeline: &TimelineFile, blocked: &HashSet<String>) -> Run {
    let types = types();
    let lk = lookup_in!(&types);
    let table = gauge_table();
    let gauges_of = gauges_in!(&table);
    let mits = &timeline.mitigation_instances;
    let resolution = resolve_casts(mits, &lk, &timeline.roster, blocked);
    let gauges = evaluate_resources(timeline, &lk, &gauges_of, &resolution, blocked);
    let conflicts = resource_conflicts(&HandCheck {
        timeline,
        lookup_mit_type: &lk,
        lookup_resources: &gauges_of,
        resolution: &resolution,
        gauges: &gauges,
        blocked,
    });
    Run { gauges, conflicts }
}

fn run(roster: Roster, mits: Vec<MitigationInstance>) -> Run {
    run_blocked(&timeline(roster, mits, 0.0), &HashSet::new())
}

fn sage_roster() -> Roster {
    with_slot_job(&standard_roster(), 3, Job::SGE.into())
}

fn ast_roster() -> Roster {
    with_slot_job(&standard_roster(), 3, Job::AST.into())
}

// ─── stacks: refill, spend, short, waived cost ──────────────────────────────

fn stack_plan() -> Vec<MitigationInstance> {
    vec![
        mit("refill", "t.refill", "s2", 1.0),
        mit("soil", "t.soil", "s2", 5.0),
        mit("indom", "t.indom", "s2", 10.0),
        mit("excog", "t.excog", "s2", 15.0),
        mit("lustrate", "t.lustrate", "s2", 20.0),
        mit("recitation", "t.recitation", "s2", 58.0),
        mit("excog2", "t.excog", "s2", 60.0),
        with_amount(mit("union30", "t.union", "s2", 70.0), 30),
        with_amount(mit("union20", "t.union", "s2", 80.0), 20),
    ]
}

#[test]
fn stacks_are_filled_spent_one_by_one_and_a_cast_without_one_is_short() {
    let out = run(standard_roster(), stack_plan());
    // The short cast at 20 and the free one at 60 leave the gauge at 0.
    assert_eq!(
        out.steps(2, "g.stacks"),
        [(0.0, 0), (1.0, 3), (5.0, 2), (10.0, 1), (15.0, 0)]
    );
    assert_eq!(out.short("lustrate"), Some(("g.stacks", 1, 0)));
    assert_eq!(
        out.message("lustrate"),
        Some("Not enough Stacks: needs 1, has 0")
    );
    assert!(out.short("excog2").is_none());
    assert_eq!(
        out.gauges.free,
        HashSet::from(["excog2".to_string()]),
        "only the primed cast is free"
    );

    let track = out.track(2, "g.stacks");
    assert_eq!(track.steps[0].cause, GaugeCause::Start);
    assert_eq!(
        track.steps[1].cause,
        GaugeCause::Cast {
            instance_id: "refill".into(),
            delta: 3,
            wasted: 0
        }
    );
    assert_eq!(
        track.steps[2].cause,
        GaugeCause::Cast {
            instance_id: "soil".into(),
            delta: -1,
            wasted: 0
        }
    );
}

#[test]
fn every_spender_feeds_the_number_gauge_also_the_free_one_but_not_the_short_one() {
    let out = run(standard_roster(), stack_plan());
    // +10 at 5, 10, 15; nothing at 20 (short); +10 at 60 (free); -30 at 70.
    assert_eq!(
        out.steps(2, "g.faerie"),
        [
            (0.0, 0),
            (5.0, 10),
            (10.0, 20),
            (15.0, 30),
            (60.0, 40),
            (70.0, 10)
        ]
    );
    assert!(out.short("union30").is_none());
    assert_eq!(out.short("union20"), Some(("g.faerie", 20, 10)));
    assert_eq!(
        out.message("union20"),
        Some("Not enough Faerie: needs 20, has 10")
    );
    let ids: Vec<Option<&str>> = out.conflicts.iter().map(|c| c.mit_instance_id()).collect();
    assert_eq!(ids, [Some("lustrate"), Some("union20")]);
    assert!(out.conflicts.iter().all(|c| c.kind() == "resource_short"));
    assert!(out.conflicts.iter().all(|c| !c.is_blocking()));
}

#[test]
fn a_gain_is_skipped_while_its_not_during_type_is_active() {
    // The drain window runs 3 to 33: the gains at 5, 10 and 15 are skipped, the
    // one at 60 is not. Its own fill at 3 finds the stacks already full.
    let mut mits = stack_plan();
    mits.push(mit("dissipation", "t.dissipation", "s2", 3.0));
    let out = run(standard_roster(), mits);
    assert_eq!(out.steps(2, "g.faerie"), [(0.0, 0), (60.0, 10)]);
    assert_eq!(out.track(2, "g.faerie").value_at(130.0), 10);
    assert_eq!(out.track(2, "g.stacks").value_at(3.0), 3);
    assert_eq!(
        out.steps(2, "g.stacks"),
        [(0.0, 0), (1.0, 3), (5.0, 2), (10.0, 1), (15.0, 0)]
    );
    // With 10 in the gauge both drains are short now.
    assert_eq!(out.short("union30"), Some(("g.faerie", 30, 10)));
    assert_eq!(out.short("union20"), Some(("g.faerie", 20, 10)));
}

#[test]
fn a_fill_sets_the_exact_value_from_anywhere() {
    let out = run(
        standard_roster(),
        vec![
            mit("soil", "t.soil", "s2", 2.0),
            mit("dissipation", "t.dissipation", "s2", 40.0),
            mit("soil2", "t.soil", "s2", 80.0),
            mit("refill", "t.refill", "s2", 90.0),
        ],
    );
    assert_eq!(out.short("soil"), Some(("g.stacks", 1, 0)));
    assert_eq!(
        out.steps(2, "g.stacks"),
        [(0.0, 0), (40.0, 3), (80.0, 2), (90.0, 3)]
    );
    assert_eq!(
        out.track(2, "g.stacks").steps[3].cause,
        GaugeCause::Cast {
            instance_id: "refill".into(),
            delta: 1,
            wasted: 0
        }
    );
}

// ─── timers ─────────────────────────────────────────────────────────────────

fn gall_plan() -> Vec<MitigationInstance> {
    vec![
        mit("k", "t.kerachole", "s3", 0.0),
        mit("i", "t.ixochole", "s3", 5.0),
        mit("t", "t.taurochole", "s3", 10.0),
        mit("d1", "t.druochole", "s3", 21.0),
        mit("d2", "t.druochole", "s3", 25.0),
        mit("k2", "t.kerachole", "s3", 100.0),
    ]
}

#[test]
fn a_timer_ticks_only_below_the_maximum_and_restarts_at_the_next_spend() {
    let out = run(sage_roster(), gall_plan());
    assert_eq!(
        out.steps(3, "g.gall"),
        [
            (0.0, 3),
            (0.0, 2), // the timer starts here
            (5.0, 1),
            (10.0, 0),
            (20.0, 1),
            (21.0, 0),
            (40.0, 1),
            (60.0, 2),
            (80.0, 3), // full: the timer stops
            (100.0, 2),
            (120.0, 3),
        ]
    );
    assert_eq!(out.short("d1"), None);
    assert_eq!(out.short("d2"), Some(("g.gall", 1, 0)));
    assert_eq!(out.track(3, "g.gall").steps[4].cause, GaugeCause::Timer);
    // 130 is the end of the fight: no tick is listed past it.
    assert_eq!(out.track(3, "g.gall").value_at(130.0), 3);
}

#[test]
fn a_gain_between_two_ticks_leaves_the_timer_running() {
    let mut mits = gall_plan();
    mits.push(mit("r", "t.rhizomata", "s3", 22.0));
    let out = run(sage_roster(), mits);
    assert_eq!(
        out.steps(3, "g.gall"),
        [
            (0.0, 3),
            (0.0, 2),
            (5.0, 1),
            (10.0, 0),
            (20.0, 1),
            (21.0, 0),
            (22.0, 1),
            (25.0, 0),
            (40.0, 1),
            (60.0, 2),
            (80.0, 3),
            (100.0, 2),
            (120.0, 3),
        ]
    );
    assert!(out.gauges.short.is_empty());
}

#[test]
fn a_tick_due_at_the_time_of_a_cast_comes_before_the_cast() {
    // Three spends at 0, 1, 2 empty the gauge; the tick at 20 pays for the cast at 20.
    let out = run(
        sage_roster(),
        vec![
            mit("a", "t.druochole", "s3", 0.0),
            mit("b", "t.druochole", "s3", 1.0),
            mit("c", "t.druochole", "s3", 2.0),
            mit("d", "t.druochole", "s3", 20.0),
        ],
    );
    assert!(out.gauges.short.is_empty());
    assert_eq!(
        out.steps(3, "g.gall"),
        [
            (0.0, 3),
            (0.0, 2),
            (1.0, 1),
            (2.0, 0),
            (20.0, 1),
            (20.0, 0),
            (40.0, 1),
            (60.0, 2),
            (80.0, 3)
        ]
    );
}

#[test]
fn a_gain_at_the_maximum_is_wasted_and_a_gain_to_the_maximum_stops_the_timer() {
    let out = run(
        sage_roster(),
        vec![
            mit("r", "t.rhizomata", "s3", 5.0),
            mit("k", "t.kerachole", "s3", 30.0),
            mit("r2", "t.rhizomata", "s3", 35.0),
            mit("i", "t.ixochole", "s3", 70.0),
        ],
    );
    assert!(out.gauges.short.is_empty());
    // Refilled at 35, so the tick that was due at 50 never comes; the timer
    // starts again at 70.
    assert_eq!(
        out.steps(3, "g.gall"),
        [
            (0.0, 3),
            (5.0, 3),
            (30.0, 2),
            (35.0, 3),
            (70.0, 2),
            (90.0, 3)
        ]
    );
    assert_eq!(
        out.track(3, "g.gall").steps[1].cause,
        GaugeCause::Cast {
            instance_id: "r".into(),
            delta: 0,
            wasted: 1
        }
    );
}

#[test]
fn two_gauges_move_together_and_the_big_spender_needs_the_second_one_full() {
    let out = run(
        standard_roster(),
        vec![
            mit("m1", "t.misery", "s3", 0.0),
            mit("r", "t.rapture", "s3", 3.0),
            mit("s1", "t.solace", "s3", 30.0),
            mit("s2", "t.solace", "s3", 33.0),
            mit("m2", "t.misery", "s3", 40.0),
            mit("m3", "t.misery", "s3", 45.0),
        ],
    );
    assert_eq!(
        out.steps(3, "g.lily"),
        [
            (0.0, 3),
            (3.0, 2),  // timer from 3
            (23.0, 3), // full
            (30.0, 2), // timer from 30
            (33.0, 1),
            (50.0, 2),
            (70.0, 3),
        ]
    );
    assert_eq!(
        out.steps(3, "g.blood"),
        [
            (0.0, 3),
            (0.0, 0),
            (3.0, 1),
            (30.0, 2),
            (33.0, 3),
            (40.0, 0)
        ]
    );
    assert_eq!(out.short("m3"), Some(("g.blood", 3, 0)));
    assert_eq!(
        out.message("m3"),
        Some("Not enough Blood Lily: needs 3, has 0")
    );
    assert_eq!(out.gauges.short.len(), 1);
}

#[test]
fn a_timer_counts_time_before_the_pull_only_when_it_may() {
    // 15s of pre-pull. Both gauges drop below their maximum at -10.
    let sage = run_blocked(
        &timeline(
            sage_roster(),
            vec![mit("k", "t.kerachole", "s3", -10.0)],
            15.0,
        ),
        &HashSet::new(),
    );
    assert_eq!(sage.steps(3, "g.gall"), [(-15.0, 3), (-10.0, 2), (10.0, 3)]);

    let white = run_blocked(
        &timeline(
            standard_roster(),
            vec![mit("r", "t.rapture", "s3", -10.0)],
            15.0,
        ),
        &HashSet::new(),
    );
    assert_eq!(
        white.steps(3, "g.lily"),
        [(-15.0, 3), (-10.0, 2), (20.0, 3)]
    );
}

#[test]
fn a_gauge_that_starts_below_its_maximum_ticks_from_the_start() {
    let table = vec![vec![
        ResourceDef {
            timer: every_20s(false),
            ..def("g.early", "Early", Job::WHM, 2, 0)
        },
        ResourceDef {
            timer: every_20s(true),
            ..def("g.pull", "Pull", Job::WHM, 2, 1)
        },
    ]];
    let gauges_of = gauges_in!(&table);
    let types = types();
    let lk = lookup_in!(&types);
    let tl = timeline(standard_roster(), vec![], 15.0);
    let out = evaluate_resources(
        &tl,
        &lk,
        &gauges_of,
        &CastResolution::default(),
        &HashSet::new(),
    );
    let steps = |resource: &str| -> Vec<(f64, u32)> {
        out.track(3, resource)
            .expect("track")
            .steps
            .iter()
            .map(|s| (s.time, s.value))
            .collect()
    };
    assert_eq!(steps("g.early"), [(-15.0, 0), (5.0, 1), (25.0, 2)]);
    assert_eq!(steps("g.pull"), [(-15.0, 1), (20.0, 2)]);
}

// ─── cards ──────────────────────────────────────────────────────────────────

#[test]
fn a_card_is_held_from_its_draw_until_it_is_played_or_the_next_draw() {
    let out = run(
        ast_roster(),
        vec![
            mit("a0", "t.the_arrow", "s3", 3.0),
            mit("draw1", "t.draw", "s3", 5.0),
            mit("a1", "t.the_arrow", "s3", 10.0),
            mit("a2", "t.the_arrow", "s3", 20.0),
            mit("draw2", "t.draw", "s3", 60.0),
            mit("b", "t.the_bole", "s3", 62.0),
            mit("s", "t.the_spire", "s3", 65.0),
        ],
    );
    assert_eq!(out.steps(3, "g.arrow"), [(0.0, 0), (5.0, 1), (10.0, 0)]);
    // Never played: the second draw clears it.
    assert_eq!(out.steps(3, "g.spire"), [(0.0, 0), (5.0, 1), (60.0, 0)]);
    assert_eq!(out.steps(3, "g.bole"), [(0.0, 0), (60.0, 1), (62.0, 0)]);
    assert_eq!(out.steps(3, "g.ewer"), [(0.0, 0), (60.0, 1)]);

    assert_eq!(out.short("a0"), Some(("g.arrow", 1, 0)));
    assert_eq!(out.short("a1"), None);
    assert_eq!(out.short("a2"), Some(("g.arrow", 1, 0)));
    assert_eq!(out.short("b"), None);
    assert_eq!(out.short("s"), Some(("g.spire", 1, 0)));
    assert_eq!(out.message("a0"), Some("The Arrow is not held"));
    assert_eq!(out.message("s"), Some("The Spire is not held"));
    assert_eq!(out.conflicts.len(), 3);
}

#[test]
fn the_other_first_draw_starts_with_the_first_hand_held() {
    let mut roster = ast_roster();
    roster[3].first_draw = Some(FirstDraw::Umbral);
    let out = run(
        roster,
        vec![
            mit("a0", "t.the_arrow", "s3", 3.0),
            mit("draw1", "t.draw", "s3", 5.0),
            mit("b", "t.the_bole", "s3", 8.0),
        ],
    );
    assert!(out.gauges.short.is_empty());
    assert_eq!(out.steps(3, "g.arrow"), [(0.0, 1), (3.0, 0)]);
    // The first draw is the second hand: it clears the unplayed card.
    assert_eq!(out.steps(3, "g.spire"), [(0.0, 1), (5.0, 0)]);
    assert_eq!(out.steps(3, "g.bole"), [(0.0, 0), (5.0, 1), (8.0, 0)]);
    assert_eq!(out.steps(3, "g.ewer"), [(0.0, 0), (5.0, 1)]);
}

// ─── blocked casts, amounts, tracks ─────────────────────────────────────────

#[test]
fn a_blocked_spender_spends_nothing() {
    let mits = vec![
        mit("refill", "t.refill", "s2", 1.0),
        mit("soil", "t.soil", "s2", 5.0),
    ];
    // Blocked before the resolution (for example an orphan).
    let blocked = HashSet::from(["soil".to_string()]);
    let out = run_blocked(&timeline(standard_roster(), mits, 0.0), &blocked);
    assert_eq!(out.steps(2, "g.stacks"), [(0.0, 0), (1.0, 3)]);
    assert_eq!(out.steps(2, "g.faerie"), [(0.0, 0)]);

    // Blocked by the resolution: the drain is locked out from 3 to 33.
    let out = run(
        standard_roster(),
        vec![
            mit("soil", "t.soil", "s2", 2.0),
            mit("dissipation", "t.dissipation", "s2", 3.0),
            mit("union", "t.union", "s2", 10.0),
        ],
    );
    assert_eq!(out.short("soil"), Some(("g.stacks", 1, 0)));
    assert_eq!(out.short("union"), None, "a blocked cast is not short");
    assert_eq!(out.steps(2, "g.faerie"), [(0.0, 0)]);
}

#[test]
fn an_amount_follows_the_type_s_rule() {
    let types = types();
    let union = types.iter().find(|t| t.id == "t.union").expect("fixture");
    let soil = types.iter().find(|t| t.id == "t.soil").expect("fixture");
    let placed = |amount: Option<u32>| MitigationInstance {
        amount,
        ..mit("u", "t.union", "s2", 0.0)
    };
    assert_eq!(instance_amount(union, None), Some(10));
    assert_eq!(instance_amount(union, Some(&placed(None))), Some(10));
    assert_eq!(instance_amount(union, Some(&placed(Some(30)))), Some(30));
    assert_eq!(instance_amount(union, Some(&placed(Some(37)))), Some(30));
    assert_eq!(instance_amount(union, Some(&placed(Some(4)))), Some(10));
    assert_eq!(instance_amount(union, Some(&placed(Some(250)))), Some(100));
    // A stray amount on a type without a rule is ignored.
    assert_eq!(instance_amount(soil, Some(&placed(Some(30)))), None);
}

#[test]
fn a_stray_amount_is_spent_as_the_rule_reads_it() {
    // 60 in the gauge; 37 counts as 30.
    let table = vec![vec![ResourceDef {
        display: GaugeDisplay::Number,
        ..def("g.faerie", "Faerie", Job::SCH, 100, 60)
    }]];
    let gauges_of = gauges_in!(&table);
    let types = types();
    let lk = lookup_in!(&types);
    let tl = timeline(
        standard_roster(),
        vec![
            with_amount(mit("u1", "t.union", "s2", 5.0), 37),
            mit("u2", "t.union", "s2", 10.0),
        ],
        0.0,
    );
    let none = HashSet::new();
    let resolution = resolve_casts(&tl.mitigation_instances, &lk, &tl.roster, &none);
    let out = evaluate_resources(&tl, &lk, &gauges_of, &resolution, &none);
    let track = out.track(2, "g.faerie").expect("track");
    assert_eq!(track.value_at(5.0), 30);
    assert_eq!(track.value_at(10.0), 20, "no amount: the default of 10");
    assert_eq!(track.value_at(4.0), 60);
    assert_eq!(track.value_at(-1.0), 60);
}

#[test]
fn every_slot_with_a_gauge_gets_its_own_tracks_in_roster_order() {
    // Two slots of the same job, one of another, each with its own casts.
    let roster = with_slot_job(&sage_roster(), 5, Job::SCH.into());
    let out = run(
        roster,
        vec![
            mit("refill", "t.refill", "s5", 4.0),
            mit("k", "t.kerachole", "s3", 50.0),
            // A gauge the caster's job does not have: ignored.
            mit("stray", "t.kerachole", "s2", 6.0),
        ],
    );
    let order: Vec<(usize, &str)> = out
        .gauges
        .tracks
        .iter()
        .map(|t| (t.slot_index, t.resource.as_str()))
        .collect();
    assert_eq!(
        order,
        [
            (2, "g.stacks"),
            (2, "g.faerie"),
            (3, "g.gall"),
            (5, "g.stacks"),
            (5, "g.faerie")
        ]
    );
    assert_eq!(out.steps(2, "g.stacks"), [(0.0, 0)]);
    assert_eq!(out.steps(5, "g.stacks"), [(0.0, 0), (4.0, 3)]);
    assert_eq!(out.steps(3, "g.gall"), [(0.0, 3), (50.0, 2), (70.0, 3)]);
    assert!(out.gauges.short.is_empty() && out.conflicts.is_empty());
}

#[test]
fn the_not_in_hand_message_names_the_card_and_the_reason() {
    let name = "The Bole";
    assert_eq!(
        not_in_hand_message(name, &NotInHand::NothingDrawn),
        "The Bole is not in hand: nothing drawn yet"
    );
    assert_eq!(
        not_in_hand_message(
            name,
            &NotInHand::OtherDraw {
                at: -5.0,
                draw_name: "Umbral Draw".into()
            }
        ),
        "The Bole is not in hand: the draw at -0:05 was Umbral Draw"
    );
    assert_eq!(
        not_in_hand_message(
            name,
            &NotInHand::PullHand {
                holding: vec!["The Arrow".into(), "The Spire".into()]
            }
        ),
        "The Bole is not in hand: you pull holding The Arrow and The Spire (Umbral first)"
    );
    assert_eq!(
        not_in_hand_message(name, &NotInHand::AlreadyPlayed { at: 61.4 }),
        "The Bole is not in hand: already played at 1:01"
    );
}

#[test]
fn in_hand_spans_are_the_stretches_the_value_is_one_or_more() {
    let step = |time, value| GaugeStep {
        time,
        value,
        cause: GaugeCause::Start,
    };
    let track = GaugeTrack {
        resource: "g.card".into(),
        slot_index: 0,
        steps: vec![step(0.0, 0), step(10.0, 1), step(20.0, 0), step(30.0, 1)],
    };
    assert_eq!(in_hand_spans(&track, 100.0), [(10.0, 20.0), (30.0, 100.0)]);
    assert_eq!(in_hand_spans(&track, 25.0), [(10.0, 20.0)]);
}
