//! Effect spans: what each effect of a placed cast really does, with its own start
//! and end. A cast is more than one thing: a percentage window, a barrier per
//! status, heals over time, heals that wait for an HP threshold, effects that
//! start on a hit. Each is a span, so a reader can draw what is active and show
//! that an effect ended (a barrier used up, a trigger resolved) where it did.
//!
//! The spans are derived after the damage walk from the walk's per-instance state
//! (pools, hit counters, the hits that started effects), the folded damage chips
//! (HP thresholds) and the resolved window. Nothing here is saved.

use super::barrier_size::resolved_barrier;
use super::cast_resolution::{resolved_form, ResolvedCast, WindowEndCause};
use super::damage::{DamageByTime, MitInstanceState, PoolEnd, PoolOutcome};
use super::mit_windows::InstanceWindow;
pub use super::types::EffectKind;
use super::types::{
    instance_active_duration_seconds, instance_reaches, EffectStart, HitTrigger,
    MitigationInstance, MitigationType, Roster, SecondaryEffect,
};

/// Whether two times are the same second.
const SAME_SECOND: f64 = 1e-9;

/// Why a span ended where it did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpanEnd {
    /// It ran its time.
    Natural,
    /// Hits used the barrier up.
    Absorbed,
    /// A later cast put its own pool in its place.
    Replaced,
    /// Another action took it away.
    Removed,
    /// A spreading cast took it over.
    Spread,
    /// An early end, a follow-up, a dispel or a used-up prime cut it short.
    CutShort,
    /// Its trigger resolved, or its last stack was used.
    Triggered,
    /// An effect that does nothing without its trigger ran out without it.
    NotTriggered,
    /// A pending heal whose HP threshold was never reached: it heals when it runs out.
    Expired,
}

/// One holder's end of a barrier span.
#[derive(Clone, Debug, PartialEq)]
pub struct HolderSpan {
    pub slot_index: usize,
    pub end: f64,
    pub cause: SpanEnd,
}

/// What a tick on a span stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpanTickKind {
    /// A shield of a renewing barrier broke and came back.
    ShieldBroke,
    /// A hit used one stack of a hit counter.
    StackUsed,
}

/// A shield break or a stack use inside a span.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpanTick {
    pub at: f64,
    pub kind: SpanTickKind,
    /// Stacks (renewals) left after it.
    pub left: u8,
}

/// One effect of one placed cast.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectSpan {
    pub kind: EffectKind,
    /// "Rampart", "Galvanize", "Catalyze", "Earth's Resolve".
    pub name: String,
    /// The cast's own active window.
    pub main: bool,
    /// Fight-clock seconds.
    pub start: f64,
    /// When the last holder lost it.
    pub end: f64,
    /// `[start, armed_until)` waits for a trigger; `None` = active from the start.
    pub armed_until: Option<f64>,
    /// The cause at `end`.
    pub cause: SpanEnd,
    /// The instance id of the cast that replaced, removed or took it over.
    pub ended_by: Option<String>,
    /// A barrier: one entry per applied pool, in roster order; else empty.
    pub holders: Vec<HolderSpan>,
    /// A spread barrier: the cast that carries it on.
    pub continues_on: Option<String>,
    /// A barrier taken over from this cast.
    pub continued_from: Option<String>,
    /// The main span of an extended window: where the extension begins.
    pub extended_from: Option<f64>,
    /// Shield breaks of a renewing barrier, stack uses of a hit counter.
    pub ticks: Vec<SpanTick>,
    /// Whether the effect changes the damage numbers. Heals over time, pending
    /// heals and plain windows are shown only.
    pub counts: bool,
}

impl EffectSpan {
    /// The first moment a holder lost it; `end` when it has no holders. A party
    /// barrier is whole until here and held by fewer holders until `end`.
    pub fn full_until(&self) -> f64 {
        self.holders
            .iter()
            .map(|h| h.end)
            .reduce(f64::min)
            .unwrap_or(self.end)
    }
}

/// When the last of `spans` ends.
pub fn effects_end(spans: &[EffectSpan]) -> Option<f64> {
    spans.iter().map(|s| s.end).reduce(f64::max)
}

fn span(kind: EffectKind, name: &str, start: f64, end: f64, cause: SpanEnd) -> EffectSpan {
    EffectSpan {
        kind,
        name: name.to_string(),
        main: false,
        start,
        end,
        armed_until: None,
        cause,
        ended_by: None,
        holders: Vec::new(),
        continues_on: None,
        continued_from: None,
        extended_from: None,
        ticks: Vec::new(),
        counts: matches!(kind, EffectKind::Mitigation | EffectKind::Barrier),
    }
}

