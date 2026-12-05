//! The gauge sub-lanes of a player lane: which lanes a job has, and what each one
//! draws.
//!
//! | Function | What |
//! |---|---|
//! | [`gauge_lanes`] | the lanes of a job from its gauge table: one per gauge, one per card group |
//! | [`gauge_lanes_for_job`] | the same over the bundled table |
//! | [`gauge_lane_content`] | the drawn cells and the short-on-a-gauge markers of one lane of one slot |
//!
//! A lane's cells come straight from the slot's gauge tracks: one cell at every
//! change point, holding the value from there to the next cell. Changes that happen
//! at the same second share one cell. The canvas draws the cells; this module only
//! decides what each one shows and says.

use std::collections::HashMap;

use crate::data::mit_library::mit_library;
use crate::data::resources::resources_for_job;
use crate::domain::cast_resolution::{resolved_form, CastResolution};
use crate::domain::damage::MitTypeLookup;
use crate::domain::resources::{GaugeCause, GaugeTrack, ResourceEvaluation};
use crate::domain::types::{
    DrawKind, GaugeDisplay, GaugeTone, Job, MitigationInstance, ResourceDef, TimelineFile,
};
use crate::logic::timeline_constants::seconds_to_timecode;

/// Prefix of a gauge's id in the stored Mit lane layout.
pub const GAUGE_LAYOUT_PREFIX: &str = "gauge:";

/// The gauge that is drawn as a bloom, and labelled with what it unlocks, while full.
const BLOOD_LILY_ID: &str = "whm.blood_lily";

/// The icon of the lane that shows the cards: the Draw.
const CARDS_LANE_ICON: &str = "draw";

/// What a lane draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GaugeKind {
    /// `max` small pips.
    Pips { max: u32 },
    /// The number, out of `max`.
    Number { max: u32 },
    /// The cards in hand.
    Cards,
}

/// One gauge sub-lane of a job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GaugeLaneDef {
    /// The entry id in the stored Mit lane layout: `gauge:<resource id>`, or
    /// `gauge:<group>` for a lane that shows a group of cards.
    pub layout_id: String,
    /// The label.
    pub name: String,
    pub kind: GaugeKind,
    /// `ResourceDef.id` of every gauge the lane shows, in table order.
    pub resources: Vec<String>,
    /// Display name of each of `resources`.
    pub resource_names: Vec<String>,
    /// The letter of each of `resources` (cards only; empty otherwise).
    pub letters: Vec<String>,
    /// Asset key of the lane's icon under `assets/mits`.
    pub icon: String,
    /// The colour family of the lane.
    pub tone: GaugeTone,
    /// The icon of each of `resources` (cards only; empty otherwise).
    pub icons: Vec<String>,
    /// The draw that puts each of `resources` in hand (cards only; empty otherwise).
    pub card_draws: Vec<Option<DrawKind>>,
}

/// The lanes for a gauge table: one per gauge, except that the gauges of a group
/// (the cards) share one. Table order.
pub fn gauge_lanes(defs: &[ResourceDef]) -> Vec<GaugeLaneDef> {
    let mut lanes: Vec<GaugeLaneDef> = Vec::new();
    for def in defs {
        match &def.display {
            GaugeDisplay::Flag { group, letter } => {
                let layout_id = format!("{GAUGE_LAYOUT_PREFIX}{group}");
                let lane = match lanes.iter().position(|l| l.layout_id == layout_id) {
                    Some(i) => &mut lanes[i],
                    None => {
                        lanes.push(GaugeLaneDef {
                            layout_id,
                            name: group_label(group),
                            kind: GaugeKind::Cards,
                            resources: Vec::new(),
                            resource_names: Vec::new(),
                            letters: Vec::new(),
                            icon: CARDS_LANE_ICON.to_string(),
                            tone: GaugeTone::Default,
                            icons: Vec::new(),
                            card_draws: Vec::new(),
                        });
                        lanes.last_mut().expect("just pushed")
                    }
                };
                lane.resources.push(def.id.clone());
                lane.resource_names.push(def.name.clone());
                lane.letters.push(letter.clone());
                lane.icons.push(def.icon.clone());
                lane.card_draws.push(def.card_draw);
            }
            display => lanes.push(GaugeLaneDef {
                layout_id: format!("{GAUGE_LAYOUT_PREFIX}{}", def.id),
                name: def.name.clone(),
                kind: match display {
                    GaugeDisplay::Number => GaugeKind::Number { max: def.max },
                    _ => GaugeKind::Pips { max: def.max },
                },
                resources: vec![def.id.clone()],
                resource_names: vec![def.name.clone()],
                letters: Vec::new(),
                icon: def.icon.clone(),
                tone: def.tone,
                icons: Vec::new(),
                card_draws: Vec::new(),
            }),
        }
    }
    lanes
}

