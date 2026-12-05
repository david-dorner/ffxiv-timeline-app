//! What the mitigation inspector says about one placed instance beyond its size line:
//! the read-only lines (form, critical heal, why and when each pool ended, spread, gauge
//! changes, ...) and the state of the controls that edit an instance's overrides (ends
//! early, applies to, critical, amount). Pure: everything is read from the evaluation.

use super::mit_bar::{has_hp_trigger, span_lines, SpanWords};
use super::mit_bar_geometry::{span_look, PieceLook};
use super::number_format::to_locale_string;
use super::shield_size::{shield_breakdown, shield_size_line};
use super::target_picker::slot_label;
use super::timeline_constants::seconds_to_timecode;
use crate::domain::barrier_size::{
    barrier_is_critical, elapsed_scale_step, elapsed_scale_value, resolved_barrier, slot_mind,
    slot_strength, MIND_DEFAULT,
};
use crate::domain::cast_resolution::{resolved_form, ResolvedCast};
use crate::domain::conflicts::Conflict;
use crate::domain::damage::{MitInstanceState, PoolEnd, PoolOutcome};
use crate::domain::evaluate_timeline::TimelineEvaluation;
use crate::domain::resources::{instance_amount, GaugeCause};
use crate::domain::types::{
    instance_active_duration_seconds, AmountRule, Barrier, GaugeDisplay, Job, JobOrUnset,
    MitAffects, MitigationInstance, MitigationType, PrimeEffect, ResourceDef, ResourceOp, Roster,
};
use crate::util::format_number;

/// How a line is painted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineTone {
    Normal,
    /// Something the planner should look at (a cast that is short on a gauge).
    Warn,
}

/// One read-only line of the inspector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InspectorLine {
    pub text: String,
    pub tone: LineTone,
}

fn normal(text: impl Into<String>) -> InspectorLine {
    InspectorLine {
        text: text.into(),
        tone: LineTone::Normal,
    }
}

fn warn(text: impl Into<String>) -> InspectorLine {
    InspectorLine {
        text: text.into(),
        tone: LineTone::Warn,
    }
}

/// One effect of a cast in the inspector's Effects list.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectLine {
    /// How the effect is drawn on the bar: the swatch.
    pub look: PieceLook,
    /// What the effect is and how it ended; a party barrier that some holders kept
    /// longer adds a second line.
    pub lines: Vec<String>,
    /// The effect waits for, or ends at, an HP threshold: [`HP_CHECK_NOTE`] applies.
    pub hp_note: bool,
}

/// What a threshold on HP is read from.
pub const HP_CHECK_NOTE: &str = "HP is checked at boss hits only; full HP before each hit unless it is marked not fully healed.";

/// Everything the inspector reads about an instance.
pub struct InspectorContext<'a, 't> {
    pub mits: &'a [MitigationInstance],
    pub roster: &'a Roster,
    pub evaluation: &'a TimelineEvaluation,
    pub lookup: &'a dyn Fn(&str) -> Option<&'t MitigationType>,
    pub resources: &'a dyn Fn(Job) -> &'t [ResourceDef],
}

/// The Shield section: the size line and the caption under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShieldText {
    pub size: String,
    pub breakdown: String,
}

impl<'a, 't> InspectorContext<'a, 't> {
    fn slot_index(&self, slot_id: &str) -> Option<usize> {
        self.roster.iter().position(|s| s.id == slot_id)
    }

    fn slot_name(&self, index: usize) -> String {
        slot_label(&self.roster[index])
    }

    /// Slot labels, in the order given, joined with commas.
    fn slot_names(&self, indices: &[usize]) -> String {
        indices
            .iter()
            .map(|&i| self.slot_name(i))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn instance(&self, id: &str) -> Option<&'a MitigationInstance> {
        self.mits.iter().find(|m| m.id == id)
    }

    /// The name an instance goes by on its bar: its form's name, else its type's.
    fn cast_name(&self, id: &str) -> String {
        let Some(inst) = self.instance(id) else {
            return "another cast".to_string();
        };
        let Some(ty) = (self.lookup)(&inst.type_id) else {
            return "another cast".to_string();
        };
        let resolved = self.evaluation.resolution.get(id);
        resolved_form(ty, resolved).map_or_else(|| ty.name.clone(), |f| f.name.clone())
    }

