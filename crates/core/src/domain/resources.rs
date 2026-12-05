//! Job gauges over time. Each slot whose job has gauges gets one track per
//! gauge: the start value, the timer ticks and what every cast of that slot
//! spent, gained or set, as a list of change points. A cast that needs more
//! than the gauge holds is recorded as short and moves no gauge.
//!
//! Pure and library-agnostic: the mit-type lookup and the gauge table are
//! injected. Reads the cast resolution (forms, waived costs, active windows)
//! and no boss hit; nothing here feeds back into the resolution or the walk.

use std::collections::{HashMap, HashSet};

use super::cast_resolution::{resolved_form, CastResolution};
use super::conflicts::Conflict;
use super::damage::MitTypeLookup;
use super::types::{
    AmountRule, FirstDraw, GaugeDisplay, Job, JobOrUnset, MitigationInstance, MitigationType,
    ResourceDef, ResourceEffect, ResourceOp, ResourceTimer, TimelineFile,
};

/// The gauges of a job, injected like the mit-type lookup.
pub type ResourceLookup<'a> = &'a dyn Fn(Job) -> &'a [ResourceDef];

/// Why a gauge changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GaugeCause {
    /// The value at the start of the timeline.
    Start,
    /// A timer tick.
    Timer,
    /// A cast. `delta` is the change that happened; `wasted` is the part of a
    /// gain that did not fit under the maximum.
    Cast {
        instance_id: String,
        delta: i32,
        wasted: u32,
    },
}

/// One change point: the gauge holds `value` from `time` on.
#[derive(Clone, Debug, PartialEq)]
pub struct GaugeStep {
    pub time: f64,
    pub value: u32,
    pub cause: GaugeCause,
}

/// One gauge of one slot over the whole timeline.
#[derive(Clone, Debug, PartialEq)]
pub struct GaugeTrack {
    /// `ResourceDef.id`
    pub resource: String,
    pub slot_index: usize,
    /// In time order. The first entry is the start of the timeline with cause
    /// `Start`; between two entries the value is flat. A cast that left the
    /// value where it was and wasted nothing has no entry.
    pub steps: Vec<GaugeStep>,
}

impl GaugeTrack {
    /// The value at `t`, after every change at `t`.
    pub fn value_at(&self, t: f64) -> u32 {
        self.steps
            .iter()
            .take_while(|s| s.time <= t)
            .last()
            .or(self.steps.first())
            .map_or(0, |s| s.value)
    }
}

/// What a cast was missing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceShort {
    /// `ResourceDef.id`
    pub resource: String,
    pub needed: u32,
    pub available: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResourceEvaluation {
    /// Slot by slot in roster order, each slot's gauges in table order.
    pub tracks: Vec<GaugeTrack>,
    /// Instance id -> what the cast was missing. Such a cast moved no gauge.
    pub short: HashMap<String, ResourceShort>,
    /// Instance ids of the casts whose cost a prime waived.
    pub free: HashSet<String>,
}

impl ResourceEvaluation {
    pub fn track(&self, slot_index: usize, resource: &str) -> Option<&GaugeTrack> {
        self.tracks
            .iter()
            .find(|t| t.slot_index == slot_index && t.resource == resource)
    }
}

/// `value` brought into the rule: down to a multiple of `step`, then into
/// `min..=max`.
pub fn clamp_amount(rule: AmountRule, value: u32) -> u32 {
    let stepped = if rule.step > 0 {
        value - value % rule.step
    } else {
        value
    };
    stepped.max(rule.min).min(rule.max)
}

/// The amount an instance of `ty` carries: `None` for a type without an amount
/// rule; otherwise the instance's own value (absent, or no instance yet: the
/// rule's default) brought into the rule.
pub fn instance_amount(ty: &MitigationType, inst: Option<&MitigationInstance>) -> Option<u32> {
    let rule = ty.amount?;
    let raw = inst.and_then(|i| i.amount).unwrap_or(rule.default);
    Some(clamp_amount(rule, raw))
}