/// `"ast.cards"` -> `"Cards"`: the last part of the group id, capitalised.
fn group_label(group: &str) -> String {
    let word = group.rsplit('.').next().unwrap_or(group);
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The gauge lanes of a job (none for a job without gauges). A gauge that shares its
/// name with an action of the job (the Scholar's Aetherflow) reads `Aetherflow stacks`
/// so the two lanes cannot be mistaken for each other.
pub fn gauge_lanes_for_job(job: Job) -> Vec<GaugeLaneDef> {
    let mut lanes = gauge_lanes(resources_for_job(job));
    for lane in &mut lanes {
        if mit_library()
            .iter()
            .any(|m| m.job == job && m.name == lane.name)
        {
            lane.name = format!("{} stacks", lane.name);
        }
    }
    lanes
}

/// What a cell draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GaugeShape {
    /// The first `filled` of `max` pips are filled. `bloom`: the full Blood Lily,
    /// drawn as one bloom with its label.
    Pips {
        filled: u32,
        max: u32,
        bloom: bool,
    },
    Number(u32),
    /// The cards of one draw, each held or not. `draw`: the kind of the hand (after
    /// both cards were played, of the draw that gave them); `None` before any draw.
    Hand {
        draw: Option<DrawKind>,
        cards: Vec<HandCard>,
    },
}

/// One card of a hand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandCard {
    pub name: String,
    /// Asset key of the card's icon under `assets/mits`.
    pub icon: String,
    /// Drawn and not yet played (or thrown away by the next draw).
    pub in_hand: bool,
}

/// One change point of a lane; the shape holds until the next cell.
#[derive(Clone, Debug, PartialEq)]
pub struct GaugeCell {
    pub time: f64,
    pub shape: GaugeShape,
    /// The value changed by a timer tick only (no cast at this second).
    pub timer: bool,
    /// A gain at this second did not fit under the maximum.
    pub wasted: bool,
    /// How full the gauge is, 0 to 1 (the share of the cards in hand for a hand).
    pub level: f64,
    /// The hover text.
    pub tooltip: String,
}