/// What every span of one cast is read from.
struct Cast<'a> {
    inst: &'a MitigationInstance,
    ty: &'a MitigationType,
    resolved: Option<&'a ResolvedCast>,
    state: Option<&'a MitInstanceState>,
    damage: Option<&'a DamageByTime>,
    roster: &'a Roster,
    /// Resolved end of the window, and why it ends there.
    window_end: f64,
    window_cause: WindowEndCause,
    /// Where the walk cut everything the cast does short.
    cut: Option<f64>,
    /// When and by which cast a later cast of its group put its mitigation out.
    overwritten: Option<(f64, String)>,
}

impl Cast<'_> {
    fn start(&self) -> f64 {
        self.inst.effect_time
    }

    /// The roster slots the cast's effects sit on.
    fn holders(&self) -> impl Iterator<Item = usize> + '_ {
        self.roster
            .iter()
            .enumerate()
            .filter(|(_, p)| instance_reaches(self.ty, self.inst, &p.id))
            .map(|(i, _)| i)
    }

    /// The pools the walk applied, in roster order.
    fn applied_pools(&self) -> impl Iterator<Item = &PoolOutcome> {
        self.state.into_iter().flat_map(|s| s.applied_pools())
    }

    /// The first second in `[from, until]` (`until` excluded when it is a cut end) at
    /// which a holder is at or below / below `percent` of its max HP after a hit.
    fn first_hp_threshold(
        &self,
        trigger: HitTrigger,
        from: f64,
        until: f64,
        until_inclusive: bool,
    ) -> Vec<f64> {
        let (percent, strict) = match trigger {
            HitTrigger::HpAtOrBelow(p) => (p, false),
            HitTrigger::HpBelow(p) => (p, true),
            _ => return Vec::new(),
        };
        let Some(damage) = self.damage else {
            return Vec::new();
        };
        let holders: Vec<usize> = self.holders().collect();
        holders
            .into_iter()
            .filter_map(|slot| {
                damage
                    .iter()
                    .filter(|(t, _)| *t >= from && (*t < until || (until_inclusive && *t == until)))
                    .filter(|(_, results)| {
                        results[slot].is_some_and(|r| {
                            let lhs = r.hp_after * 100.0;
                            let rhs = percent * r.max_hp;
                            if strict {
                                lhs < rhs
                            } else {
                                lhs <= rhs
                            }
                        })
                    })
                    .map(|(t, _)| t)
                    .reduce(f64::min)
            })
            .collect()
    }
}

/// The spans of one placed cast, in display order: the main window, one barrier
/// span per status, then the secondary effects in the type's order.
///
/// `window` is the cast's resolved window; `None` for a cast that took no part in
/// the walk (it is blocked), which gets its natural spans, as does a cast without
/// `state`. `damage` holds the folded damage chips the HP thresholds are read from.
#[allow(clippy::too_many_arguments)]
pub fn cast_effects(
    inst: &MitigationInstance,
    ty: &MitigationType,
    resolved: Option<&ResolvedCast>,
    window: Option<&InstanceWindow>,
    state: Option<&MitInstanceState>,
    damage: Option<&DamageByTime>,
    roster: &Roster,
    overwritten: Option<(f64, String)>,
) -> Vec<EffectSpan> {
    let natural_len = instance_active_duration_seconds(ty, Some(inst));
    let (window_end, window_cause) = match window {
        Some(w) => (w.end, w.cause),
        None => (inst.effect_time + natural_len, WindowEndCause::Natural),
    };
    let cast = Cast {
        inst,
        ty,
        resolved,
        state,
        damage,
        roster,
        window_end,
        window_cause,
        cut: state.and_then(|s| s.dispelled_at),
        overwritten,
    };
    let mut spans = Vec::new();
    spans.extend(main_span(&cast, natural_len));
    if window.is_some() {
        spans.extend(barrier_spans(&cast));
    } else {
        spans.extend(natural_barrier_span(&cast, natural_len));
    }
    for (k, effect) in ty.secondary.iter().enumerate() {
        spans.extend(secondary_span(&cast, k, effect));
    }
    spans
}

// ─── The main window ────────────────────────────────────────────────────────