/// One gauge of the slot being evaluated.
struct Gauge<'a> {
    def: &'a ResourceDef,
    /// The timer, when it can tick at all.
    timer: Option<ResourceTimer>,
    value: u32,
    /// Due time of the next tick; `None` while the timer is not running.
    next_tick: Option<f64>,
    steps: Vec<GaugeStep>,
}

impl Gauge<'_> {
    /// Stop the timer at the maximum; start it at `t` when the value is below
    /// the maximum and it is not running.
    fn sync_timer(&mut self, t: f64) {
        if self.value >= self.def.max {
            self.next_tick = None;
        } else if self.next_tick.is_none() {
            if let Some(timer) = self.timer {
                let from = if timer.from_pull_only { t.max(0.0) } else { t };
                self.next_tick = Some(from + timer.every_seconds);
            }
        }
    }

    /// Apply every tick due at or before `t`.
    fn run_timer_until(&mut self, t: f64) {
        let Some(timer) = self.timer else {
            return;
        };
        while let Some(tick) = self.next_tick.filter(|tick| *tick <= t) {
            self.value = (self.value + timer.amount).min(self.def.max);
            self.steps.push(GaugeStep {
                time: tick,
                value: self.value,
                cause: GaugeCause::Timer,
            });
            self.next_tick = (self.value < self.def.max).then_some(tick + timer.every_seconds);
        }
    }

    fn apply(&mut self, op: Applied, instance_id: &str, t: f64) {
        let before = self.value;
        let mut wasted = 0;
        self.value = match op {
            Applied::Spend(n) => before.saturating_sub(n),
            Applied::Gain(n) => {
                let sum = before.saturating_add(n);
                wasted = sum.saturating_sub(self.def.max);
                sum.min(self.def.max)
            }
            Applied::Set(n) => n.min(self.def.max),
        };
        if self.value != before || wasted != 0 {
            self.steps.push(GaugeStep {
                time: t,
                value: self.value,
                cause: GaugeCause::Cast {
                    instance_id: instance_id.to_string(),
                    delta: self.value as i32 - before as i32,
                    wasted,
                },
            });
        }
    }
}

/// A resource effect with its amount settled.
#[derive(Clone, Copy)]
enum Applied {
    Spend(u32),
    Gain(u32),
    Set(u32),
}