    fn caster_resources(&self, inst: &MitigationInstance) -> &'t [ResourceDef] {
        match self
            .roster
            .iter()
            .find(|s| s.id == inst.player_slot_id)
            .map(|s| s.job)
        {
            Some(JobOrUnset::Job(job)) => (self.resources)(job),
            _ => &[],
        }
    }

    fn resource_name(&self, inst: &MitigationInstance, resource_id: &str) -> String {
        self.caster_resources(inst)
            .iter()
            .find(|r| r.id == resource_id)
            .map_or_else(|| resource_id.to_string(), |r| r.name.clone())
    }

    /// The barrier value of this cast when it depends on the time since its parent
    /// (`None` for every other barrier).
    pub fn scaled_value(&self, inst: &MitigationInstance, barrier: &Barrier) -> Option<f64> {
        let scale = barrier.elapsed_scale.as_ref()?;
        let parent = self.instance(inst.parent_instance_id.as_deref()?)?;
        elapsed_scale_value(scale, inst.effect_time - parent.effect_time)
    }

    /// The Shield section of `inst`; `None` when it applied no pool.
    pub fn shield_text(&self, inst: &MitigationInstance) -> Option<ShieldText> {
        let ty = (self.lookup)(&inst.type_id)?;
        let state = self.evaluation.per_instance.get(&inst.id)?;
        let size = shield_size_line(&state.pools)?;
        let resolved = self.evaluation.resolution.get(&inst.id);
        let barrier = resolved_barrier(ty, resolved);
        let critical = barrier.is_some_and(|b| barrier_is_critical(b, inst, resolved));
        let dispel_count = if ty.barrier_bonus_per_dispelled_pct.is_some() {
            self.evaluation
                .windows
                .consumer_dispel_counts
                .get(&inst.id)
                .copied()
                .unwrap_or(0)
        } else {
            0
        };
        let caster = self.roster.iter().find(|s| s.id == inst.player_slot_id);
        let mind = caster.map_or(MIND_DEFAULT, slot_mind);
        let breakdown = shield_breakdown(
            ty,
            barrier,
            critical,
            barrier.and_then(|b| self.scaled_value(inst, b)),
            mind,
            caster.and_then(slot_strength),
            dispel_count,
            &state.pools,
        );
        Some(ShieldText { size, breakdown })
    }

    // ─── Read-only lines ────────────────────────────────────────────────────

    /// The lines below the Shield section, in reading order; empty when there is
    /// nothing to add.
    pub fn lines(&self, inst: &MitigationInstance) -> Vec<InspectorLine> {
        let Some(ty) = (self.lookup)(&inst.type_id) else {
            return Vec::new();
        };
        let resolved = self.evaluation.resolution.get(&inst.id);
        let state = self.evaluation.per_instance.get(&inst.id);
        let mut lines = Vec::new();

        if let Some(form) = resolved_form(ty, resolved) {
            lines.push(normal(format!("Form: {}", form.name)));
        }
        self.critical_line(inst, ty, resolved, &mut lines);
        self.prime_lines(inst, ty, resolved, &mut lines);
        if let Some(state) = state {
            self.pool_lines(inst, ty, resolved, state, &mut lines);
            self.counter_lines(ty, state, &mut lines);
            self.death_trigger_line(ty, state, &mut lines);
        }
        self.rising_rhythm_line(inst, ty, resolved, &mut lines);
        self.consumed_prime_line(ty, resolved, &mut lines);
        self.gauge_line(inst, &mut lines);
        self.window_lines(ty, resolved, &mut lines);
        lines
    }

    fn critical_line(
        &self,
        inst: &MitigationInstance,
        ty: &MitigationType,
        resolved: Option<&ResolvedCast>,
        lines: &mut Vec<InspectorLine>,
    ) {
        let Some(barrier) = resolved_barrier(ty, resolved) else {
            return;
        };
        if !barrier_is_critical(barrier, inst, resolved) {
            return;
        }
        let source = resolved.and_then(|r| {
            r.primed_by.iter().find_map(|id| {
                let prime_ty = (self.lookup)(&self.instance(id)?.type_id)?;
                prime_ty
                    .primes
                    .iter()
                    .any(|p| p.effect == PrimeEffect::ForceCrit)
                    .then(|| prime_ty.name.clone())
            })
        });
        lines.push(normal(match source {
            Some(name) => format!("Critical ({name})"),
            None => "Critical (assumed)".to_string(),
        }));
    }

    /// One line per prime this cast used, for the effects other than the critical
    /// heal (the critical line covers that one).
    fn prime_lines(
        &self,
        inst: &MitigationInstance,
        ty: &MitigationType,
        resolved: Option<&ResolvedCast>,
        lines: &mut Vec<InspectorLine>,
    ) {
        let Some(resolved) = resolved else {
            return;
        };
        for source_id in &resolved.primed_by {
            let Some(source_ty) = self
                .instance(source_id)
                .and_then(|m| (self.lookup)(&m.type_id))
            else {
                continue;
            };
            for prime in &source_ty.primes {
                let applies = prime.targets.contains(&inst.type_id)
                    && (!prime.base_form_only || resolved.form == 0);
                if !applies {
                    continue;
                }
                let text = match prime.effect {
                    PrimeEffect::ForceCrit => continue,
                    PrimeEffect::HealPct(pct) => {
                        format!("{}: +{} %", source_ty.name, format_number(pct))
                    }
                    PrimeEffect::NoBarrier => {
                        format!("{}: healing instead of a barrier", source_ty.name)
                    }
                    PrimeEffect::FreeCost => {
                        format!("{}: {}", source_ty.name, self.free_cost_text(inst, ty))
                    }
                };
                lines.push(normal(text));
            }
        }
    }

    /// "no Aetherflow cost": the gauges the cast would have spent.
    fn free_cost_text(&self, inst: &MitigationInstance, ty: &MitigationType) -> String {
        let names: Vec<String> = ty
            .resource_effects
            .iter()
            .filter(|e| matches!(e.op, ResourceOp::Spend(_) | ResourceOp::SpendAmount))
            .map(|e| self.resource_name(inst, &e.resource))
            .collect();
        if names.is_empty() {
            "no cost".to_string()
        } else {
            format!("no {} cost", names.join(" and "))
        }
    }

    fn pool_lines(
        &self,
        inst: &MitigationInstance,
        ty: &MitigationType,
        resolved: Option<&ResolvedCast>,
        state: &MitInstanceState,
        lines: &mut Vec<InspectorLine>,
    ) {
        if state.pools.is_empty() {
            return;
        }
        let barrier = resolved_barrier(ty, resolved);
        let extra_key = barrier
            .and_then(|b| b.crit.as_ref()?.extra_status.as_ref())
            .map(|s| s.key.as_str());

        // The second pool a critical cast adds.
        if let Some(key) = extra_key {
            for p in state
                .pools
                .iter()
                .filter(|p| p.status_key == key && p.end != PoolEnd::NotApplied)
            {
                lines.push(normal(format!(
                    "{} {} on {}",
                    p.status_name,
                    to_locale_string(p.applied_hp.round()),
                    self.slot_name(p.slot_index)
                )));
            }
        }

        // Recipients whose standing pool kept this one out.
        self.rejected_lines(barrier, state, lines);

        // What became of every pool that stood, one status at a time.
        let mut statuses: Vec<&str> = Vec::new();
        for p in state.pools.iter().filter(|p| p.end != PoolEnd::NotApplied) {
            if !statuses.contains(&p.status_name.as_str()) {
                statuses.push(&p.status_name);
            }
        }
        let prefix_with_status = statuses.len() > 1;
        let renews = barrier.and_then(|b| b.renewals.map(|r| r.count));
        for status in statuses {
            let pools: Vec<&PoolOutcome> = state
                .pools
                .iter()
                .filter(|p| p.end != PoolEnd::NotApplied && p.status_name == status)
                .collect();
            let prefix = if prefix_with_status {
                format!("{status}: ")
            } else {
                String::new()
            };
            for text in self.outcome_texts(&pools) {
                lines.push(normal(format!("{prefix}{text}")));
            }
            if let Some(count) = renews {
                self.renewal_lines(&pools, count, &prefix, lines);
            }
        }

        if let Some(spread) = ty.spreads_pool.as_ref() {
            self.spread_line(inst, state, &spread.status.name, lines);
        }
    }

    /// "No barrier on MT, ST: Galvanize is larger".
    fn rejected_lines(
        &self,
        barrier: Option<&Barrier>,
        state: &MitInstanceState,
        lines: &mut Vec<InspectorLine>,
    ) {
        let mut stayed_by: Vec<&str> = Vec::new();
        for p in state.pools.iter().filter(|p| p.end == PoolEnd::NotApplied) {
            if let Some(by) = p.ended_by.as_deref() {
                if !stayed_by.contains(&by) {
                    stayed_by.push(by);
                }
            }
        }
        let own_dominance = barrier
            .and_then(|b| b.status.as_ref())
            .map_or(0, |s| s.dominance);
        for by in stayed_by {
            let slots: Vec<usize> = state
                .pools
                .iter()
                .filter(|p| p.end == PoolEnd::NotApplied && p.ended_by.as_deref() == Some(by))
                .map(|p| p.slot_index)
                .collect();
            let other = self.instance(by);
            let other_ty = other.and_then(|m| (self.lookup)(&m.type_id));
            let other_barrier =
                other_ty.and_then(|t| resolved_barrier(t, self.evaluation.resolution.get(by)));
            let stayed_name = self
                .evaluation
                .per_instance
                .get(by)
                .and_then(|s| {
                    s.pools
                        .iter()
                        .find(|p| p.end != PoolEnd::NotApplied && slots.contains(&p.slot_index))
                })
                .map(|p| p.status_name.clone())
                .or_else(|| {
                    other_barrier
                        .and_then(|b| b.status.as_ref())
                        .map(|s| s.name.clone())
                })
                .unwrap_or_else(|| self.cast_name(by));
            let other_dominance = other_barrier
                .and_then(|b| b.status.as_ref())
                .map_or(0, |s| s.dominance);
            let reason = if other_dominance > own_dominance {
                format!("{stayed_name} takes precedence")
            } else {
                format!("{stayed_name} is larger")
            };
            lines.push(normal(format!(
                "No barrier on {}: {reason}",
                self.slot_names(&slots)
            )));
        }
    }

    /// How the pools of one status ended, grouped: replaced, removed, cut short and
    /// used up. Pools that simply ran out say nothing.
    fn outcome_texts(&self, pools: &[&PoolOutcome]) -> Vec<String> {
        let mut texts = Vec::new();
        for end in [PoolEnd::Replaced, PoolEnd::Removed, PoolEnd::CutShort] {
            let mut keys: Vec<(u64, Option<&str>)> = Vec::new();
            for p in pools.iter().filter(|p| p.end == end) {
                let key = (p.ended_at.to_bits(), p.ended_by.as_deref());
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
            for (bits, by) in keys {
                let at = f64::from_bits(bits);
                let group: Vec<&PoolOutcome> = pools
                    .iter()
                    .copied()
                    .filter(|p| {
                        p.end == end && p.ended_at.to_bits() == bits && p.ended_by.as_deref() == by
                    })
                    .collect();
                let mut text = match (end, by) {
                    (PoolEnd::Replaced, Some(by)) => {
                        format!(
                            "Replaced at {} by {}",
                            seconds_to_timecode(at),
                            self.cast_name(by)
                        )
                    }
                    (PoolEnd::Removed, Some(by)) => {
                        format!(
                            "Removed at {} by {}",
                            seconds_to_timecode(at),
                            self.cast_name(by)
                        )
                    }
                    (PoolEnd::Replaced, None) => format!("Replaced at {}", seconds_to_timecode(at)),
                    (PoolEnd::Removed, None) => format!("Removed at {}", seconds_to_timecode(at)),
                    _ => format!("Cut short at {}", seconds_to_timecode(at)),
                };
                if group.len() < pools.len() {
                    let slots: Vec<usize> = group.iter().map(|p| p.slot_index).collect();
                    text.push_str(&format!(" ({})", self.slot_names(&slots)));
                }
                texts.push(text);
            }
        }
        let used: Vec<&&PoolOutcome> = pools
            .iter()
            .filter(|p| p.end == PoolEnd::Consumed)
            .collect();
        if let Some(first) = used.first() {
            let same_time = used.iter().all(|p| p.ended_at == first.ended_at);
            if same_time && used.len() == pools.len() {
                texts.push(format!(
                    "Used up at {}",
                    seconds_to_timecode(first.ended_at)
                ));
            } else {
                let mut times: Vec<f64> = used.iter().map(|p| p.ended_at).collect();
                times.sort_by(f64::total_cmp);
                times.dedup();
                let groups: Vec<String> = times
                    .into_iter()
                    .map(|t| {
                        let slots: Vec<usize> = used
                            .iter()
                            .filter(|p| p.ended_at == t)
                            .map(|p| p.slot_index)
                            .collect();
                        let who = if slots.len() > 3 {
                            format!("{} slots", slots.len())
                        } else {
                            self.slot_names(&slots)
                        };
                        format!("{who} {}", seconds_to_timecode(t))
                    })
                    .collect();
                texts.push(format!("Used up: {}", groups.join(", ")));
            }
        }
        texts
    }

    /// "Shields broken: 4 of 6 (1:14, 1:19) - 1 stack left".
    fn renewal_lines(
        &self,
        pools: &[&PoolOutcome],
        renewals: u8,
        prefix: &str,
        lines: &mut Vec<InspectorLine>,
    ) {
        let total = u32::from(renewals) + 1;
        let single = pools.len() == 1;
        for p in pools.iter().filter(|p| single || !p.breaks.is_empty()) {
            let times = if p.breaks.is_empty() {
                String::new()
            } else {
                format!(
                    " ({})",
                    p.breaks
                        .iter()
                        .map(|t| seconds_to_timecode(*t))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            };
            let left = u32::from(p.stacks_left);
            let who = if single {
                String::new()
            } else {
                format!("{}: ", self.slot_name(p.slot_index))
            };
            lines.push(normal(format!(
                "{prefix}{who}Shields broken: {} of {total}{times} - {left} {} left",
                p.breaks.len(),
                if left == 1 { "stack" } else { "stacks" }
            )));
        }
    }

    fn spread_line(
        &self,
        inst: &MitigationInstance,
        state: &MitInstanceState,
        status_name: &str,
        lines: &mut Vec<InspectorLine>,
    ) {
        let Some(count) = state.pool_action_count else {
            return;
        };
        let from = inst
            .target_slot_ids
            .first()
            .and_then(|id| self.slot_index(id))
            .map_or_else(|| "the target".to_string(), |i| self.slot_name(i));
        if count == 0 {
            lines.push(normal(format!(
                "Spread from {from}: no slot took the {status_name} (each holds a larger barrier)"
            )));
            return;
        }
        let size = shield_size_line(&state.pools).unwrap_or_default();
        let until = state
            .barrier_end()
            .map(|t| format!(", until {}", seconds_to_timecode(t)))
            .unwrap_or_default();
        lines.push(normal(format!(
            "Spread from {from}: {size} on {count} {}{until}",
            if count == 1 { "slot" } else { "slots" }
        )));
    }

    fn counter_lines(
        &self,
        ty: &MitigationType,
        state: &MitInstanceState,
        lines: &mut Vec<InspectorLine>,
    ) {
        let Some(counter) = ty.hit_counter else {
            return;
        };
        let used = state.counter_hits.len();
        let total = usize::from(counter.stacks);
        lines.push(normal(match state.counter_ended_at {
            Some(t) => format!(
                "Stacks used: {used} of {total} - ended at {}",
                seconds_to_timecode(t)
            ),
            None => {
                let left = total.saturating_sub(used);
                format!(
                    "Stacks used: {used} of {total} - {left} {} left",
                    if left == 1 { "stack" } else { "stacks" }
                )
            }
        }));
    }

    fn death_trigger_line(
        &self,
        ty: &MitigationType,
        state: &MitInstanceState,
        lines: &mut Vec<InspectorLine>,
    ) {
        let Some(trigger) = ty.death_trigger.as_ref() else {
            return;
        };
        lines.push(normal(match state.death_triggered_at {
            Some(t) => format!(
                "{} from {} to {}",
                trigger.name,
                seconds_to_timecode(t),
                seconds_to_timecode(t + trigger.seconds)
            ),
            None => "Not triggered".to_string(),
        }));
    }

    /// "Rising Rhythm: 3 stacks (9 s of Improvisation)": the stacks a barrier sized
    /// by the time since its parent has reached. Rising Rhythm is the one effect
    /// the library sizes that way.
    fn rising_rhythm_line(
        &self,
        inst: &MitigationInstance,
        ty: &MitigationType,
        resolved: Option<&ResolvedCast>,
        lines: &mut Vec<InspectorLine>,
    ) {
        let Some(scale) = resolved_barrier(ty, resolved).and_then(|b| b.elapsed_scale.as_ref())
        else {
            return;
        };
        let Some(parent) = inst
            .parent_instance_id
            .as_deref()
            .and_then(|id| self.instance(id))
        else {
            return;
        };
        let parent_name = (self.lookup)(&parent.type_id).map_or("its parent", |t| t.name.as_str());
        let elapsed = (inst.effect_time - parent.effect_time).max(0.0);
        let stacks = elapsed_scale_step(scale, elapsed);
        lines.push(normal(format!(
            "Rising Rhythm: {stacks} {} ({} s of {parent_name})",
            if stacks == 1 { "stack" } else { "stacks" },
            format_number(elapsed)
        )));
    }

    fn consumed_prime_line(
        &self,
        ty: &MitigationType,
        resolved: Option<&ResolvedCast>,
        lines: &mut Vec<InspectorLine>,
    ) {
        if ty.primes.is_empty() {
            return;
        }
        lines.push(normal(
            match resolved.and_then(|r| r.consumed_by.as_ref()) {
                Some((by, at)) => format!(
                    "Used by {} at {}",
                    self.cast_name(by),
                    seconds_to_timecode(*at)
                ),
                None => "Not used".to_string(),
            },
        ));
    }

    /// "Gauge: Aetherflow 3 -> 2, Faerie Gauge 20 -> 30", or what the cast was short of.
    fn gauge_line(&self, inst: &MitigationInstance, lines: &mut Vec<InspectorLine>) {
        let gauges = &self.evaluation.gauges;
        let defs = self.caster_resources(inst);
        if let Some(short) = gauges.short.get(&inst.id) {
            let def = defs.iter().find(|d| d.id == short.resource);
            let name = def.map_or(short.resource.as_str(), |d| d.name.as_str());
            lines.push(warn(match def.map(|d| &d.display) {
                Some(GaugeDisplay::Flag { .. }) => {
                    format!("Gauge: {name} is not held - still counted")
                }
                _ => format!(
                    "Gauge: needs {} {name}, has {} - still counted",
                    short.needed, short.available
                ),
            }));
        }
        let mut parts: Vec<String> = Vec::new();
        for track in gauges.tracks.iter() {
            let Some(index) = track.steps.iter().position(|s| {
                matches!(&s.cause, GaugeCause::Cast { instance_id, .. } if *instance_id == inst.id)
            }) else {
                continue;
            };
            let Some(before) = index.checked_sub(1).map(|i| track.steps[i].value) else {
                continue;
            };
            let step = &track.steps[index];
            let GaugeCause::Cast { wasted, .. } = &step.cause else {
                continue;
            };
            let def = defs.iter().find(|d| d.id == track.resource);
            let name = def.map_or(track.resource.as_str(), |d| d.name.as_str());
            let mut part = match def.map(|d| &d.display) {
                Some(GaugeDisplay::Flag { .. }) => {
                    let held = |v: u32| if v > 0 { "held" } else { "not held" };
                    format!("{name} {} -> {}", held(before), held(step.value))
                }
                _ => format!("{name} {before} -> {}", step.value),
            };
            if *wasted > 0 {
                part.push_str(&format!(" ({wasted} wasted)"));
            }
            parts.push(part);
        }
        if !parts.is_empty() {
            lines.push(normal(format!("Gauge: {}", parts.join(", "))));
        }
    }

    /// Extended window and follow-up end.
    fn window_lines(
        &self,
        ty: &MitigationType,
        resolved: Option<&ResolvedCast>,
        lines: &mut Vec<InspectorLine>,
    ) {
        if let (Some(r), Some(extension)) = (resolved, ty.extended_by.as_ref()) {
            if r.extended_at.is_some() {
                lines.push(normal(format!(
                    "{} until {}",
                    extension.name,
                    seconds_to_timecode(r.window_end)
                )));
            }
        }
        if let Some(by) = resolved.and_then(|r| r.ended_by_follow_up.as_deref()) {
            let at = self.instance(by).map_or(0.0, |m| m.effect_time);
            lines.push(normal(format!(
                "Ended at {} by {}",
                seconds_to_timecode(at),
                self.cast_name(by)
            )));
        }
    }

    // ─── Effects ────────────────────────────────────────────────────────────

    /// One entry per effect of the cast, in the order the bar draws them: what the
    /// effect is, when it ran and why it ended. Empty for a cast with no effect.
    pub fn effect_lines(&self, inst: &MitigationInstance) -> Vec<EffectLine> {
        let Some(ty) = (self.lookup)(&inst.type_id) else {
            return Vec::new();
        };
        let Some(spans) = self.evaluation.effects.get(&inst.id) else {
            return Vec::new();
        };
        let resolved = self.evaluation.resolution.get(&inst.id);
        let holder = inst
            .target_slot_ids
            .first()
            .and_then(|id| self.slot_index(id))
            .or_else(|| self.slot_index(&inst.player_slot_id))
            .map_or_else(|| "the holder".to_string(), |i| self.slot_name(i));
        let cast = |id: &str| -> Option<(String, f64)> {
            self.instance(id)
                .map(|m| (self.cast_name(id), m.effect_time))
        };
        let words = SpanWords {
            ty,
            cast: &cast,
            holder: &holder,
            barrier_natural: resolved_barrier(ty, resolved).map(|b| {
                b.duration_seconds
                    .unwrap_or_else(|| instance_active_duration_seconds(ty, Some(inst)))
            }),
        };
        spans
            .iter()
            .map(|span| EffectLine {
                look: span_look(span),
                lines: span_lines(span, &words),
                hp_note: has_hp_trigger(ty, span),
            })
            .collect()
    }

    // ─── Controls ───────────────────────────────────────────────────────────

    /// The "Ends early at" control, `None` for an instance that cannot end early (a
    /// held ability, an effect with no length).
    pub fn ends_early(&self, inst: &MitigationInstance) -> Option<EndsEarly> {
        let ty = (self.lookup)(&inst.type_id)?;
        if ty.min_duration_seconds.is_some() {
            return None;
        }
        let natural = instance_active_duration_seconds(ty, Some(inst));
        if natural <= 0.0 {
            return None;
        }
        let set = inst
            .end_after_seconds
            .filter(|s| s.is_finite() && *s > 0.0 && *s < natural);
        let end = self
            .evaluation
            .windows
            .instance
            .get(&inst.id)
            .map(|w| w.end)
            .or_else(|| {
                self.evaluation
                    .resolution
                    .get(&inst.id)
                    .map(|r| r.window_end)
            })
            .unwrap_or(inst.effect_time + natural);
        let Some(offset) = set else {
            return Some(EndsEarly {
                time: end,
                is_set: false,
                hint: None,
            });
        };
        let time = inst.effect_time + offset;
        let mut hint = format!(
            "Everything this cast applied stops at {}. The cooldown is not affected.",
            seconds_to_timecode(time)
        );
        for child in self.children_left_outside(inst, time) {
            hint.push_str(&format!(
                " {} at {} is now outside and does nothing.",
                self.cast_name(&child.id),
                seconds_to_timecode(child.effect_time)
            ));
        }
        Some(EndsEarly {
            time,
            is_set: true,
            hint: Some(hint),
        })
    }

    /// Children of `inst` at or after `time` that the evaluation flagged as outside
    /// their parent's window, earliest first.
    fn children_left_outside(
        &self,
        inst: &MitigationInstance,
        time: f64,
    ) -> Vec<&'a MitigationInstance> {
        let mut children: Vec<&MitigationInstance> = self
            .mits
            .iter()
            .filter(|m| m.parent_instance_id.as_deref() == Some(inst.id.as_str()))
            .filter(|m| m.effect_time >= time)
            .filter(|m| {
                self.evaluation.conflicts.iter().any(|c| {
                    matches!(c, Conflict::OutsideParentWindow { mit_instance_id, .. }
                        if *mit_instance_id == m.id)
                })
            })
            .collect();
        children.sort_by(|a, b| a.effect_time.total_cmp(&b.effect_time));
        children
    }

    /// The "Applies to" control, `None` unless the type reaches every slot or spreads
    /// a pool to every slot.
    pub fn applies_to(&self, inst: &MitigationInstance) -> Option<AppliesTo> {
        let ty = (self.lookup)(&inst.type_id)?;
        if ty.affects != MitAffects::Party && ty.spreads_pool.is_none() {
            return None;
        }
        // The slot a spreading cast copies from keeps its pool whatever the list says.
        let kept = ty
            .spreads_pool
            .as_ref()
            .and_then(|_| inst.target_slot_ids.first().cloned());
        let only: Option<Vec<String>> = inst
            .only_slot_ids
            .as_ref()
            .map(|ids| {
                self.roster
                    .iter()
                    .map(|s| s.id.clone())
                    .filter(|id| ids.contains(id) || kept.as_ref() == Some(id))
                    .collect::<Vec<_>>()
            })
            .filter(|ids| !ids.is_empty() && ids.len() < self.roster.len());
        let selected = only
            .clone()
            .unwrap_or_else(|| self.roster.iter().map(|s| s.id.clone()).collect());
        Some(AppliesTo {
            limited: only.is_some(),
            selected,
            kept,
            total: self.roster.len(),
        })
    }

    /// The "Assume critical heal" checkbox, `None` unless the cast's barrier has a
    /// crit rule.
    pub fn crit(&self, inst: &MitigationInstance) -> Option<CritControl> {
        let ty = (self.lookup)(&inst.type_id)?;
        let resolved = self.evaluation.resolution.get(&inst.id);
        let has_rule = resolved_barrier(ty, resolved)
            .or(ty.barrier.as_ref())
            .is_some_and(|b| b.crit.is_some());
        if !has_rule {
            return None;
        }
        let forced_by = resolved.and_then(|r| {
            r.primed_by.iter().find_map(|id| {
                let source = (self.lookup)(&self.instance(id)?.type_id)?;
                source
                    .primes
                    .iter()
                    .any(|p| {
                        p.effect == PrimeEffect::ForceCrit
                            && p.targets.contains(&inst.type_id)
                            && (!p.base_form_only || r.form == 0)
                    })
                    .then(|| source.name.clone())
            })
        });
        Some(CritControl {
            checked: forced_by.is_some() || inst.crit,
            forced_by,
        })
    }

    /// The "to spend" number field of a type with an amount rule.
    pub fn amount(&self, inst: &MitigationInstance) -> Option<AmountControl> {
        let ty = (self.lookup)(&inst.type_id)?;
        let rule = ty.amount?;
        let resource = ty
            .resource_effects
            .iter()
            .find(|e| e.op == ResourceOp::SpendAmount)
            .map(|e| self.resource_name(inst, &e.resource));
        let value = instance_amount(ty, Some(inst)).unwrap_or(rule.default);
        Some(AmountControl {
            label: resource.map_or_else(|| "Amount".to_string(), |r| format!("{r} to spend")),
            value,
            rule,
        })
    }
}