fn main_span(cast: &Cast<'_>, natural_len: f64) -> Option<EffectSpan> {
    let ty = cast.ty;
    if ty.duration_seconds <= 0.0 {
        return None;
    }
    let has_percent = ty.mitigation_per_type.has_nonzero_magnitude()
        || ty.max_hp_buff_pct.is_some()
        || ty.heal_modifier.is_some();
    let means_something = has_percent
        || ty.tiers.is_some()
        || ty.hit_counter.is_some()
        || ty.death_trigger.is_some()
        || ty.extended_by.is_some()
        || ty.ends_on.is_some();
    let has_barrier = resolved_barrier(ty, cast.resolved)
        .is_some_and(|_| !cast.resolved.is_some_and(|r| r.no_barrier));
    let starts_with_the_cast = ty
        .secondary
        .iter()
        .any(|e| e.start.at_cast_offset() == Some(0.0));
    if !means_something && (has_barrier || starts_with_the_cast) {
        return None;
    }

    let start = cast.start();
    let name = resolved_form(ty, cast.resolved).map_or(ty.name.as_str(), |f| f.name.as_str());
    let kind = if has_percent {
        EffectKind::Mitigation
    } else {
        EffectKind::Window
    };
    let mut out = span(kind, name, start, cast.window_end, SpanEnd::Natural);
    out.main = true;
    if let Some(cut) = cast.cut.filter(|c| *c < cast.window_end) {
        out.end = cut;
        out.cause = SpanEnd::CutShort;
    } else if matches!(
        cast.window_cause,
        WindowEndCause::Override | WindowEndCause::FollowUp | WindowEndCause::Consumed
    ) {
        out.cause = SpanEnd::CutShort;
    }
    if let Some((at, by)) = cast.overwritten.as_ref().filter(|(at, _)| *at < out.end) {
        out.end = *at;
        out.cause = SpanEnd::Replaced;
        out.ended_by = Some(by.clone());
    }
    if ty.extended_by.is_some()
        && cast.window_cause == WindowEndCause::Extended
        && out.end > start + natural_len + SAME_SECOND
    {
        out.extended_from = Some(start + natural_len);
    }

    let Some(state) = cast.state else {
        if ty.death_trigger.is_some() {
            out.armed_until = Some(out.end);
        }
        return Some(out);
    };
    if let Some(counter) = &ty.hit_counter {
        let total = usize::from(counter.stacks);
        out.ticks = state
            .counter_hits
            .iter()
            .enumerate()
            .map(|(i, at)| SpanTick {
                at: *at,
                kind: SpanTickKind::StackUsed,
                left: total.saturating_sub(i + 1) as u8,
            })
            .collect();
        if let Some(ended) = state.counter_ended_at.filter(|e| *e <= out.end) {
            out.end = ended;
            out.cause = SpanEnd::Triggered;
        }
    }
    if ty.ends_on == Some(HitTrigger::Hit) {
        let first = state
            .triggers
            .iter()
            .filter(|t| t.effect.is_none())
            .map(|t| t.at)
            .reduce(f64::min);
        if let Some(at) = first.filter(|a| *a <= out.end) {
            out.end = at;
            out.cause = SpanEnd::Triggered;
        }
    }
    if let Some(death) = &ty.death_trigger {
        match state.death_triggered_at {
            Some(at) => {
                out.name = death.name.clone();
                out.armed_until = Some(at);
                out.end = at + death.seconds;
                out.cause = SpanEnd::Natural;
            }
            None => out.armed_until = Some(out.end),
        }
    }
    Some(out)
}

// ─── Barriers ───────────────────────────────────────────────────────────────

fn pool_cause(end: PoolEnd) -> SpanEnd {
    match end {
        PoolEnd::Expired | PoolEnd::NotApplied => SpanEnd::Natural,
        PoolEnd::Consumed => SpanEnd::Absorbed,
        PoolEnd::Replaced => SpanEnd::Replaced,
        PoolEnd::Removed => SpanEnd::Removed,
        PoolEnd::Spread => SpanEnd::Spread,
        PoolEnd::CutShort => SpanEnd::CutShort,
    }
}

/// The renewals of `pool` that were used, as ticks with the stacks left after each.
/// A break that ended the pool used up its last shield: it is the end, not a tick.
fn pool_ticks(pool: &PoolOutcome) -> Vec<SpanTick> {
    let ended_on_last_break =
        pool.end == PoolEnd::Consumed && pool.breaks.last() == Some(&pool.ended_at);
    let used = pool.breaks.len() - usize::from(ended_on_last_break);
    let renewals = usize::from(pool.stacks_left) + used;
    pool.breaks[..used]
        .iter()
        .enumerate()
        .map(|(i, at)| SpanTick {
            at: *at,
            kind: SpanTickKind::ShieldBroke,
            left: renewals.saturating_sub(i + 1) as u8,
        })
        .collect()
}