/// Evaluate the gauges of every slot. `blocked` holds the casts that carry a
/// blocking conflict; they move no gauge. Per slot the casts are taken in time
/// order (same time: file order):
///
///   - Timer ticks due at or before a cast come first. A timer runs only while
///     the value is below the maximum: it starts when the value drops below it
///     (at the start of the timeline when it begins below; never before the pull
///     for a `from_pull_only` timer) and stops and resets when the value reaches
///     the maximum.
///   - An effect is skipped while one of its `not_during` types is active on the
///     same slot. A cast whose cost a prime waived skips its spends.
///   - If a spend asks for more than the gauge holds, the cast is short and
///     none of its effects are applied.
///   - A gain is clamped at the maximum; the excess is reported as wasted.
pub fn evaluate_resources(
    timeline: &TimelineFile,
    lookup_mit_type: MitTypeLookup<'_>,
    lookup_resources: ResourceLookup<'_>,
    resolution: &CastResolution,
    blocked: &HashSet<String>,
) -> ResourceEvaluation {
    let mut out = ResourceEvaluation::default();
    let timeline_start = -timeline.metadata.pre_pull_duration_sec.unwrap_or(0.0);
    let timeline_end = timeline.metadata.fight_duration_sec;

    for (slot_index, slot) in timeline.roster.iter().enumerate() {
        let JobOrUnset::Job(job) = slot.job else {
            continue;
        };
        let defs = lookup_resources(job);
        if defs.is_empty() {
            continue;
        }
        let umbral_first = slot.first_draw == Some(FirstDraw::Umbral);
        let mut gauges: Vec<Gauge<'_>> = defs
            .iter()
            .map(|def| {
                let start = def.start_alt.filter(|_| umbral_first).unwrap_or(def.start);
                let value = start.min(def.max);
                let mut gauge = Gauge {
                    def,
                    timer: def.timer.filter(|t| t.every_seconds > 0.0 && t.amount > 0),
                    value,
                    next_tick: None,
                    steps: vec![GaugeStep {
                        time: timeline_start,
                        value,
                        cause: GaugeCause::Start,
                    }],
                };
                gauge.sync_timer(timeline_start);
                gauge
            })
            .collect();

        let mut casts: Vec<(&MitigationInstance, &MitigationType)> = timeline
            .mitigation_instances
            .iter()
            .filter(|m| m.player_slot_id == slot.id && !blocked.contains(&m.id))
            .filter_map(|m| lookup_mit_type(&m.type_id).map(|ty| (m, ty)))
            .collect();
        casts.sort_by(|a, b| a.0.effect_time.total_cmp(&b.0.effect_time));

        for &(inst, ty) in &casts {
            let resolved = resolution.get(&inst.id);
            if resolved.is_some_and(|r| r.blocked.is_some()) {
                continue;
            }
            let effects = resolved_form(ty, resolved)
                .and_then(|form| form.resource_effects.as_ref())
                .unwrap_or(&ty.resource_effects);
            if effects.is_empty() {
                continue;
            }
            let t = inst.effect_time;
            for gauge in &mut gauges {
                gauge.run_timer_until(t);
            }

            let is_active = |type_id: &String| {
                casts.iter().any(|(other, _)| {
                    &other.type_id == type_id
                        && resolution
                            .get(&other.id)
                            .is_some_and(|r| r.is_open_at(other.effect_time, t))
                })
            };
            let free_cost = resolved.is_some_and(|r| r.free_cost);
            let mut waived = false;
            let mut short: Option<ResourceShort> = None;
            // (index into `gauges`, what to do there), in the order of the effects.
            let mut todo: Vec<(usize, Applied)> = Vec::with_capacity(effects.len());
            for effect in effects {
                let Some(g) = gauges.iter().position(|g| g.def.id == effect.resource) else {
                    continue;
                };
                if effect.not_during.iter().any(&is_active) {
                    continue;
                }
                let spend = match effect.op {
                    ResourceOp::Spend(n) => n,
                    ResourceOp::SpendAmount => instance_amount(ty, Some(inst)).unwrap_or(0),
                    ResourceOp::Gain(n) => {
                        todo.push((g, Applied::Gain(n)));
                        continue;
                    }
                    ResourceOp::Set(n) => {
                        todo.push((g, Applied::Set(n)));
                        continue;
                    }
                };
                if spend == 0 {
                    continue;
                }
                if free_cost {
                    waived = true;
                    continue;
                }
                if spend > gauges[g].value && short.is_none() {
                    short = Some(ResourceShort {
                        resource: effect.resource.clone(),
                        needed: spend,
                        available: gauges[g].value,
                    });
                }
                todo.push((g, Applied::Spend(spend)));
            }

            if let Some(short) = short {
                out.short.insert(inst.id.clone(), short);
                continue;
            }
            if waived {
                out.free.insert(inst.id.clone());
            }
            for (g, op) in todo {
                gauges[g].apply(op, &inst.id, t);
                gauges[g].sync_timer(t);
            }
        }

        for mut gauge in gauges {
            gauge.run_timer_until(timeline_end);
            out.tracks.push(GaugeTrack {
                resource: gauge.def.id.clone(),
                slot_index,
                steps: gauge.steps,
            });
        }
    }
    out
}

/// Why a card is not in hand at a second.
#[derive(Clone, Debug, PartialEq)]
pub enum NotInHand {
    /// No Draw of the slot happened yet.
    NothingDrawn,
    /// No Draw of the slot happened yet, but the pull started holding the other pair.
    PullHand { holding: Vec<String> },
    /// The latest Draw put the other pair in hand (or never put this card there).
    OtherDraw { at: f64, draw_name: String },
    /// The card was in hand and its own cast used it up.
    AlreadyPlayed { at: f64 },
}