/// A cast that needed more than the gauge held.
#[derive(Clone, Debug, PartialEq)]
pub struct GaugeShortMark {
    pub time: f64,
    pub instance_id: String,
    pub tooltip: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GaugeLaneContent {
    /// In time order; the first one is the start of the timeline.
    pub cells: Vec<GaugeCell>,
    /// In time order.
    pub shorts: Vec<GaugeShortMark>,
}

/// What the cast of one instance is called: its resolved form, else its type.
fn cast_name(
    instance_id: &str,
    by_id: &HashMap<&str, &MitigationInstance>,
    lookup: MitTypeLookup<'_>,
    resolution: &CastResolution,
) -> String {
    let Some(inst) = by_id.get(instance_id) else {
        return instance_id.to_string();
    };
    match lookup(&inst.type_id) {
        Some(ty) => resolved_form(ty, resolution.get(instance_id))
            .map_or_else(|| ty.name.clone(), |form| form.name.clone()),
        None => inst.type_id.clone(),
    }
}

/// One entry of a cell's cause text: a cast with what it changed, and the timer or
/// the start.
enum Cause {
    Start,
    Timer,
    Cast {
        instance_id: String,
        delta: i32,
        wasted: u32,
    },
}

fn cause_text(
    cause: &Cause,
    with_delta: bool,
    by_id: &HashMap<&str, &MitigationInstance>,
    lookup: MitTypeLookup<'_>,
    resolution: &CastResolution,
) -> String {
    match cause {
        Cause::Start => "start".to_string(),
        Cause::Timer => "timer".to_string(),
        Cause::Cast {
            instance_id,
            delta,
            wasted,
        } => {
            let name = cast_name(instance_id, by_id, lookup, resolution);
            let mut parts: Vec<String> = Vec::new();
            if with_delta && *delta != 0 {
                parts.push(format!("{delta:+}"));
            }
            if *wasted > 0 {
                parts.push(format!("{wasted} wasted"));
            }
            if parts.is_empty() {
                name
            } else {
                format!("{name} ({})", parts.join(", "))
            }
        }
    }
}

/// `value` out of `max` as 0 to 1.
fn level_of(value: u32, max: u32) -> f64 {
    if max == 0 {
        0.0
    } else {
        (f64::from(value) / f64::from(max)).clamp(0.0, 1.0)
    }
}

/// The hand the cards show at `time`. Its kind is the draw that last put a card in
/// hand (a rise of a card's gauge), so it stays after both cards were played; with no
/// card ever in hand there is no kind and no card to show. A lane whose gauges name no
/// draw shows all of its cards.
fn hand_shape(lane: &GaugeLaneDef, tracks: &[Option<&GaugeTrack>], time: f64) -> GaugeShape {
    let draw_of = |i: usize| lane.card_draws.get(i).copied().flatten();
    let mut last: Option<(f64, DrawKind)> = None;
    for (i, track) in tracks.iter().enumerate() {
        let (Some(track), Some(kind)) = (track, draw_of(i)) else {
            continue;
        };
        let mut before = 0;
        for step in track.steps.iter().take_while(|s| s.time <= time) {
            if step.value > before && last.is_none_or(|(at, _)| step.time >= at) {
                last = Some((step.time, kind));
            }
            before = step.value;
        }
    }
    let draw = last.map(|(_, kind)| kind);
    let named = lane.card_draws.iter().any(Option::is_some);
    let cards = (0..lane.resources.len())
        .filter(|&i| !named || (draw.is_some() && draw_of(i) == draw))
        .map(|i| HandCard {
            name: lane.resource_names[i].clone(),
            icon: lane.icons.get(i).cloned().unwrap_or_default(),
            in_hand: tracks[i].is_some_and(|t| t.value_at(time) >= 1),
        })
        .collect();
    GaugeShape::Hand { draw, cards }
}

/// The hover text of a hand cell: what happened, what is in hand now, and what a draw
/// threw away. "Astral Draw at 0:02: The Arrow, The Spire in hand".
#[allow(clippy::too_many_arguments)]
fn hand_tooltip(
    lane: &GaugeLaneDef,
    tracks: &[Option<&GaugeTrack>],
    causes: &[Cause],
    group: &[(f64, usize, &GaugeCause)],
    cards: &[HandCard],
    time: f64,
    by_id: &HashMap<&str, &MitigationInstance>,
    lookup: MitTypeLookup<'_>,
    resolution: &CastResolution,
) -> String {
    // The cards that left their gauge at this second: played by their own cast, or
    // thrown away by another cast (the next draw).
    let mut played: Vec<&str> = Vec::new();
    let mut discarded: Vec<&str> = Vec::new();
    for (_, i, cause) in group {
        let GaugeCause::Cast { instance_id, .. } = cause else {
            continue;
        };
        let Some(track) = tracks[*i] else { continue };
        let before = track
            .steps
            .iter()
            .rev()
            .find(|s| s.time < time)
            .map_or(0, |s| s.value);
        if before == 0 || track.value_at(time) > 0 {
            continue;
        }
        let name = lane.resource_names[*i].as_str();
        if cast_name(instance_id, by_id, lookup, resolution) == name {
            played.push(name);
        } else {
            discarded.push(name);
        }
    }

    let has_cast = causes.iter().any(|c| matches!(c, Cause::Cast { .. }));
    let what: Vec<String> = causes
        .iter()
        .filter_map(|c| match c {
            Cause::Start if has_cast => None,
            Cause::Start => Some("At the start".to_string()),
            Cause::Timer => None,
            Cause::Cast { instance_id, .. } => {
                let name = cast_name(instance_id, by_id, lookup, resolution);
                Some(if played.contains(&name.as_str()) {
                    format!("{name} played")
                } else {
                    name
                })
            }
        })
        .collect();
    let held: Vec<&str> = cards
        .iter()
        .filter(|c| c.in_hand)
        .map(|c| c.name.as_str())
        .collect();
    let hand = if held.is_empty() {
        "no card in hand".to_string()
    } else {
        format!("{} in hand", held.join(", "))
    };
    let mut text = if has_cast {
        format!(
            "{} at {}: {hand}",
            what.join(", "),
            seconds_to_timecode(time)
        )
    } else {
        format!("{}: {hand}", what.join(", "))
    };
    if !discarded.is_empty() {
        text.push_str(&format!("; {} discarded", discarded.join(", ")));
    }
    text
}

/// The cells and the short markers of `lane` for the slot at `slot_index`.
///
/// `gauges` is the evaluation's gauge result; `resolution` and `lookup` give the
/// names of the casts that moved a gauge (a cast that took a form is named after it).
pub fn gauge_lane_content(
    lane: &GaugeLaneDef,
    slot_index: usize,
    timeline: &TimelineFile,
    gauges: &ResourceEvaluation,
    resolution: &CastResolution,
    lookup: MitTypeLookup<'_>,
) -> GaugeLaneContent {
    // Every gauge of the lane with its place in `lane.resources`.
    let tracks: Vec<(usize, &GaugeTrack)> = lane
        .resources
        .iter()
        .enumerate()
        .filter_map(|(i, id)| gauges.track(slot_index, id).map(|track| (i, track)))
        .collect();
    let by_id: HashMap<&str, &MitigationInstance> = timeline
        .mitigation_instances
        .iter()
        .map(|m| (m.id.as_str(), m))
        .collect();
    let with_delta = !matches!(lane.kind, GaugeKind::Cards);
    let card_tracks: Vec<Option<&GaugeTrack>> = lane
        .resources
        .iter()
        .map(|id| gauges.track(slot_index, id))
        .collect();

    // Every change point of every gauge of the lane, in time order (equal times keep
    // table order). The index is the gauge's place in `lane.resources`.
    let mut points: Vec<(f64, usize, &GaugeCause)> = tracks
        .iter()
        .flat_map(|(i, track)| track.steps.iter().map(move |s| (s.time, *i, &s.cause)))
        .collect();
    points.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut cells: Vec<GaugeCell> = Vec::new();
    let mut i = 0;
    while i < points.len() {
        let time = points[i].0;
        let end = points[i..]
            .iter()
            .position(|p| p.0 != time)
            .map_or(points.len(), |n| i + n);
        let group = &points[i..end];
        i = end;

        // Causes at this second, one per cast (a cast that moved several cards counts
        // once, with the sum of what it changed).
        let mut causes: Vec<Cause> = Vec::new();
        for (_, _, cause) in group {
            match cause {
                GaugeCause::Start if causes.iter().any(|c| matches!(c, Cause::Start)) => {}
                GaugeCause::Timer if causes.iter().any(|c| matches!(c, Cause::Timer)) => {}
                GaugeCause::Start => causes.push(Cause::Start),
                GaugeCause::Timer => causes.push(Cause::Timer),
                GaugeCause::Cast {
                    instance_id,
                    delta,
                    wasted,
                } => {
                    let same = causes.iter_mut().find_map(|c| match c {
                        Cause::Cast {
                            instance_id: id,
                            delta: d,
                            wasted: w,
                        } if id == instance_id => Some((d, w)),
                        _ => None,
                    });
                    match same {
                        Some((d, w)) => {
                            *d += delta;
                            *w += wasted;
                        }
                        None => causes.push(Cause::Cast {
                            instance_id: instance_id.clone(),
                            delta: *delta,
                            wasted: *wasted,
                        }),
                    }
                }
            }
        }
        let timer = causes.iter().all(|c| matches!(c, Cause::Timer));
        let wasted = causes
            .iter()
            .any(|c| matches!(c, Cause::Cast { wasted, .. } if *wasted > 0));

        let first_value = || tracks.first().map_or(0, |(_, t)| t.value_at(time));
        let (shape, level) = match &lane.kind {
            GaugeKind::Pips { max } => {
                let filled = first_value();
                (
                    GaugeShape::Pips {
                        filled,
                        max: *max,
                        bloom: filled >= *max
                            && lane.resources.first().is_some_and(|id| id == BLOOD_LILY_ID),
                    },
                    level_of(filled, *max),
                )
            }
            GaugeKind::Number { max } => {
                let value = first_value();
                (GaugeShape::Number(value), level_of(value, *max))
            }
            GaugeKind::Cards => {
                let shape = hand_shape(lane, &card_tracks, time);
                let level = match &shape {
                    GaugeShape::Hand { cards, .. } => level_of(
                        cards.iter().filter(|c| c.in_hand).count() as u32,
                        cards.len() as u32,
                    ),
                    _ => 0.0,
                };
                (shape, level)
            }
        };
        let spent_text = || {
            let spenders: Vec<String> = causes
                .iter()
                .filter_map(|c| match c {
                    Cause::Cast {
                        instance_id, delta, ..
                    } if *delta < 0 => Some(cast_name(instance_id, &by_id, lookup, resolution)),
                    _ => None,
                })
                .collect();
            (!spenders.is_empty()).then(|| spenders.join(", "))
        };
        let tooltip = match &shape {
            GaugeShape::Hand { cards, .. } => hand_tooltip(
                lane,
                &card_tracks,
                &causes,
                group,
                cards,
                time,
                &by_id,
                lookup,
                resolution,
            ),
            shape => {
                let value_text = match shape {
                    GaugeShape::Pips { filled, max, .. } => format!("{filled} / {max}"),
                    GaugeShape::Number(n) => n.to_string(),
                    GaugeShape::Hand { .. } => unreachable!("handled above"),
                };
                match (lane.tone, spent_text()) {
                    (GaugeTone::Blood, Some(spenders)) => format!(
                        "{spenders} at {} spent the {} ({value_text} left)",
                        seconds_to_timecode(time),
                        lane.name
                    ),
                    _ => {
                        let cause_text: Vec<String> = causes
                            .iter()
                            .map(|c| cause_text(c, with_delta, &by_id, lookup, resolution))
                            .collect();
                        format!(
                            "{} {} from {} - {}",
                            lane.name,
                            value_text,
                            seconds_to_timecode(time),
                            cause_text.join(", ")
                        )
                    }
                }
            }
        };
        cells.push(GaugeCell {
            time,
            tooltip,
            shape,
            timer,
            wasted,
            level,
        });
    }

    let mut shorts: Vec<GaugeShortMark> = timeline
        .mitigation_instances
        .iter()
        .filter(|m| timeline.roster.get(slot_index).map(|s| &s.id) == Some(&m.player_slot_id))
        .filter_map(|m| {
            let short = gauges.short.get(&m.id)?;
            let at = lane.resources.iter().position(|id| *id == short.resource)?;
            let message = if matches!(lane.kind, GaugeKind::Cards) {
                format!("{} is not in hand", lane.resource_names[at])
            } else {
                format!(
                    "Not enough {}: needs {}, has {}",
                    lane.resource_names[at], short.needed, short.available
                )
            };
            Some(GaugeShortMark {
                time: m.effect_time,
                instance_id: m.id.clone(),
                tooltip: format!(
                    "{} at {}: {message}",
                    cast_name(&m.id, &by_id, lookup, resolution),
                    seconds_to_timecode(m.effect_time)
                ),
            })
        })
        .collect();
    shorts.sort_by(|a, b| a.time.total_cmp(&b.time));

    GaugeLaneContent { cells, shorts }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::resources::{GaugeStep, ResourceShort};
    use crate::domain::types::{GaugeTone, MitigationType};
    use crate::persistence::serialize::new_timeline;

    fn def(id: &str, name: &str, max: u32, display: GaugeDisplay) -> ResourceDef {
        ResourceDef {
            id: id.into(),
            job: Job::AST,
            name: name.into(),
            max,
            start: 0,
            start_alt: None,
            timer: None,
            display,
            required: false,
            tone: GaugeTone::Default,
            icon: String::new(),
            card_draw: None,
        }
    }

    fn card(id: &str, name: &str, letter: &str, draw: DrawKind) -> ResourceDef {
        ResourceDef {
            icon: format!("icon_{letter}"),
            card_draw: Some(draw),
            required: true,
            ..def(
                id,
                name,
                1,
                GaugeDisplay::Flag {
                    group: "x.cards".into(),
                    letter: letter.into(),
                },
            )
        }
    }

    fn table() -> Vec<ResourceDef> {
        vec![
            def("x.stacks", "Stacks", 3, GaugeDisplay::Pips),
            def("x.faerie", "Faerie Gauge", 100, GaugeDisplay::Number),
            card("x.arrow", "The Arrow", "A", DrawKind::Astral),
            card("x.spire", "The Spire", "S", DrawKind::Astral),
            ResourceDef {
                tone: GaugeTone::Blood,
                ..def("whm.blood_lily", "Blood Lily", 3, GaugeDisplay::Pips)
            },
            card("x.bole", "The Bole", "B", DrawKind::Umbral),
            card("x.ewer", "The Ewer", "E", DrawKind::Umbral),
        ]
    }

    fn inst(id: &str, type_id: &str, slot: &str, t: f64) -> MitigationInstance {
        MitigationInstance {
            id: id.into(),
            type_id: type_id.into(),
            player_slot_id: slot.into(),
            effect_time: t,
            target_slot_ids: vec![],
            charge_row: Some(0.0),
            coverage_overrides: vec![],
            parent_instance_id: None,
            held_duration_seconds: None,
            end_after_seconds: None,
            only_slot_ids: None,
            crit: false,
            amount: None,
        }
    }

    fn step(time: f64, value: u32, cause: GaugeCause) -> GaugeStep {
        GaugeStep { time, value, cause }
    }

    fn cast(id: &str, delta: i32, wasted: u32) -> GaugeCause {
        GaugeCause::Cast {
            instance_id: id.into(),
            delta,
            wasted,
        }
    }

    fn named(id: &str, name: &str) -> MitigationType {
        MitigationType {
            id: id.into(),
            name: name.into(),
            ..MitigationType::base()
        }
    }

    // ─── lanes of a job ─────────────────────────────────────────────────────

    #[test]
    fn the_cards_share_one_lane_and_every_other_gauge_has_its_own() {
        let lanes = gauge_lanes(&table());
        let ids: Vec<&str> = lanes.iter().map(|l| l.layout_id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "gauge:x.stacks",
                "gauge:x.faerie",
                "gauge:x.cards",
                "gauge:whm.blood_lily",
            ]
        );
        let cards = &lanes[2];
        assert_eq!(cards.name, "Cards");
        assert_eq!(cards.kind, GaugeKind::Cards);
        assert_eq!(
            cards.resources,
            vec!["x.arrow", "x.spire", "x.bole", "x.ewer"]
        );
        assert_eq!(cards.letters, vec!["A", "S", "B", "E"]);
        assert_eq!(lanes[0].kind, GaugeKind::Pips { max: 3 });
        assert_eq!(lanes[1].kind, GaugeKind::Number { max: 100 });
    }