/// State of the "Ends early at" field.
#[derive(Clone, Debug, PartialEq)]
pub struct EndsEarly {
    /// Fight-clock time to show: the early end when one is set, else where the cast
    /// ends without one.
    pub time: f64,
    pub is_set: bool,
    /// What the early end does, shown under the field while one is set.
    pub hint: Option<String>,
}

/// The value a typed fight-clock time stands for: seconds after the cast. The store
/// clears a value that lies at or before the cast or at or after its natural end.
pub fn early_end_offset(inst: &MitigationInstance, typed_time: f64) -> f64 {
    typed_time - inst.effect_time
}

/// State of the "Applies to" control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppliesTo {
    /// Whether the list limits the instance (`false` = everyone).
    pub limited: bool,
    /// Slot ids checked in the picker, in roster order.
    pub selected: Vec<String>,
    /// A slot that stays checked and cannot be unchecked (the one a spread copies from).
    pub kept: Option<String>,
    pub total: usize,
}

impl AppliesTo {
    /// "3 of 8".
    pub fn summary(&self) -> String {
        format!("{} of {}", self.selected.len(), self.total)
    }
}

/// What the picker's new selection means for `only_slot_ids`: `None` = ignore it (no
/// slot would stay checked), `Some(None)` = everyone, `Some(Some(ids))` = these slots in
/// roster order.
pub fn limit_from_selection(roster: &Roster, picked: &[String]) -> Option<Option<Vec<String>>> {
    let ids: Vec<String> = roster
        .iter()
        .map(|s| s.id.clone())
        .filter(|id| picked.contains(id))
        .collect();
    if ids.is_empty() {
        None
    } else if ids.len() == roster.len() {
        Some(None)
    } else {
        Some(Some(ids))
    }
}

/// State of the "Assume critical heal" checkbox.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CritControl {
    pub checked: bool,
    /// The prime that guarantees the critical heal (Recitation): the box is shown
    /// checked and disabled.
    pub forced_by: Option<String>,
}

/// State of the amount field.
#[derive(Clone, Debug, PartialEq)]
pub struct AmountControl {
    /// "Faerie Gauge to spend".
    pub label: String,
    pub value: u32,
    pub rule: AmountRule,
}

impl AmountControl {
    /// "10-100, steps of 10".
    pub fn range_text(&self) -> String {
        format!(
            "{}\u{2013}{}, steps of {}",
            self.rule.min, self.rule.max, self.rule.step
        )
    }
}

/// The number the amount field commits for a typed value: whole and not negative. The
/// store brings it into the rule.
pub fn amount_from_input(typed: f64) -> u32 {
    if typed.is_finite() && typed > 0.0 {
        typed.round().min(f64::from(u32::MAX)) as u32
    } else {
        0
    }
}

#[cfg(test)]
mod tests;