/// "0:06" from seconds (whole seconds, half up; a leading minus before the pull).
fn timecode(seconds: f64) -> String {
    let s = (seconds + 0.5).floor();
    let abs = s.abs() as u64;
    format!(
        "{}{}:{:02}",
        if s < 0.0 { "-" } else { "" },
        abs / 60,
        abs % 60
    )
}

/// The sentence a conflict or the canvas shows when `card_name` cannot be played.
pub fn not_in_hand_message(card_name: &str, why: &NotInHand) -> String {
    match why {
        NotInHand::NothingDrawn => format!("{card_name} is not in hand: nothing drawn yet"),
        NotInHand::PullHand { holding } => format!(
            "{card_name} is not in hand: you pull holding {} (Umbral first)",
            holding.join(" and ")
        ),
        NotInHand::OtherDraw { at, draw_name } => format!(
            "{card_name} is not in hand: the draw at {} was {draw_name}",
            timecode(*at)
        ),
        NotInHand::AlreadyPlayed { at } => format!(
            "{card_name} is not in hand: already played at {}",
            timecode(*at)
        ),
    }
}

/// The maximal stretches in which the gauge holds at least one, up to
/// `timeline_end` for a stretch that is still open.
pub fn in_hand_spans(track: &GaugeTrack, timeline_end: f64) -> Vec<(f64, f64)> {
    let mut spans: Vec<(f64, f64)> = Vec::new();
    let mut open: Option<f64> = None;
    for step in &track.steps {
        match (open, step.value >= 1) {
            (None, true) => open = Some(step.time),
            (Some(start), false) => {
                if step.time > start {
                    spans.push((start, step.time));
                }
                open = None;
            }
            _ => {}
        }
    }
    if let Some(start) = open.filter(|start| *start < timeline_end) {
        spans.push((start, timeline_end));
    }
    spans
}

/// Everything the hand check reads: the timeline, what was resolved and the gauges
/// that came out of it. `blocked` holds the casts that carry a blocking conflict;
/// they take no part (a blocked Draw puts nothing in hand).
pub struct HandCheck<'a, 'm, 'r> {
    pub timeline: &'a TimelineFile,
    pub lookup_mit_type: MitTypeLookup<'m>,
    pub lookup_resources: ResourceLookup<'r>,
    pub resolution: &'a CastResolution,
    pub gauges: &'a ResourceEvaluation,
    pub blocked: &'a HashSet<String>,
}