    #[test]
    fn a_lane_carries_its_icon_tone_and_the_icons_and_draws_of_its_cards() {
        let lanes = gauge_lanes(&table());
        let cards = &lanes[2];
        assert_eq!(cards.icon, "draw");
        assert_eq!(cards.icons, vec!["icon_A", "icon_S", "icon_B", "icon_E"]);
        assert_eq!(
            cards.card_draws,
            vec![
                Some(DrawKind::Astral),
                Some(DrawKind::Astral),
                Some(DrawKind::Umbral),
                Some(DrawKind::Umbral)
            ]
        );
        assert_eq!(cards.tone, GaugeTone::Default);
        assert_eq!(lanes[3].tone, GaugeTone::Blood);
        assert_eq!(lanes[0].tone, GaugeTone::Default);
        assert!(lanes[0].icons.is_empty() && lanes[0].card_draws.is_empty());
    }

    #[test]
    fn every_bundled_gauge_has_an_icon_and_its_lane_a_kind_with_a_maximum() {
        for job in [Job::SCH, Job::SGE, Job::WHM, Job::AST] {
            for lane in gauge_lanes_for_job(job) {
                assert!(!lane.icon.is_empty(), "{}", lane.layout_id);
                assert_eq!(lane.icons.len(), lane.card_draws.len());
                if lane.kind == GaugeKind::Cards {
                    assert_eq!(lane.icons.len(), lane.resources.len());
                    assert!(lane.icons.iter().all(|i| !i.is_empty()));
                    assert!(lane.card_draws.iter().all(Option::is_some));
                }
            }
        }
        let faerie = &gauge_lanes_for_job(Job::SCH)[1];
        assert_eq!(faerie.kind, GaugeKind::Number { max: 100 });
    }