/// One barrier span per status among the pools the walk applied, in the order the
/// statuses first appear.
fn barrier_spans(cast: &Cast<'_>) -> Vec<EffectSpan> {
    let mut keys: Vec<&str> = Vec::new();
    for pool in cast.applied_pools() {
        if !keys.contains(&pool.status_key.as_str()) {
            keys.push(&pool.status_key);
        }
    }
    keys.into_iter()
        .map(|key| {
            let pools: Vec<&PoolOutcome> = cast
                .applied_pools()
                .filter(|p| p.status_key == key)
                .collect();
            barrier_span(cast, key, &pools)
        })
        .collect()
}

fn barrier_span(cast: &Cast<'_>, key: &str, pools: &[&PoolOutcome]) -> EffectSpan {
    let start = pools
        .iter()
        .map(|p| p.applied_at)
        .reduce(f64::min)
        .unwrap_or(cast.start());
    let holders: Vec<HolderSpan> = pools
        .iter()
        .map(|p| HolderSpan {
            slot_index: p.slot_index,
            end: p.ended_at,
            cause: pool_cause(p.end),
        })
        .collect();
    let end = holders
        .iter()
        .map(|h| h.end)
        .reduce(f64::max)
        .unwrap_or(start);
    // At the last moment, the cause most of the last holders share.
    let last: Vec<(usize, &HolderSpan)> = holders
        .iter()
        .enumerate()
        .filter(|(_, h)| h.end == end)
        .collect();
    let (mut chosen, mut most) = (last[0].0, 0);
    for (i, h) in &last {
        let shared = last.iter().filter(|(_, o)| o.cause == h.cause).count();
        if shared > most {
            (chosen, most) = (*i, shared);
        }
    }
    let cause = holders[chosen].cause;
    let ended_by = pools[chosen].ended_by.clone();
    let mut ticks: Vec<SpanTick> = pools.iter().flat_map(|p| pool_ticks(p)).collect();
    ticks.sort_by(|a, b| a.at.total_cmp(&b.at));
    ticks.dedup_by(|b, a| {
        let same = (a.at - b.at).abs() <= SAME_SECOND;
        if same {
            a.left = a.left.min(b.left);
        }
        same
    });
    let spreads_here = cast
        .ty
        .spreads_pool
        .as_ref()
        .is_some_and(|s| s.status.key == key);
    let mut out = span(
        EffectKind::Barrier,
        &pools[0].status_name,
        start,
        end,
        cause,
    );
    out.continues_on = ended_by.clone().filter(|_| cause == SpanEnd::Spread);
    out.ended_by = ended_by;
    out.continued_from = cast
        .state
        .and_then(|s| s.spread_from_instance_id.clone())
        .filter(|_| spreads_here);
    out.holders = holders;
    out.ticks = ticks;
    out
}

/// The barrier of a cast the walk did not run, at its natural length.
fn natural_barrier_span(cast: &Cast<'_>, natural_len: f64) -> Option<EffectSpan> {
    let barrier = resolved_barrier(cast.ty, cast.resolved)
        .filter(|_| !cast.resolved.is_some_and(|r| r.no_barrier))?;
    let name = barrier
        .status
        .as_ref()
        .map_or(cast.ty.name.as_str(), |s| s.name.as_str());
    let start = cast.start();
    let length = barrier.duration_seconds.unwrap_or(natural_len);
    Some(span(
        EffectKind::Barrier,
        name,
        start,
        start + length,
        SpanEnd::Natural,
    ))
}

// ─── Secondary effects ──────────────────────────────────────────────────────

fn secondary_span(cast: &Cast<'_>, k: usize, effect: &SecondaryEffect) -> Option<EffectSpan> {
    let start = cast.start();
    let mut out = match effect.start {
        EffectStart::AtCast { offset_seconds } => {
            at_cast_span(cast, effect, start + offset_seconds)?
        }
        EffectStart::OnTrigger {
            trigger,
            else_at_window_end,
        } => on_trigger_span(cast, k, effect, trigger, else_at_window_end),
    };
    out.counts = effect.kind == EffectKind::Mitigation;
    Some(out)
}