impl HandCheck<'_, '_, '_> {
    /// The resource effects the instance resolved to.
    fn effects_of(&self, inst: &MitigationInstance) -> &[ResourceEffect] {
        let Some(ty) = (self.lookup_mit_type)(&inst.type_id) else {
            return &[];
        };
        resolved_form(ty, self.resolution.get(&inst.id))
            .and_then(|form| form.resource_effects.as_deref())
            .unwrap_or(&ty.resource_effects)
    }

    /// Why `resource` (a card of the slot) is not in hand at `t`, `None` when it is
    /// (or the slot has no such gauge).
    pub fn refusal(&self, slot_index: usize, resource: &str, t: f64) -> Option<NotInHand> {
        let track = self.gauges.track(slot_index, resource)?;
        if track.value_at(t) >= 1 {
            return None;
        }
        // The latest draw of the slot that set it.
        let slot = self.timeline.roster.get(slot_index)?;
        let JobOrUnset::Job(job) = slot.job else {
            return None;
        };
        let defs = (self.lookup_resources)(job);
        let draw = self
            .timeline
            .mitigation_instances
            .iter()
            .filter(|m| {
                m.player_slot_id == slot.id
                    && m.effect_time <= t
                    && !self.blocked.contains(&m.id)
                    && self
                        .effects_of(m)
                        .iter()
                        .any(|e| e.resource == resource && matches!(e.op, ResourceOp::Set(_)))
            })
            .max_by(|a, b| a.effect_time.total_cmp(&b.effect_time));
        // Used up by its own cast: the last change at or before `t` was a spend of it
        // and no later draw has replaced the hand since.
        let last = track.steps.iter().take_while(|s| s.time <= t).last();
        if let Some(GaugeStep {
            time,
            cause: GaugeCause::Cast { instance_id, .. },
            ..
        }) = last
        {
            let spent = self
                .timeline
                .mitigation_instances
                .iter()
                .find(|m| &m.id == instance_id)
                .is_some_and(|m| {
                    self.effects_of(m).iter().any(|e| {
                        e.resource == resource
                            && matches!(e.op, ResourceOp::Spend(_) | ResourceOp::SpendAmount)
                    })
                });
            // A later draw of the slot replaced the hand: that draw is the reason.
            let redrawn = draw.is_some_and(|d| d.effect_time > *time);
            if spent && !redrawn {
                return Some(NotInHand::AlreadyPlayed { at: *time });
            }
        }
        let Some(draw) = draw else {
            // Umbral first: the pull itself holds the other pair of cards.
            if slot.first_draw == Some(FirstDraw::Umbral) {
                let holding: Vec<String> = defs
                    .iter()
                    .filter(|d| d.start_alt.is_some_and(|n| n >= 1))
                    .map(|d| d.name.clone())
                    .collect();
                if !holding.is_empty() {
                    return Some(NotInHand::PullHand { holding });
                }
            }
            return Some(NotInHand::NothingDrawn);
        };
        let kind = self.effects_of(draw).iter().find_map(|e| {
            if !matches!(e.op, ResourceOp::Set(n) if n >= 1) {
                return None;
            }
            defs.iter()
                .find(|d| d.id == e.resource)
                .and_then(|d| d.card_draw)
        });
        let draw_name = kind.map_or_else(
            || (self.lookup_mit_type)(&draw.type_id).map_or_else(String::new, |ty| ty.name.clone()),
            |k| k.draw_name().to_string(),
        );
        Some(NotInHand::OtherDraw {
            at: draw.effect_time,
            draw_name,
        })
    }
}

/// The conflicts of the casts that were short on a gauge, in the order of the mits:
/// a card that is not in hand blocks its cast (`card_not_in_hand`); a cast short on
/// any other gauge still counts (`resource_short`).
pub fn resource_conflicts(check: &HandCheck<'_, '_, '_>) -> Vec<Conflict> {
    let mut conflicts: Vec<Conflict> = Vec::new();
    if check.gauges.short.is_empty() {
        return conflicts;
    }
    for m in &check.timeline.mitigation_instances {
        let Some(short) = check.gauges.short.get(&m.id) else {
            continue;
        };
        let slot = check
            .timeline
            .roster
            .iter()
            .enumerate()
            .find(|(_, s)| s.id == m.player_slot_id);
        let def = slot
            .and_then(|(_, s)| match s.job {
                JobOrUnset::Job(job) => Some(job),
                JobOrUnset::Unset => None,
            })
            .and_then(|job| {
                (check.lookup_resources)(job)
                    .iter()
                    .find(|d| d.id == short.resource)
            });
        let name = def.map_or(short.resource.as_str(), |d| d.name.as_str());
        if let (Some(def), Some((slot_index, _))) = (def.filter(|d| d.required), slot) {
            let why = check
                .refusal(slot_index, &short.resource, m.effect_time)
                .unwrap_or(NotInHand::NothingDrawn);
            conflicts.push(Conflict::CardNotInHand {
                mit_instance_id: m.id.clone(),
                message: not_in_hand_message(&def.name, &why),
            });
            continue;
        }
        let message = match def.map(|d| &d.display) {
            Some(GaugeDisplay::Flag { .. }) => format!("{name} is not held"),
            _ => format!(
                "Not enough {name}: needs {}, has {}",
                short.needed, short.available
            ),
        };
        conflicts.push(Conflict::ResourceShort {
            mit_instance_id: m.id.clone(),
            message,
        });
    }
    conflicts
}

#[cfg(test)]
#[path = "resources_tests.rs"]
mod tests;