    #[test]
    fn the_bundled_gauges_give_the_lanes_of_the_four_healers_and_none_to_others() {
        let names = |job: Job| -> Vec<String> {
            gauge_lanes_for_job(job)
                .into_iter()
                .map(|l| l.name)
                .collect()
        };
        assert_eq!(names(Job::SCH), vec!["Aetherflow stacks", "Faerie Gauge"]);
        assert_eq!(names(Job::SGE), vec!["Addersgall"]);
        assert_eq!(names(Job::AST), vec!["Cards"]);
        assert_eq!(names(Job::WHM).len(), 2);
        for job in Job::ALL {
            let healer = matches!(job, Job::SCH | Job::SGE | Job::WHM | Job::AST);
            assert_eq!(!gauge_lanes_for_job(*job).is_empty(), healer, "{job:?}");
        }
        // The one lane of the four cards is addressed by one layout id.
        assert_eq!(
            gauge_lanes_for_job(Job::AST)[0].layout_id,
            "gauge:ast.cards"
        );
    }

    // ─── content ────────────────────────────────────────────────────────────

    struct Fixture {
        timeline: TimelineFile,
        gauges: ResourceEvaluation,
        types: Vec<MitigationType>,
    }

    fn fixture() -> Fixture {
        let mut timeline = new_timeline("t");
        let slot = timeline.roster[1].id.clone();
        timeline.mitigation_instances = vec![
            inst("a", "t.spender", &slot, 65.0),
            inst("b", "t.spender", &slot, 65.0),
            inst("c", "t.feeder", &slot, 90.0),
            inst("d", "t.draw", &slot, 10.0),
            inst("pa", "t.arrow", &slot, 20.0),
            inst("ps", "t.spire", &slot, 30.0),
            inst("d2", "t.udraw", &slot, 55.0),
            inst("e", "t.spender", &slot, 5.0),
            inst("other", "t.spender", &timeline.roster[2].id.clone(), 5.0),
        ];
        let stacks = GaugeTrack {
            resource: "x.stacks".into(),
            slot_index: 1,
            steps: vec![
                step(0.0, 3, GaugeCause::Start),
                step(65.0, 2, cast("a", -1, 0)),
                step(65.0, 1, cast("b", -1, 0)),
                step(85.0, 2, GaugeCause::Timer),
                step(90.0, 3, cast("c", 1, 2)),
            ],
        };
        let faerie = GaugeTrack {
            resource: "x.faerie".into(),
            slot_index: 1,
            steps: vec![
                step(0.0, 0, GaugeCause::Start),
                step(65.0, 20, cast("a", 20, 0)),
            ],
        };
        // An Astral Draw at 10, The Arrow played at 20, an Umbral Draw at 55 that throws
        // the unplayed Spire away.
        let arrow = GaugeTrack {
            resource: "x.arrow".into(),
            slot_index: 1,
            steps: vec![
                step(0.0, 0, GaugeCause::Start),
                step(10.0, 1, cast("d", 1, 0)),
                step(20.0, 0, cast("pa", -1, 0)),
            ],
        };
        let spire = GaugeTrack {
            resource: "x.spire".into(),
            slot_index: 1,
            steps: vec![
                step(0.0, 0, GaugeCause::Start),
                step(10.0, 1, cast("d", 1, 0)),
                step(55.0, 0, cast("d2", -1, 0)),
            ],
        };
        let bole = GaugeTrack {
            resource: "x.bole".into(),
            slot_index: 1,
            steps: vec![
                step(0.0, 0, GaugeCause::Start),
                step(55.0, 1, cast("d2", 1, 0)),
            ],
        };
        let ewer = GaugeTrack {
            resource: "x.ewer".into(),
            slot_index: 1,
            steps: vec![
                step(0.0, 0, GaugeCause::Start),
                step(55.0, 1, cast("d2", 1, 0)),
            ],
        };
        let blood = GaugeTrack {
            resource: "whm.blood_lily".into(),
            slot_index: 1,
            steps: vec![
                step(0.0, 3, GaugeCause::Start),
                step(20.0, 0, cast("e", -3, 0)),
            ],
        };
        let mut evaluation = ResourceEvaluation {
            tracks: vec![stacks, faerie, arrow, spire, blood, bole, ewer],
            ..ResourceEvaluation::default()
        };
        evaluation.short.insert(
            "e".into(),
            ResourceShort {
                resource: "x.stacks".into(),
                needed: 1,
                available: 0,
            },
        );
        evaluation.short.insert(
            "other".into(),
            ResourceShort {
                resource: "x.stacks".into(),
                needed: 1,
                available: 0,
            },
        );
        Fixture {
            timeline,
            gauges: evaluation,
            types: vec![
                named("t.spender", "Sacred Soil"),
                named("t.feeder", "Aetherflow"),
                named("t.draw", "Astral Draw"),
                named("t.udraw", "Umbral Draw"),
                named("t.arrow", "The Arrow"),
                named("t.spire", "The Spire"),
            ],
        }
    }