fn at_cast_span(cast: &Cast<'_>, effect: &SecondaryEffect, start: f64) -> Option<EffectSpan> {
    // An effect that would start at or after the cut never starts.
    if cast.cut.is_some_and(|c| start >= c) {
        return None;
    }
    let natural_end = start + effect.duration_seconds;
    let (end, cut_short) = match cast.cut.filter(|c| *c < natural_end) {
        Some(c) => (c, true),
        None => (natural_end, false),
    };
    let mut out = span(
        effect.kind,
        &effect.name,
        start,
        end,
        if cut_short {
            SpanEnd::CutShort
        } else {
            SpanEnd::Natural
        },
    );
    let pending = effect.kind == EffectKind::PendingHeal;
    match effect.ends_on {
        Some(threshold) => {
            // It waits the whole time for the HP threshold and resolves at the
            // first hit that reaches it.
            let first = cast
                .first_hp_threshold(threshold, start, end, !cut_short)
                .into_iter()
                .reduce(f64::min);
            match first {
                Some(at) => {
                    out.end = at;
                    out.cause = SpanEnd::Triggered;
                }
                None if pending && !cut_short => out.cause = SpanEnd::Expired,
                None => {}
            }
            out.armed_until = Some(out.end);
        }
        None if pending && !cut_short => out.cause = SpanEnd::Expired,
        None => {}
    }
    Some(out)
}

fn on_trigger_span(
    cast: &Cast<'_>,
    k: usize,
    effect: &SecondaryEffect,
    trigger: HitTrigger,
    else_at_window_end: bool,
) -> EffectSpan {
    let start = cast.start();
    // Arming ends where the window does; for a barrier trigger, where the barrier did.
    let holders: Vec<usize> = cast.holders().collect();
    let pools: Vec<&PoolOutcome> = cast
        .applied_pools()
        .filter(|p| holders.contains(&p.slot_index))
        .collect();
    let barrier_trigger = matches!(
        trigger,
        HitTrigger::BarrierAbsorbed | HitTrigger::BarrierEnded
    );
    let uncut_arm_end = if barrier_trigger {
        pools
            .iter()
            .map(|p| p.ended_at)
            .reduce(f64::max)
            .unwrap_or(cast.window_end)
    } else {
        cast.window_end
    };
    let cut = cast.cut.filter(|c| *c <= uncut_arm_end);
    let arm_end = cut.unwrap_or(uncut_arm_end);

    let mut fires: Vec<f64> = match trigger {
        HitTrigger::Hit | HitTrigger::HpLoss => cast
            .state
            .into_iter()
            .flat_map(|s| s.triggers.iter())
            .filter(|t| t.effect == Some(k))
            .map(|t| t.at)
            .collect(),
        HitTrigger::HpAtOrBelow(_) | HitTrigger::HpBelow(_) => {
            cast.first_hp_threshold(trigger, start, arm_end, cut.is_none())
        }
        HitTrigger::BarrierAbsorbed => pools
            .iter()
            .filter(|p| p.end == PoolEnd::Consumed)
            .map(|p| p.ended_at)
            .collect(),
        HitTrigger::BarrierEnded => pools
            .iter()
            .filter(|p| matches!(p.end, PoolEnd::Consumed | PoolEnd::Expired))
            .map(|p| p.ended_at)
            .collect(),
    };
    fires.retain(|t| cut.is_none_or(|c| *t < c));

    let first = fires.iter().copied().reduce(f64::min);
    let last = fires.iter().copied().reduce(f64::max);
    let mut out = span(
        effect.kind,
        &effect.name,
        start,
        arm_end,
        SpanEnd::NotTriggered,
    );
    match (first, last) {
        (Some(first), Some(last)) => {
            out.armed_until = Some(first);
            out.end = last + effect.duration_seconds;
            out.cause = SpanEnd::Natural;
        }
        _ if cut.is_some() => {
            out.armed_until = Some(arm_end);
            out.cause = SpanEnd::CutShort;
        }
        _ if else_at_window_end => {
            out.armed_until = Some(arm_end);
            out.end = arm_end + effect.duration_seconds;
            out.cause = SpanEnd::Natural;
        }
        _ => out.armed_until = Some(arm_end),
    }
    if let Some(c) = cast
        .cut
        .filter(|c| *c < out.end && out.cause == SpanEnd::Natural)
    {
        out.end = c;
        out.cause = SpanEnd::CutShort;
    }
    out
}

#[cfg(test)]
#[path = "effects_tests.rs"]
mod tests;