    fn content(f: &Fixture, lane: usize) -> GaugeLaneContent {
        let lookup = |id: &str| f.types.iter().find(|t| t.id == id);
        gauge_lane_content(
            &gauge_lanes(&table())[lane],
            1,
            &f.timeline,
            &f.gauges,
            &CastResolution::default(),
            &lookup,
        )
    }

    #[test]
    fn a_pip_lane_has_one_cell_per_second_that_changed_the_gauge() {
        let c = content(&fixture(), 0);
        let cells: Vec<(f64, GaugeShape)> =
            c.cells.iter().map(|c| (c.time, c.shape.clone())).collect();
        let pips = |filled| GaugeShape::Pips {
            filled,
            max: 3,
            bloom: false,
        };
        // The two casts at 65 share a cell that shows the value after both.
        assert_eq!(
            cells,
            vec![
                (0.0, pips(3)),
                (65.0, pips(1)),
                (85.0, pips(2)),
                (90.0, pips(3))
            ]
        );
    }

    #[test]
    fn a_cell_says_what_moved_the_gauge() {
        let c = content(&fixture(), 0);
        assert_eq!(c.cells[0].tooltip, "Stacks 3 / 3 from 0:00 - start");
        assert_eq!(
            c.cells[1].tooltip,
            "Stacks 1 / 3 from 1:05 - Sacred Soil (-1), Sacred Soil (-1)"
        );
        assert_eq!(c.cells[2].tooltip, "Stacks 2 / 3 from 1:25 - timer");
        assert!(c.cells[2].timer);
        assert!(!c.cells[1].timer);
        assert!(!c.cells[0].timer);
    }

    #[test]
    fn a_gain_that_did_not_fit_is_marked_and_named() {
        let c = content(&fixture(), 0);
        assert!(c.cells[3].wasted);
        assert!(!c.cells[1].wasted);
        assert_eq!(
            c.cells[3].tooltip,
            "Stacks 3 / 3 from 1:30 - Aetherflow (+1, 2 wasted)"
        );
    }

    #[test]
    fn a_number_lane_shows_the_number() {
        let c = content(&fixture(), 1);
        assert_eq!(c.cells[1].shape, GaugeShape::Number(20));
        assert_eq!(
            c.cells[1].tooltip,
            "Faerie Gauge 20 from 1:05 - Sacred Soil (+20)"
        );
    }

    fn hand(c: &GaugeCell) -> (Option<DrawKind>, Vec<(&str, bool)>) {
        match &c.shape {
            GaugeShape::Hand { draw, cards } => (
                *draw,
                cards.iter().map(|c| (c.name.as_str(), c.in_hand)).collect(),
            ),
            other => panic!("not a hand: {other:?}"),
        }
    }

    #[test]
    fn a_card_lane_shows_the_two_cards_of_the_hand_each_held_or_not() {
        let c = content(&fixture(), 2);
        let times: Vec<f64> = c.cells.iter().map(|c| c.time).collect();
        assert_eq!(times, vec![0.0, 10.0, 20.0, 55.0]);
        // Nothing drawn yet: no kind and no cards.
        assert_eq!(hand(&c.cells[0]), (None, vec![]));
        assert_eq!(
            hand(&c.cells[1]),
            (
                Some(DrawKind::Astral),
                vec![("The Arrow", true), ("The Spire", true)]
            )
        );
        // The played card keeps its place, empty.
        assert_eq!(
            hand(&c.cells[2]),
            (
                Some(DrawKind::Astral),
                vec![("The Arrow", false), ("The Spire", true)]
            )
        );
        // The next draw is of the other kind.
        assert_eq!(
            hand(&c.cells[3]),
            (
                Some(DrawKind::Umbral),
                vec![("The Bole", true), ("The Ewer", true)]
            )
        );
        let GaugeShape::Hand { cards, .. } = &c.cells[1].shape else {
            unreachable!()
        };
        assert_eq!(cards[0].icon, "icon_A");
        assert_eq!(cards[1].icon, "icon_S");
    }

    #[test]
    fn the_hand_keeps_its_kind_after_both_cards_were_played() {
        let mut f = fixture();
        // The Spire is played at 30 instead of being thrown away at 55.
        f.gauges.tracks[3].steps.truncate(2);
        f.gauges.tracks[3]
            .steps
            .push(step(30.0, 0, cast("ps", -1, 0)));
        f.timeline.mitigation_instances.retain(|m| m.id != "d2");
        for t in [5, 6] {
            f.gauges.tracks[t].steps.truncate(1);
        }
        let c = content(&f, 2);
        let last = c.cells.last().unwrap();
        assert_eq!(last.time, 30.0);
        assert_eq!(
            hand(last),
            (
                Some(DrawKind::Astral),
                vec![("The Arrow", false), ("The Spire", false)]
            )
        );
        assert_eq!(last.level, 0.0);
    }

    #[test]
    fn a_pull_with_the_astral_cards_already_held_shows_them_at_the_start() {
        let mut f = fixture();
        for t in [2, 3] {
            f.gauges.tracks[t].steps[0].value = 1;
        }
        let c = content(&f, 2);
        assert_eq!(
            hand(&c.cells[0]),
            (
                Some(DrawKind::Astral),
                vec![("The Arrow", true), ("The Spire", true)]
            )
        );
        assert_eq!(
            c.cells[0].tooltip,
            "At the start: The Arrow, The Spire in hand"
        );
    }

    #[test]
    fn a_hand_cell_says_what_happened_and_what_is_in_hand() {
        let c = content(&fixture(), 2);
        assert_eq!(c.cells[0].tooltip, "At the start: no card in hand");
        assert_eq!(
            c.cells[1].tooltip,
            "Astral Draw at 0:10: The Arrow, The Spire in hand"
        );
        assert_eq!(
            c.cells[2].tooltip,
            "The Arrow played at 0:20: The Spire in hand"
        );
        assert_eq!(
            c.cells[3].tooltip,
            "Umbral Draw at 0:55: The Bole, The Ewer in hand; The Spire discarded"
        );
    }

    #[test]
    fn a_hand_with_no_card_left_says_so() {
        let mut f = fixture();
        f.gauges.tracks[3].steps.truncate(2);
        f.gauges.tracks[3]
            .steps
            .push(step(30.0, 0, cast("ps", -1, 0)));
        let c = content(&f, 2);
        let cell = c.cells.iter().find(|c| c.time == 30.0).unwrap();
        assert_eq!(cell.tooltip, "The Spire played at 0:30: no card in hand");
    }

    #[test]
    fn a_cell_has_a_level_from_nothing_to_full() {
        let f = fixture();
        let levels =
            |lane: usize| -> Vec<f64> { content(&f, lane).cells.iter().map(|c| c.level).collect() };
        // Stacks 3, 1, 2, 3 of 3.
        assert_eq!(levels(0), vec![1.0, 1.0 / 3.0, 2.0 / 3.0, 1.0]);
        // Faerie Gauge 0, 20 of 100.
        assert_eq!(levels(1), vec![0.0, 0.2]);
        // The share of the cards of the hand that are in hand.
        assert_eq!(levels(2), vec![0.0, 1.0, 0.5, 1.0]);
        // Blood Lily 3, 0 of 3.
        assert_eq!(levels(3), vec![1.0, 0.0]);
    }

    #[test]
    fn the_blood_lily_blooms_only_while_full() {
        let c = content(&fixture(), 3);
        assert_eq!(
            c.cells[0].shape,
            GaugeShape::Pips {
                filled: 3,
                max: 3,
                bloom: true
            }
        );
        assert_eq!(
            c.cells[1].shape,
            GaugeShape::Pips {
                filled: 0,
                max: 3,
                bloom: false
            }
        );
    }

    #[test]
    fn spending_the_blood_lily_names_the_cast_that_spent_it() {
        let c = content(&fixture(), 3);
        assert_eq!(
            c.cells[1].tooltip,
            "Sacred Soil at 0:20 spent the Blood Lily (0 / 3 left)"
        );
        // A gain keeps the plain wording.
        assert_eq!(c.cells[0].tooltip, "Blood Lily 3 / 3 from 0:00 - start");
    }

    #[test]
    fn a_cast_short_on_the_gauge_is_marked_at_its_time_on_its_own_slot_only() {
        let f = fixture();
        let c = content(&f, 0);
        assert_eq!(c.shorts.len(), 1);
        assert_eq!(c.shorts[0].instance_id, "e");
        assert_eq!(c.shorts[0].time, 5.0);
        assert_eq!(
            c.shorts[0].tooltip,
            "Sacred Soil at 0:05: Not enough Stacks: needs 1, has 0"
        );
        // A short on another lane's gauge does not show here.
        assert!(content(&f, 1).shorts.is_empty());
    }

    #[test]
    fn a_card_that_is_not_held_says_so() {
        let mut f = fixture();
        f.gauges.short.insert(
            "d".into(),
            ResourceShort {
                resource: "x.spire".into(),
                needed: 1,
                available: 0,
            },
        );
        let c = content(&f, 2);
        assert_eq!(c.shorts.len(), 1);
        assert_eq!(
            c.shorts[0].tooltip,
            "Astral Draw at 0:10: The Spire is not in hand"
        );
    }

    #[test]
    fn a_lane_whose_gauge_never_changed_still_has_its_start_cell() {
        let mut f = fixture();
        f.gauges.tracks[0].steps.truncate(1);
        let c = content(&f, 0);
        assert_eq!(c.cells.len(), 1);
        assert!(!c.cells[0].timer);
    }

    #[test]
    fn a_slot_without_tracks_has_an_empty_lane() {
        let f = fixture();
        let lookup = |id: &str| f.types.iter().find(|t| t.id == id);
        let c = gauge_lane_content(
            &gauge_lanes(&table())[0],
            5,
            &f.timeline,
            &f.gauges,
            &CastResolution::default(),
            &lookup,
        );
        assert_eq!(c, GaugeLaneContent::default());
    }
}
