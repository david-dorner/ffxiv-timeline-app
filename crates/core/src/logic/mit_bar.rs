//! Pure computations behind the canvas mit bar and its gated-child overlay.
//!
//! | Function | What |
//! |---|---|
//! | [`DRAG_THRESHOLD_PX`] | click-vs-drag threshold |
//! | [`DragGesture`] | pointer gesture state machine shared by the bar move-drag, the held-duration resize and the child-icon drag (snap `start + round(dx / px_per_sec)`, clamp, commit-or-select) |
//! | [`bar_target_state`] | needs-target / target-unset / picked target slot |
//! | [`bar_title`], [`bar_notes`] | bar tooltip: the base lines, one line per effect span, then what the cast resolution added |
//! | [`bar_name`], [`bar_magnitude`], [`bar_icon_candidates`] | the name, magnitude and icon of the form a cast resolved to |
//! | [`span_lines`], [`armed_title`], [`mark_title`] | the wording of an effect span, of its armed part and of the marks on its row |
//! | [`no_shield_kind`], [`no_shield_note`] | a barrier cast that put no shield anywhere |
//! | [`applies_to`] | the "3/8" badge and the slot list of an instance limited to some slots |
//! | [`held_extension_title`], [`resize_handle_title`] | held-ability tooltips |
//! | [`conditional_marker`] | conditional / dispel marker visibility, tooltip, `right` offset (`+ 2`) |
//! | [`child_exec_zone`], [`child_render_times`], [`child_icon_title`] | child overlay inputs / tooltip |
//! | [`Zone`], [`open_zone_start_px`], [`bar_zone`] | the cast zone and the open zone of a GCD bar: a click in the open zone of a selected bar casts again |
//! | [`ChildAddArgs`], [`free_child_row`], [`child_add_time`] | where a child or follow-up goes when added from a click, the badge or the inspector |
//!
//! Not extracted (view-only): pointer capture, style composition, the target
//! picker popover wiring (its rules live in `logic::target_picker`), and the
//! auto-open picker (a one-shot view concern: open the picker on first render of a
//! freshly placed target mit that still has `target_unset`, but not for an instance
//! re-created by undo/redo).

use super::damage_chip::slot_label;
use super::mit_bar_geometry::{EffectMark, MarkKind};
use super::timeline_constants::seconds_to_timecode;
use crate::domain::barrier_size::resolved_barrier;
use crate::domain::cast_resolution::{resolved_form, ResolvedCast, WindowEndCause};
use crate::domain::damage::MitInstanceState;
use crate::domain::effects::{EffectSpan, SpanEnd};
use crate::domain::placement::{
    child_zone, first_free_child_time, ParentWindow, SecRange, GATED_CHILD_MIN_GAP_SECONDS,
};
use crate::domain::targeting::targeting_for_mit;
use crate::domain::types::{
    format_mit_magnitude, format_mit_magnitude_for, round_half_up, EffectKind, EffectStart,
    FormBarrier, HitTrigger, MitAffects, MitigationInstance, MitigationType, PlayerSlot,
    SecondaryEffect,
};
use crate::state::timeline_store::child_spawn_positions;
use crate::util::format_number;

/// Pixel distance the pointer must travel after pointerdown before the gesture is a
/// drag. Below the threshold, pointerup is a click.
pub const DRAG_THRESHOLD_PX: f64 = 3.0;

/// What pointerup should do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GestureEnd {
    /// Never crossed the threshold: a click (select the instance).
    Select,
    /// Dragged and the value changed: write it.
    Commit(f64),
    /// Dragged back to the starting value: write nothing.
    NoChange,
}

/// One pointer gesture over a seconds-valued quantity (a bar's effect_time, a held
/// duration, a child's effect_time). Created on pointerdown with the legal range
/// snapshot (`bar_drag_range` / `child_drag_range` / held min..max); `move_to` on
/// pointermove; `end` on pointerup. Pointer-id matching and capture stay in the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragGesture {
    pub start_cursor_x: f64,
    pub start_value: f64,
    pub min: f64,
    pub max: f64,
    pub dragging: bool,
}

impl DragGesture {
    pub fn begin(start_cursor_x: f64, start_value: f64, min: f64, max: f64) -> DragGesture {
        DragGesture {
            start_cursor_x,
            start_value,
            min,
            max,
            dragging: false,
        }
    }

    /// A bar move-drag over its legal `range`. A bar that already overlaps a neighbour
    /// is dragged to the nearest legal edge, as the clamp says. When the neighbours leave
    /// no legal position at all (`min > max`) the clamp would throw the bar to the floor
    /// or past the end of the fight, so the range collapses to the bar's own time and the
    /// bar stays where it is.
    pub fn begin_bar(start_cursor_x: f64, effect_time: f64, range: SecRange) -> DragGesture {
        if range.min_sec > range.max_sec {
            DragGesture::begin(start_cursor_x, effect_time, effect_time, effect_time)
        } else {
            DragGesture::begin(start_cursor_x, effect_time, range.min_sec, range.max_sec)
        }
    }

    /// `None` while still under [`DRAG_THRESHOLD_PX`] (and not yet dragging);
    /// otherwise the snapped, clamped value to render: whole
    /// seconds, matching placement's snap.
    pub fn move_to(&mut self, cursor_x: f64, px_per_sec: f64) -> Option<f64> {
        let dx = cursor_x - self.start_cursor_x;
        if !self.dragging {
            if dx.abs() < DRAG_THRESHOLD_PX {
                return None;
            }
            self.dragging = true;
        }
        let raw = self.start_value + round_half_up(dx / px_per_sec);
        Some(self.min.max(self.max.min(raw)))
    }

    /// `drag_value` = the last value `move_to` returned (`None` if none);
    /// `original` = the stored value being edited.
    pub fn end(&self, drag_value: Option<f64>, original: f64) -> GestureEnd {
        if !self.dragging {
            return GestureEnd::Select;
        }
        let final_value = drag_value.unwrap_or(original);
        if final_value != original {
            GestureEnd::Commit(final_value)
        } else {
            GestureEnd::NoChange
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarTargetState {
    pub needs_target: bool,
    /// Needs a target and the selection is incomplete: yellow-dashed "?" badge.
    pub target_unset: bool,
    /// Index in `roster` of the first picked target (`needs_target` only).
    pub target_slot_index: Option<usize>,
}

pub fn bar_target_state(
    instance: &MitigationInstance,
    ty: &MitigationType,
    roster: &[PlayerSlot],
) -> BarTargetState {
    let targeting = targeting_for_mit(instance, ty);
    let needs_target = targeting.max_count > 0;
    let target_unset = needs_target && !targeting.is_complete;
    let target_slot_index = if needs_target {
        targeting
            .selection
            .first()
            .and_then(|first| roster.iter().position(|s| &s.id == first))
    } else {
        None
    };
    BarTargetState {
        needs_target,
        target_unset,
        target_slot_index,
    }
}

/// What the first two lines of a bar tooltip say.
pub struct BarTitleArgs<'a> {
    pub ty: &'a MitigationType,
    /// The type's name, or the name of the form the cast resolved to.
    pub name: &'a str,
    /// See [`bar_magnitude`].
    pub magnitude: &'a str,
    pub effect_time: f64,
    /// The active length: the resolved window, or the held value mid-drag.
    pub active_sec: f64,
    /// The recast of the form the cast resolved to.
    pub recast_sec: f64,
    pub target_unset: bool,
    /// One line per effect span ([`span_lines`]).
    pub spans: &'a [String],
    /// What [`bar_notes`] returned: one line each.
    pub notes: &'a [String],
}

/// Bar tooltip: `"{name} @ {m:ss}\n{magnitude} · {active} / {cd}s cd"`, one line per
/// note, and a warning line when the target is unset.
pub fn bar_title(args: &BarTitleArgs<'_>) -> String {
    let BarTitleArgs {
        ty,
        name,
        magnitude,
        effect_time,
        active_sec,
        recast_sec,
        target_unset,
        spans,
        notes,
    } = *args;
    let title_active = match ty.min_duration_seconds {
        Some(min) => format!(
            "{}s active (held, {}–{}s)",
            format_number(active_sec),
            format_number(min),
            format_number(ty.duration_seconds)
        ),
        None => format!("{}s active", format_number(active_sec)),
    };
    let mut title = format!(
        "{} @ {}\n{} · {} / {}s cd",
        name,
        seconds_to_timecode(effect_time),
        magnitude,
        title_active,
        format_number(recast_sec),
    );
    for line in spans.iter().chain(notes) {
        title.push('\n');
        title.push_str(line);
    }
    if target_unset {
        title.push_str("\n⚠ no target picked — click the ? badge to assign");
    }
    title
}

/// The name a bar shows: the form the cast resolved to, else the type.
pub fn bar_name<'t>(ty: &'t MitigationType, resolved: Option<&ResolvedCast>) -> &'t str {
    resolved_form(ty, resolved).map_or(ty.name.as_str(), |f| f.name.as_str())
}

/// The magnitude line of a bar: the type's, with the barrier of the form the cast
/// resolved to; a tank's potency shield shows in HP when the caster has a Strength.
pub fn bar_magnitude(
    ty: &MitigationType,
    resolved: Option<&ResolvedCast>,
    caster_strength: Option<f64>,
) -> String {
    match resolved_form(ty, resolved).map(|f| &f.barrier) {
        None | Some(FormBarrier::Keep) => format_mit_magnitude_for(ty, caster_strength),
        Some(_) => {
            let mut formed = ty.clone();
            formed.barrier = resolved_barrier(ty, resolved).cloned();
            format_mit_magnitude_for(&formed, caster_strength)
        }
    }
}

/// Icon names to try for a bar, best first: the form's icon, the form's name, the
/// type's name. The first one that has an image wins; the type's always resolves.
pub fn bar_icon_candidates<'t>(
    ty: &'t MitigationType,
    resolved: Option<&ResolvedCast>,
) -> Vec<&'t str> {
    let mut out = Vec::new();
    if let Some(form) = resolved_form(ty, resolved) {
        out.extend(form.icon.as_deref());
        out.push(form.name.as_str());
    }
    out.push(ty.name.as_str());
    out
}

/// The image file key of an icon name: lowercase words joined by underscores.
pub fn icon_key(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join("_")
        .to_lowercase()
}

/// Tooltip of the faded held-extension segment.
pub fn held_extension_title(ty: &MitigationType) -> String {
    format!(
        "Drag the right edge to extend up to {}s",
        format_number(ty.duration_seconds)
    )
}

/// Tooltip of the right-edge resize handle of a held ability.
pub fn resize_handle_title(ty: &MitigationType, held_duration_sec: f64) -> String {
    format!(
        "Hold duration: {}s (drag to {}–{}s)",
        format_number(held_duration_sec),
        format_number(ty.min_duration_seconds.unwrap_or(f64::NAN)),
        format_number(ty.duration_seconds)
    )
}

/// Tooltips of the fixed bar segments.
pub const TARGET_BADGE_TITLE: &str = "Click to pick target";
pub const REMOVE_CHILD_TITLE: &str = "Remove this child";

/// The `+` marker shown on a bar whose conditional bonus / dispel bonus applied.
#[derive(Clone, Debug, PartialEq)]
pub struct ConditionalMarker {
    /// Offset in px from the bar's right edge: flush against the active band's
    /// right edge regardless of dispel-clip, hold extension or zone extension
    /// (`geo.right_of_active_px`); the `+ 2` is cosmetic breathing room.
    pub right_px: f64,
    pub title: &'static str,
}

/// `conditional_bonus_applied` / `dispel_bonus_applied` come from the instance's
/// `MitInstanceState`; `has_conditional_bonus` = `ty.conditional_bonus.is_some()`.
pub fn conditional_marker(
    has_conditional_bonus: bool,
    conditional_bonus_applied: bool,
    dispel_bonus_applied: bool,
    right_of_active_px: f64,
) -> Option<ConditionalMarker> {
    let conditional = has_conditional_bonus && conditional_bonus_applied;
    if !conditional && !dispel_bonus_applied {
        return None;
    }
    Some(ConditionalMarker {
        right_px: right_of_active_px + 2.0,
        title: if dispel_bonus_applied {
            "Barrier bonus active — dispelled effects boosted the shield"
        } else {
            "Conditional bonus active — gate satisfied at cast time"
        },
    })
}

// ── What the effect spans say about a bar ──────────────────────────────────

const SAME_SECOND: f64 = 1e-9;

/// What the wording of a span needs besides the span itself.
pub struct SpanWords<'a> {
    pub ty: &'a MitigationType,
    /// The name and effect time of the cast with this instance id.
    pub cast: &'a dyn Fn(&str) -> Option<(String, f64)>,
    /// Who an HP threshold is read from, as the planner names the slot.
    pub holder: &'a str,
    /// The natural length of the cast's barrier, in seconds.
    pub barrier_natural: Option<f64>,
}

fn stacks(n: usize) -> String {
    format!("{} {}", n, if n == 1 { "stack" } else { "stacks" })
}

fn at(t: f64) -> String {
    seconds_to_timecode(t)
}

/// The secondary effect a span stands for, found by its name.
fn secondary_of<'t>(ty: &'t MitigationType, span: &EffectSpan) -> Option<&'t SecondaryEffect> {
    if span.main {
        return None;
    }
    ty.secondary.iter().find(|e| e.name == span.name)
}

/// Whether the span waits for, or ends at, an HP threshold read from the boss hits.
pub fn has_hp_trigger(ty: &MitigationType, span: &EffectSpan) -> bool {
    secondary_of(ty, span).is_some_and(|e| {
        let on_start = matches!(
            e.start,
            EffectStart::OnTrigger { trigger, .. } if threshold_text(trigger).is_some()
        );
        on_start || e.ends_on.is_some_and(|t| threshold_text(t).is_some())
    })
}

/// "at or below 50% HP", "below 50% HP".
fn threshold_text(trigger: HitTrigger) -> Option<String> {
    match trigger {
        HitTrigger::HpAtOrBelow(p) => Some(format!("at or below {}% HP", format_number(p))),
        HitTrigger::HpBelow(p) => Some(format!("below {}% HP", format_number(p))),
        _ => None,
    }
}

fn is_hit_trigger(trigger: HitTrigger) -> bool {
    matches!(trigger, HitTrigger::Hit | HitTrigger::HpLoss)
}

/// What an armed effect waits for.
fn waits_for(trigger: HitTrigger, holder: &str) -> String {
    match trigger {
        HitTrigger::Hit | HitTrigger::HpLoss => "damage is taken".to_string(),
        HitTrigger::BarrierAbsorbed => "the barrier is absorbed".to_string(),
        HitTrigger::BarrierEnded => "the barrier ends".to_string(),
        HitTrigger::HpAtOrBelow(_) | HitTrigger::HpBelow(_) => {
            format!(
                "{holder} is {}",
                threshold_text(trigger).unwrap_or_default()
            )
        }
    }
}

/// The reason a span ended where it did, as "{verb} at {t}".
fn ending(span: &EffectSpan, w: &SpanWords<'_>) -> String {
    let by = span
        .ended_by
        .as_deref()
        .and_then(|id| (w.cast)(id))
        .map(|(name, _)| name);
    let t = at(span.end);
    match span.cause {
        SpanEnd::Natural => format!("ran out at {t}"),
        SpanEnd::Absorbed => {
            let used = match w.barrier_natural {
                Some(n) => format!(
                    " ({}s of {}s)",
                    format_number(span.end - span.start),
                    format_number(n)
                ),
                None => String::new(),
            };
            format!("absorbed at {t}{used}")
        }
        SpanEnd::Replaced => match by {
            Some(by) => format!("replaced by {by} at {t}"),
            None => format!("replaced at {t}"),
        },
        SpanEnd::Removed => match by {
            Some(by) => format!("removed by {by} at {t}"),
            None => format!("removed at {t}"),
        },
        SpanEnd::Spread => {
            let left = w
                .barrier_natural
                .map(|n| {
                    format!(
                        " ({}s left)",
                        format_number((n - (span.end - span.start)).max(0.0))
                    )
                })
                .unwrap_or_default();
            match by {
                Some(by) => format!("spread by {by} at {t}{left}"),
                None => format!("spread at {t}{left}"),
            }
        }
        SpanEnd::CutShort => format!("cut short at {t}"),
        SpanEnd::Triggered => format!("triggered at {t}"),
        SpanEnd::NotTriggered => format!("not triggered, ran out at {t}"),
        SpanEnd::Expired => format!("ran out at {t}"),
    }
}

/// The lines that say what became of one span: the first line is the span's row
/// tooltip; a party barrier that some holders kept longer adds a second.
pub fn span_lines(span: &EffectSpan, w: &SpanWords<'_>) -> Vec<String> {
    let name = &span.name;
    let (start, end) = (at(span.start), at(span.end));
    let mut lines = Vec::new();
    let trigger = secondary_of(w.ty, span).and_then(|e| match e.start {
        EffectStart::OnTrigger { trigger, .. } => Some(trigger),
        EffectStart::AtCast { .. } => None,
    });
    let fired = span
        .armed_until
        .is_some_and(|a| a < span.end - SAME_SECOND && a > span.start - SAME_SECOND);
    let first = if span.kind == EffectKind::Barrier {
        match (&span.continued_from, span.cause) {
            (Some(from), cause) => {
                let from_text = (w.cast)(from)
                    .map(|(n, t)| format!("{name} from {n} ({})", at(t)))
                    .unwrap_or_else(|| format!("{name} from another cast"));
                let natural = w
                    .barrier_natural
                    .map(|n| format!(" of {}s", format_number(n)))
                    .unwrap_or_default();
                let on = if span.holders.len() > 1 {
                    format!(", on {} players", span.holders.len())
                } else {
                    String::new()
                };
                let tail = if cause == SpanEnd::Natural {
                    String::new()
                } else {
                    format!("; {}", ending(span, w))
                };
                format!(
                    "{from_text}: {start} - {end}, {}s left{natural}{on}{tail}",
                    format_number(span.end - span.start)
                )
            }
            (None, SpanEnd::Natural) => format!("{name}: {start} - {end}"),
            (None, _) => format!("{name}: {}", ending(span, w)),
        }
    } else if span.kind == EffectKind::PendingHeal {
        match span.cause {
            SpanEnd::Triggered => format!("{name}: triggered at {end}"),
            SpanEnd::Expired => {
                format!("{name}: no HP threshold hit, heals when it expires at {end}")
            }
            _ => format!("{name}: {}", ending(span, w)),
        }
    } else if span.armed_until.is_some() {
        match (fired, span.cause) {
            (true, SpanEnd::CutShort) => format!(
                "{name}: started at {}, {}",
                at(span.armed_until.unwrap_or(span.start)),
                ending(span, w)
            ),
            (true, _) => {
                let a = at(span.armed_until.unwrap_or(span.start));
                match trigger {
                    Some(t) if is_hit_trigger(t) => {
                        format!("{name}: started by the hit at {a}, until {end}")
                    }
                    Some(_) => format!("{name}: started at {a}, until {end}"),
                    None => format!("{name}: triggered at {a}, until {end}"),
                }
            }
            (false, SpanEnd::NotTriggered) => match trigger {
                Some(t) if is_hit_trigger(t) => format!("{name}: no damage taken, not started"),
                _ => format!("{name}: not triggered, ran out at {end}"),
            },
            (false, _) => format!("{name}: {}", ending(span, w)),
        }
    } else {
        match span.cause {
            SpanEnd::Natural => match span.extended_from {
                Some(from) => format!("{name}: {start} - {end} (extended from {})", at(from)),
                None => format!("{name}: {start} - {end}"),
            },
            SpanEnd::Triggered if !span.ticks.is_empty() => {
                format!("{name}: last stack used at {end}")
            }
            SpanEnd::Triggered => format!("{name}: ended by the first hit at {end}"),
            _ => format!("{name}: {}", ending(span, w)),
        }
    };
    lines.push(first);
    let full = span.full_until();
    if span.holders.len() > 1 && full < span.end - SAME_SECOND {
        let kept = span
            .holders
            .iter()
            .filter(|h| h.end > full + SAME_SECOND)
            .count();
        lines.push(format!(
            "{name}: {kept} of {} still shielded from {}",
            span.holders.len(),
            at(full)
        ));
    }
    lines
}

/// The tooltip of the part of a span that waits for its trigger.
pub fn armed_title(span: &EffectSpan, w: &SpanWords<'_>) -> String {
    let until = at(span.armed_until.unwrap_or(span.end));
    let wait = match secondary_of(w.ty, span) {
        Some(e) => match (e.start, e.ends_on) {
            (EffectStart::OnTrigger { trigger, .. }, _) => waits_for(trigger, w.holder),
            (_, Some(threshold)) => waits_for(threshold, w.holder),
            _ => "its trigger".to_string(),
        },
        None if w.ty.death_trigger.is_some() => "a lethal hit".to_string(),
        None => "its trigger".to_string(),
    };
    format!("{}: waits until {wait} (until {until})", span.name)
}

/// The tooltip of a mark of an effect row.
pub fn mark_title(mark: &EffectMark, span: &EffectSpan, w: &SpanWords<'_>) -> String {
    match mark.kind {
        MarkKind::AbsorbedCap if !span.ticks.is_empty() => {
            format!("Last shield absorbed at {}", at(mark.at))
        }
        MarkKind::BreakTick => {
            let t = at(mark.at);
            match mark.stacks_left {
                Some(0) => format!("Shield broke at {t} - no stacks left"),
                Some(n) => format!("Shield broke at {t} - {} left", stacks(usize::from(n))),
                None => {
                    let lost = span
                        .holders
                        .iter()
                        .filter(|h| (h.end - mark.at).abs() <= SAME_SECOND)
                        .count();
                    format!(
                        "{}: absorbed on {lost} of {} at {t}",
                        span.name,
                        span.holders.len()
                    )
                }
            }
        }
        MarkKind::StackTick => {
            let t = at(mark.at);
            match mark.stacks_left {
                Some(0) | None => format!("Last stack used at {t}"),
                Some(n) => format!("Stack used at {t} - {} left", stacks(usize::from(n))),
            }
        }
        _ => span_lines(span, w).swap_remove(0),
    }
}

/// Why a barrier cast has no shield on its bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoShieldKind {
    /// A prime turned the cast into healing.
    Prime,
    /// The recipients' standing pools kept the new one out.
    KeptOut,
    /// Nothing was applied and nothing says why.
    Nothing,
}

/// `Some` when the cast should have put a pool on someone and put none anywhere.
/// An instance that was left out of the display walk (`blocked`) never did.
pub fn no_shield_kind(
    ty: &MitigationType,
    resolved: Option<&ResolvedCast>,
    state: Option<&MitInstanceState>,
    blocked: bool,
) -> Option<NoShieldKind> {
    let expects_pool = resolved_barrier(ty, resolved).is_some() || ty.spreads_pool.is_some();
    if blocked || !expects_pool || state.is_some_and(|s| s.applied_pools().next().is_some()) {
        return None;
    }
    Some(if resolved.is_some_and(|r| r.no_barrier) {
        NoShieldKind::Prime
    } else if state.is_some_and(|s| !s.pools.is_empty()) {
        NoShieldKind::KeptOut
    } else {
        NoShieldKind::Nothing
    })
}

/// The tooltip line of a bar without a shield. `prime` names the status that
/// turned the cast into healing, `holder` the one whose pool kept it out.
pub fn no_shield_note(kind: NoShieldKind, prime: Option<&str>, holder: Option<&str>) -> String {
    match (kind, prime, holder) {
        (NoShieldKind::Prime, Some(prime), _) => {
            format!("{prime}: healing instead of a barrier")
        }
        (NoShieldKind::Prime, None, _) => "Healing instead of a barrier".to_string(),
        (NoShieldKind::KeptOut, _, Some(holder)) => {
            format!("No shield: {holder} already stands")
        }
        _ => "No shield".to_string(),
    }
}

/// The badge text and the slot list of an instance limited to some slots; `None`
/// when it is not limited (or the list names every slot, or none that exists).
pub fn applies_to(
    inst: &MitigationInstance,
    ty: &MitigationType,
    roster: &[PlayerSlot],
) -> Option<(String, String)> {
    if ty.affects != MitAffects::Party && ty.spreads_pool.is_none() {
        return None;
    }
    let only = inst.only_slot_ids.as_deref()?;
    let named: Vec<&PlayerSlot> = roster.iter().filter(|s| only.contains(&s.id)).collect();
    if named.is_empty() || named.len() >= roster.len() {
        return None;
    }
    let labels: Vec<String> = named.iter().map(|s| slot_label(s)).collect();
    Some((
        format!("{}/{}", named.len(), roster.len()),
        format!("Applies to: {}", labels.join(", ")),
    ))
}

/// What a bar's tooltip says beyond its span lines.
pub struct BarNoteArgs<'a> {
    pub inst: &'a MitigationInstance,
    pub ty: &'a MitigationType,
    pub resolved: Option<&'a ResolvedCast>,
    pub roster: &'a [PlayerSlot],
    /// Name of the follow-up that ended the window.
    pub follow_up: Option<&'a str>,
    /// Name of the cast that used this prime up.
    pub used_by: Option<&'a str>,
    /// The line of [`no_shield_note`], when the bar has no shield.
    pub no_shield: Option<String>,
}

pub fn bar_notes(args: &BarNoteArgs<'_>) -> Vec<String> {
    let BarNoteArgs {
        inst,
        ty,
        resolved,
        roster,
        follow_up,
        used_by,
        ref no_shield,
    } = *args;
    let mut notes = Vec::new();
    if let Some(note) = no_shield {
        notes.push(note.clone());
    }
    if let Some(r) = resolved {
        match r.window_end_cause {
            WindowEndCause::Override => {
                notes.push(format!("Ended early at {}", at(r.window_end)));
            }
            WindowEndCause::FollowUp => match follow_up {
                Some(name) => notes.push(format!("Ended at {} by {}", at(r.window_end), name)),
                None => notes.push(format!("Ended at {}", at(r.window_end))),
            },
            WindowEndCause::Consumed | WindowEndCause::Natural | WindowEndCause::Extended => {}
        }
        if !ty.primes.is_empty() {
            match (&r.consumed_by, used_by) {
                (Some((_, t)), Some(name)) => notes.push(format!("Used by {} at {}", name, at(*t))),
                (Some((_, t)), None) => notes.push(format!("Used at {}", at(*t))),
                (None, _) => notes.push("Not used".to_string()),
            }
        }
    }
    if let Some((_, list)) = applies_to(inst, ty, roster) {
        notes.push(list);
    }
    notes
}

/// Drag clamp uses the library-default exec zone; geometry consumes it too.
pub fn child_exec_zone(child_type: &MitigationType, parent_type: &MitigationType) -> f64 {
    child_type
        .execution_zone_seconds
        .unwrap_or(parent_type.duration_seconds)
}

/// Child and parent render times, as a pair. While the parent drags, children follow by the
/// same delta (`parent_drag_delta`). While THIS child drags, its own override takes
/// precedence (the parent isn't moving).
pub fn child_render_times(
    child_effect_time: f64,
    parent_effect_time: f64,
    drag_child_t: Option<f64>,
    parent_drag_delta: f64,
) -> (f64, f64) {
    (
        drag_child_t.unwrap_or(child_effect_time + parent_drag_delta),
        parent_effect_time + parent_drag_delta,
    )
}

/// Tooltip of a gated child's icon / extension band.
pub fn child_icon_title(
    child_type: &MitigationType,
    render_child_t: f64,
    parent_type: &MitigationType,
) -> String {
    format!(
        "{} @ {}\n{} · gated by {}",
        child_type.name,
        seconds_to_timecode(render_child_t),
        format_mit_magnitude(child_type),
        parent_type.name
    )
}

/// Which part of a repeatable bar the pointer is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    /// The bar proper: a click selects it, a drag moves it.
    Cast,
    /// Ground where another cast of the same lane may already be made: on a selected
    /// bar a click casts again there.
    Open,
}

/// Where the open zone of a bar starts, in pixels from its left edge. Only a GCD cast
/// has one (a longer effect than its recast leaves room to cast it again inside it),
/// and only when the drawn bar reaches past `max(icon, recast)`; `None` for every
/// other bar, which is all cast zone.
pub fn open_zone_start_px(
    gcd: bool,
    icon_right_px: f64,
    footprint_sec: f64,
    px_per_sec: f64,
    drawn_end_px: f64,
) -> Option<f64> {
    if !gcd {
        return None;
    }
    let start = icon_right_px.max(footprint_sec * px_per_sec);
    (drawn_end_px > start).then_some(start)
}

/// The zone of the bar at `x_px` pixels from its left edge.
pub fn bar_zone(x_px: f64, open_start_px: Option<f64>, drawn_end_px: f64) -> Zone {
    match open_start_px {
        Some(start) if x_px >= start && x_px < drawn_end_px => Zone::Open,
        _ => Zone::Cast,
    }
}

/// What [`child_add_time`] needs to know about the parent.
pub struct ChildAddArgs<'a> {
    pub parent: &'a MitigationInstance,
    pub parent_type: &'a MitigationType,
    pub child_type: &'a MitigationType,
    pub parent_window: &'a ParentWindow,
    /// Every child of the parent, of any type.
    pub siblings: &'a [MitigationInstance],
    pub fight_duration_sec: f64,
}

/// The first charge row of `child_type` that holds no child of the parent.
pub fn free_child_row(child_type: &MitigationType, siblings: &[MitigationInstance]) -> Option<u32> {
    (0..child_type.max_charges).find(|row| {
        !siblings
            .iter()
            .any(|m| m.type_id == child_type.id && m.charge_row.unwrap_or(0.0) == f64::from(*row))
    })
}

/// When a child of the parent is added in charge row `row`. With `wanted` (a second the
/// user pointed at): that second when it lies in the child's zone and keeps the gap to
/// the other charges of its own type, else `None`. Without it: the default place, the
/// type's own spawn position moved past the seconds the parent's other children hold,
/// clamped to the zone. `None` when the zone is empty.
pub fn child_add_time(args: &ChildAddArgs<'_>, row: u32, wanted: Option<f64>) -> Option<f64> {
    let ChildAddArgs {
        parent,
        parent_type,
        child_type,
        parent_window,
        siblings,
        fight_duration_sec,
    } = *args;
    let SecRange {
        min_sec: zone_min,
        max_sec: zone_max,
    } = child_zone(parent, parent_type, child_type, parent_window).sec_range(fight_duration_sec);
    if zone_min > zone_max {
        return None;
    }
    let same_type: Vec<&MitigationInstance> = siblings
        .iter()
        .filter(|m| m.type_id == child_type.id)
        .collect();
    if let Some(t) = wanted {
        let gap_kept = child_type.max_charges <= 1
            || same_type
                .iter()
                .all(|s| (s.effect_time - t).abs() >= GATED_CHILD_MIN_GAP_SECONDS);
        return (t >= zone_min && t <= zone_max && gap_kept).then_some(t);
    }
    let clamp = |v: f64| v.min(zone_max).max(zone_min);
    let canonical = child_spawn_positions(parent.effect_time, child_type);
    let sibling_times: Vec<f64> = siblings.iter().map(|m| m.effect_time).collect();
    let wanted = clamp(canonical.get(row as usize).copied().unwrap_or(zone_min));
    let mut candidate = first_free_child_time(wanted, &sibling_times, zone_max);
    for sib in &same_type {
        if (candidate - sib.effect_time).abs() < GATED_CHILD_MIN_GAP_SECONDS {
            let right = sib.effect_time + GATED_CHILD_MIN_GAP_SECONDS;
            let left = sib.effect_time - GATED_CHILD_MIN_GAP_SECONDS;
            let (right_fits, left_fits) = (right <= zone_max, left >= zone_min);
            candidate = clamp(if left_fits && !right_fits {
                left
            } else {
                right
            });
        }
    }
    Some(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::mit_library::get_mit_by_id;
    use crate::domain::effects::{HolderSpan, SpanTick, SpanTickKind};
    use crate::domain::types::Job;

    fn lib(id: &str) -> &'static MitigationType {
        get_mit_by_id(id).expect("library mit")
    }

    fn inst(type_id: &str, slot: &str, targets: &[&str]) -> MitigationInstance {
        MitigationInstance {
            id: "i".into(),
            type_id: type_id.into(),
            player_slot_id: slot.into(),
            effect_time: 10.0,
            target_slot_ids: targets.iter().map(|s| (*s).to_string()).collect(),
            charge_row: None,
            coverage_overrides: vec![],
            parent_instance_id: None,
            held_duration_seconds: None,
            end_after_seconds: None,
            only_slot_ids: None,
            crit: false,
            amount: None,
        }
    }

    #[test]
    fn gesture_below_threshold_is_a_click() {
        let mut g = DragGesture::begin(100.0, 30.0, 0.0, 600.0);
        assert_eq!(g.move_to(102.0, 10.0), None);
        assert_eq!(g.move_to(98.5, 10.0), None);
        assert_eq!(g.end(None, 30.0), GestureEnd::Select);
    }

    #[test]
    fn gesture_snaps_to_whole_seconds_and_clamps() {
        let mut g = DragGesture::begin(100.0, 30.0, 25.0, 40.0);
        // dx = 24px at 10px/s = 2.4s -> round 2
        assert_eq!(g.move_to(124.0, 10.0), Some(32.0));
        // 25.0px => 2.5 rounds half up (round_half_up) -> 3
        assert_eq!(g.move_to(125.0, 10.0), Some(33.0));
        // once dragging, a small dx no longer gates
        assert_eq!(g.move_to(101.0, 10.0), Some(30.0));
        assert_eq!(g.move_to(1000.0, 10.0), Some(40.0));
        assert_eq!(g.move_to(-1000.0, 10.0), Some(25.0));
    }

    fn sec_range(min_sec: f64, max_sec: f64) -> SecRange {
        SecRange { min_sec, max_sec }
    }

    #[test]
    fn a_legal_range_is_used_as_it_is() {
        let mut g = DragGesture::begin_bar(0.0, 30.0, sec_range(10.0, 50.0));
        assert_eq!(g.move_to(-1000.0, 10.0), Some(10.0));
        assert_eq!(g.move_to(1000.0, 10.0), Some(50.0));
    }

    #[test]
    fn a_bar_that_overlaps_its_neighbour_snaps_to_the_nearest_legal_edge() {
        // Rampart at 20 (cooldown to 110) and a second one at 60.
        let first = {
            let mut m = inst("pld.rampart", "s0", &[]);
            m.id = "first".into();
            m.effect_time = 20.0;
            m
        };
        let mut second = first.clone();
        second.id = "second".into();
        second.effect_time = 60.0;
        let ty = lib("pld.rampart");
        let all = [first.clone(), second.clone()];
        let range =
            crate::domain::placement::bar_drag_range(&crate::domain::placement::BarDragRangeArgs {
                instance: &second,
                ty,
                row_siblings: &all,
                partner_instances: &[],
                child_instances: &[],
                fight_duration_sec: 360.0,
                min_sec: Some(-10.0),
                all_mits: &all,
                lookup_mit_type: &|id| get_mit_by_id(id),
                mit_states: &std::collections::HashMap::new(),
            });
        assert_eq!(range, sec_range(110.0, 360.0));
        let mut g = DragGesture::begin_bar(500.0, second.effect_time, range);
        // Any nudge, to either side, lands on the end of the first cooldown.
        let v = g.move_to(504.0, 7.0);
        assert_eq!(v, Some(110.0));
        assert_eq!(g.end(v, 60.0), GestureEnd::Commit(110.0));
        assert_eq!(g.move_to(496.0, 7.0), Some(110.0));
    }

    #[test]
    fn a_bar_with_no_legal_position_never_leaves_its_place() {
        // The clamp would give 130 (above the fight end of 120 and above max 40).
        let mut g = DragGesture::begin_bar(0.0, 60.0, sec_range(130.0, 40.0));
        assert_eq!(g.move_to(50.0, 10.0), Some(60.0));
        assert_eq!(g.move_to(-500.0, 10.0), Some(60.0));
        let v = g.move_to(80.0, 10.0);
        assert_eq!(g.end(v, 60.0), GestureEnd::NoChange);
    }

    #[test]
    fn gesture_end_commits_only_when_the_value_changed() {
        let mut g = DragGesture::begin(0.0, 30.0, 0.0, 600.0);
        let v = g.move_to(50.0, 10.0);
        assert_eq!(g.end(v, 30.0), GestureEnd::Commit(35.0));
        let v = g.move_to(0.1, 10.0);
        assert_eq!(v, Some(30.0));
        assert_eq!(g.end(v, 30.0), GestureEnd::NoChange);
    }

    #[test]
    fn target_state_for_self_and_target_mits() {
        let roster = [
            PlayerSlot::new("s0", Job::WAR),
            PlayerSlot::new("s1", Job::PLD),
        ];
        let rampart =
            bar_target_state(&inst("war.rampart", "s0", &[]), lib("war.rampart"), &roster);
        assert_eq!(
            rampart,
            BarTargetState {
                needs_target: false,
                target_unset: false,
                target_slot_index: None
            }
        );
        let nf = lib("war.nascent_flash");
        let unset = bar_target_state(&inst("war.nascent_flash", "s0", &[]), nf, &roster);
        assert!(unset.needs_target && unset.target_unset);
        assert_eq!(unset.target_slot_index, None);
        let set = bar_target_state(&inst("war.nascent_flash", "s0", &["s1"]), nf, &roster);
        assert!(set.needs_target && !set.target_unset);
        assert_eq!(set.target_slot_index, Some(1));
    }

    fn title(
        ty: &MitigationType,
        effect_time: f64,
        active_sec: f64,
        target_unset: bool,
        notes: &[String],
    ) -> String {
        bar_title(&BarTitleArgs {
            ty,
            name: &ty.name,
            magnitude: &format_mit_magnitude(ty),
            effect_time,
            active_sec,
            recast_sec: ty.cooldown_seconds,
            target_unset,
            spans: &[],
            notes,
        })
    }

    #[test]
    fn titles_match_their_templates() {
        let rampart = lib("pld.rampart");
        assert_eq!(
            title(rampart, 90.0, 20.0, false, &[]),
            format!(
                "Rampart @ 1:30\n{} · 20s active / 90s cd",
                format_mit_magnitude(rampart)
            )
        );
        assert!(title(rampart, 90.0, 20.0, true, &[])
            .ends_with("\n⚠ no target picked — click the ? badge to assign"));
        let poa = lib("pld.passage_of_arms");
        assert!(title(poa, 0.0, 12.0, false, &[]).contains("12s active (held, 5–23s)"));
        assert_eq!(
            held_extension_title(poa),
            "Drag the right edge to extend up to 23s"
        );
        assert_eq!(
            resize_handle_title(poa, 12.0),
            "Hold duration: 12s (drag to 5–23s)"
        );
    }

    #[test]
    fn conditional_marker_follows_the_flags_and_offsets_by_two() {
        assert_eq!(conditional_marker(true, false, false, 100.0), None);
        assert_eq!(conditional_marker(false, true, false, 100.0), None);
        let m = conditional_marker(true, true, false, 100.0).expect("marker");
        assert_eq!(m.right_px, 102.0);
        assert!(m.title.starts_with("Conditional bonus active"));
        let m = conditional_marker(false, false, true, 0.0).expect("marker");
        assert_eq!(m.right_px, 2.0);
        assert!(m.title.starts_with("Barrier bonus active"));
    }

    #[test]
    fn child_helpers() {
        let (seraph, consolation) = (lib("sch.summon_seraph"), lib("sch.consolation"));
        assert_eq!(child_exec_zone(consolation, seraph), 22.0);
        // parent mid-drag by +3: child follows; own override wins.
        assert_eq!(child_render_times(30.0, 28.0, None, 3.0), (33.0, 31.0));
        assert_eq!(
            child_render_times(30.0, 28.0, Some(40.0), 3.0),
            (40.0, 31.0)
        );
        assert!(child_icon_title(consolation, 90.0, seraph).starts_with("Consolation @ 1:30\n"));
        assert!(child_icon_title(consolation, 90.0, seraph).ends_with(" · gated by Summon Seraph"));
    }

    // ─── What the cast resolution adds ──────────────────────────────────────

    use crate::domain::damage::{PoolEnd, PoolOutcome};
    use crate::domain::types::Barrier;

    fn pool(end: PoolEnd, ended_at: f64, breaks: &[f64], stacks_left: u8) -> PoolOutcome {
        PoolOutcome {
            slot_index: 0,
            status_key: "s".into(),
            status_name: "Status".into(),
            applied_hp: 1000.0,
            heal_multiplier: 1.0,
            applied_at: 10.0,
            ended_at,
            end,
            ended_by: None,
            breaks: breaks.to_vec(),
            stacks_left,
        }
    }

    fn state_with(pools: Vec<PoolOutcome>) -> MitInstanceState {
        MitInstanceState {
            pools,
            ..MitInstanceState::default()
        }
    }

    fn shield_only() -> MitigationType {
        MitigationType {
            id: "t.shield".into(),
            name: "Shield".into(),
            duration_seconds: 30.0,
            cooldown_seconds: 60.0,
            affects: MitAffects::Party,
            barrier: Some(Barrier::max_hp_pct(10.0)),
            ..MitigationType::base()
        }
    }

    fn resolved(form: usize) -> ResolvedCast {
        ResolvedCast {
            form,
            recast_seconds: 2.5,
            crit: false,
            heal_factor_from_prime: 1.0,
            no_barrier: false,
            free_cost: false,
            primed_by: vec![],
            consumed_by: None,
            ended_by_follow_up: None,
            blocked: None,
            window_end: 40.0,
            window_end_inclusive: true,
            window_end_cause: WindowEndCause::Natural,
            extended_at: None,
            end_without_follow_up: 40.0,
            end_without_follow_up_inclusive: true,
        }
    }

    #[test]
    fn no_shield_is_told_apart_by_its_cause() {
        let ty = shield_only();
        let primed = ResolvedCast {
            no_barrier: true,
            ..resolved(0)
        };
        assert_eq!(
            no_shield_kind(&ty, Some(&primed), None, false),
            Some(NoShieldKind::Prime)
        );
        let kept_out = state_with(vec![pool(PoolEnd::NotApplied, 10.0, &[], 0)]);
        assert_eq!(
            no_shield_kind(&ty, Some(&resolved(0)), Some(&kept_out), false),
            Some(NoShieldKind::KeptOut)
        );
        assert_eq!(
            no_shield_kind(&ty, Some(&resolved(0)), None, false),
            Some(NoShieldKind::Nothing)
        );
        // Applied somewhere, not walked, or no barrier at all: not a bar without a shield.
        let applied = state_with(vec![
            pool(PoolEnd::NotApplied, 10.0, &[], 0),
            pool(PoolEnd::Expired, 40.0, &[], 0),
        ]);
        assert_eq!(no_shield_kind(&ty, None, Some(&applied), false), None);
        assert_eq!(no_shield_kind(&ty, None, None, true), None);
        assert_eq!(no_shield_kind(lib("pld.rampart"), None, None, false), None);
    }

    #[test]
    fn a_form_without_a_barrier_is_not_a_bar_without_a_shield() {
        // Aspected Benefic outside Neutral Sect heals and has no barrier.
        let ty = lib("ast.aspected_benefic");
        assert_eq!(no_shield_kind(ty, Some(&resolved(0)), None, false), None);
        // Under Neutral Sect the form brings its barrier, so a missing pool is told.
        assert_eq!(
            no_shield_kind(ty, Some(&resolved(1)), None, false),
            Some(NoShieldKind::Nothing)
        );
    }

    #[test]
    fn no_shield_notes_name_the_status() {
        assert_eq!(
            no_shield_note(NoShieldKind::Prime, Some("Emergency Tactics"), None),
            "Emergency Tactics: healing instead of a barrier"
        );
        assert_eq!(
            no_shield_note(NoShieldKind::KeptOut, None, Some("Eukrasian Diagnosis")),
            "No shield: Eukrasian Diagnosis already stands"
        );
        assert_eq!(
            no_shield_note(NoShieldKind::Nothing, None, None),
            "No shield"
        );
    }

    #[test]
    fn a_form_gives_its_name_magnitude_and_icon_candidates() {
        let adloquium = lib("sch.adloquium");
        let manifestation = adloquium
            .forms
            .iter()
            .position(|f| f.name == "Manifestation")
            .expect("form")
            + 1;
        let formed = resolved(manifestation);
        assert_eq!(bar_name(adloquium, None), "Adloquium");
        assert_eq!(bar_name(adloquium, Some(&resolved(0))), "Adloquium");
        assert_eq!(bar_name(adloquium, Some(&formed)), "Manifestation");
        assert_eq!(
            bar_magnitude(adloquium, None, None),
            format_mit_magnitude(adloquium)
        );
        assert!(bar_magnitude(adloquium, Some(&formed), None).contains("648"));
        assert_eq!(
            bar_icon_candidates(adloquium, Some(&formed)),
            ["Manifestation", "Adloquium"]
        );
        assert_eq!(bar_icon_candidates(adloquium, None), ["Adloquium"]);
        assert_eq!(icon_key("Umbral  Draw"), "umbral_draw");
    }

    #[test]
    fn a_form_that_removes_the_barrier_shows_no_barrier_in_its_magnitude() {
        let ty = lib("ast.aspected_benefic");
        assert_eq!(
            bar_magnitude(ty, Some(&resolved(0)), None),
            format_mit_magnitude(ty)
        );
        assert!(bar_magnitude(ty, Some(&resolved(1)), None).contains("potency shield"));
    }

    #[test]
    fn a_slot_limit_shows_a_count_and_the_slots_it_names() {
        let roster: Vec<PlayerSlot> = (0..8)
            .map(|i| {
                let mut s = PlayerSlot::new(format!("s{i}"), Job::WAR);
                if i == 0 {
                    s.name_label = Some("MT".into());
                }
                s
            })
            .collect();
        let ty = shield_only();
        let mut m = inst("t.shield", "s0", &[]);
        assert_eq!(applies_to(&m, &ty, &roster), None);
        m.only_slot_ids = Some(vec!["s3".into(), "s0".into(), "ghost".into()]);
        assert_eq!(
            applies_to(&m, &ty, &roster),
            Some(("2/8".into(), "Applies to: MT, WAR".into()))
        );
        // Every slot named, or none that exists: not a limit.
        m.only_slot_ids = Some((0..8).map(|i| format!("s{i}")).collect());
        assert_eq!(applies_to(&m, &ty, &roster), None);
        m.only_slot_ids = Some(vec!["ghost".into()]);
        assert_eq!(applies_to(&m, &ty, &roster), None);
        // A single-target type ignores the field.
        let single = MitigationType {
            affects: MitAffects::Target,
            ..ty
        };
        m.only_slot_ids = Some(vec!["s0".into()]);
        assert_eq!(applies_to(&m, &single, &roster), None);
    }

    fn notes(
        ty: &MitigationType,
        resolved: Option<&ResolvedCast>,
        follow_up: Option<&str>,
        used_by: Option<&str>,
        mutate: impl FnOnce(&mut MitigationInstance),
    ) -> Vec<String> {
        let mut m = inst(&ty.id, "s0", &[]);
        mutate(&mut m);
        let roster: Vec<PlayerSlot> = (0..8)
            .map(|i| PlayerSlot::new(format!("s{i}"), Job::WAR))
            .collect();
        bar_notes(&BarNoteArgs {
            inst: &m,
            ty,
            resolved,
            roster: &roster,
            follow_up,
            used_by,
            no_shield: None,
        })
    }

    #[test]
    fn a_bar_with_nothing_special_has_no_notes() {
        let ty = lib("pld.rampart");
        assert!(notes(ty, Some(&resolved(0)), None, None, |_| {}).is_empty());
        assert!(notes(ty, None, None, None, |_| {}).is_empty());
    }

    #[test]
    fn an_early_end_and_a_follow_up_are_told() {
        let ty = lib("pld.rampart");
        let early = ResolvedCast {
            window_end: 22.0,
            window_end_inclusive: false,
            window_end_cause: WindowEndCause::Override,
            ..resolved(0)
        };
        assert_eq!(
            notes(ty, Some(&early), None, None, |_| {}),
            ["Ended early at 0:22"]
        );
        let cut = ResolvedCast {
            window_end: 106.0,
            window_end_cause: WindowEndCause::FollowUp,
            ..resolved(0)
        };
        assert_eq!(
            notes(ty, Some(&cut), Some("Microcosmos"), None, |_| {}),
            ["Ended at 1:46 by Microcosmos"]
        );
    }

    #[test]
    fn a_prime_says_whether_it_was_used() {
        let ty = lib("sch.recitation");
        let used = ResolvedCast {
            consumed_by: Some(("a".into(), 63.0)),
            window_end: 63.0,
            window_end_inclusive: false,
            window_end_cause: WindowEndCause::Consumed,
            ..resolved(0)
        };
        assert_eq!(
            notes(ty, Some(&used), None, Some("Adloquium"), |_| {}),
            ["Used by Adloquium at 1:03"]
        );
        assert_eq!(
            notes(ty, Some(&resolved(0)), None, None, |_| {}),
            ["Not used"]
        );
    }

    #[test]
    fn a_slot_limit_is_a_note() {
        let ty = shield_only();
        assert_eq!(
            notes(&ty, None, None, None, |m| {
                m.only_slot_ids = Some(vec!["s0".into(), "s1".into()]);
            }),
            ["Applies to: WAR, WAR"]
        );
    }

    // ─── Span wording ───────────────────────────────────────────────────────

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
            counts: false,
        }
    }

    fn casts(id: &str) -> Option<(String, f64)> {
        match id {
            "deploy" => Some(("Deployment Tactics".to_string(), 39.0)),
            "adloquium" => Some(("Adloquium".to_string(), 30.0)),
            "consolation" => Some(("Consolation".to_string(), 60.0)),
            "tactics" => Some(("Emergency Tactics".to_string(), 41.0)),
            _ => None,
        }
    }

    fn words<'a>(ty: &'a MitigationType, natural: Option<f64>) -> SpanWords<'a> {
        SpanWords {
            ty,
            cast: &casts,
            holder: "MNK",
            barrier_natural: natural,
        }
    }

    fn first(span: &EffectSpan, ty: &MitigationType, natural: Option<f64>) -> String {
        span_lines(span, &words(ty, natural)).swap_remove(0)
    }

    #[test]
    fn a_barrier_says_how_it_ended() {
        let ty = lib("sch.adloquium");
        let mut s = span(
            EffectKind::Barrier,
            "Galvanize",
            30.0,
            60.0,
            SpanEnd::Natural,
        );
        assert_eq!(first(&s, ty, Some(30.0)), "Galvanize: 0:30 - 1:00");
        s.end = 38.0;
        s.cause = SpanEnd::Absorbed;
        assert_eq!(
            first(&s, ty, Some(30.0)),
            "Galvanize: absorbed at 0:38 (8s of 30s)"
        );
        s.cause = SpanEnd::Replaced;
        s.ended_by = Some("consolation".into());
        assert_eq!(
            first(&s, ty, Some(30.0)),
            "Galvanize: replaced by Consolation at 0:38"
        );
        s.cause = SpanEnd::Removed;
        s.ended_by = Some("tactics".into());
        assert_eq!(
            first(&s, ty, None),
            "Galvanize: removed by Emergency Tactics at 0:38"
        );
        s.end = 39.0;
        s.cause = SpanEnd::Spread;
        s.ended_by = Some("deploy".into());
        assert_eq!(
            first(&s, ty, Some(30.0)),
            "Galvanize: spread by Deployment Tactics at 0:39 (21s left)"
        );
    }

    #[test]
    fn a_barrier_taken_over_names_its_source_and_the_time_left() {
        let ty = lib("sch.deployment_tactics");
        let mut s = span(
            EffectKind::Barrier,
            "Galvanize",
            39.0,
            60.0,
            SpanEnd::Natural,
        );
        s.continued_from = Some("adloquium".into());
        s.holders = (0..8)
            .map(|slot_index| HolderSpan {
                slot_index,
                end: 60.0,
                cause: SpanEnd::Natural,
            })
            .collect();
        assert_eq!(
            first(&s, ty, Some(30.0)),
            "Galvanize from Adloquium (0:30): 0:39 - 1:00, 21s left of 30s, on 8 players"
        );
    }

    #[test]
    fn holders_that_kept_a_party_barrier_longer_get_a_second_line() {
        let ty = lib("sch.consolation");
        let mut veil = span(
            EffectKind::Barrier,
            "Seraphic Veil",
            62.0,
            94.0,
            SpanEnd::Natural,
        );
        veil.holders = (0..8)
            .map(|slot_index| HolderSpan {
                slot_index,
                end: if slot_index < 2 { 94.0 } else { 70.0 },
                cause: if slot_index < 2 {
                    SpanEnd::Natural
                } else {
                    SpanEnd::Absorbed
                },
            })
            .collect();
        let lines = span_lines(&veil, &words(ty, Some(30.0)));
        assert_eq!(
            lines,
            [
                "Seraphic Veil: 1:02 - 1:34",
                "Seraphic Veil: 2 of 8 still shielded from 1:10"
            ]
        );
    }

    #[test]
    fn a_pending_heal_says_whether_it_triggered() {
        let ty = lib("sch.excogitation");
        let mut heal = span(
            EffectKind::PendingHeal,
            "Excogitation",
            0.0,
            70.0,
            SpanEnd::Triggered,
        );
        heal.armed_until = Some(70.0);
        assert_eq!(first(&heal, ty, None), "Excogitation: triggered at 1:10");
        heal.end = 111.0;
        heal.cause = SpanEnd::Expired;
        heal.armed_until = Some(111.0);
        assert_eq!(
            first(&heal, ty, None),
            "Excogitation: no HP threshold hit, heals when it expires at 1:51"
        );
        assert_eq!(
            armed_title(&heal, &words(ty, None)),
            "Excogitation: waits until MNK is at or below 50% HP (until 1:51)"
        );
    }

    #[test]
    fn an_effect_started_by_a_hit_says_so_and_says_when_nothing_started_it() {
        let ty = lib("mnk.riddle_of_earth");
        let mut regen = span(
            EffectKind::Regen,
            "Earth's Resolve",
            0.0,
            85.0,
            SpanEnd::Natural,
        );
        regen.armed_until = Some(70.0);
        assert_eq!(
            first(&regen, ty, None),
            "Earth's Resolve: started by the hit at 1:10, until 1:25"
        );
        regen.end = 111.0;
        regen.armed_until = Some(111.0);
        regen.cause = SpanEnd::NotTriggered;
        assert_eq!(
            first(&regen, ty, None),
            "Earth's Resolve: no damage taken, not started"
        );
        assert_eq!(
            armed_title(&regen, &words(ty, None)),
            "Earth's Resolve: waits until damage is taken (until 1:51)"
        );
    }

    #[test]
    fn plain_windows_say_when_they_ran_and_what_cut_them() {
        let ty = lib("pld.rampart");
        let mut rampart = span(
            EffectKind::Mitigation,
            "Rampart",
            10.0,
            30.0,
            SpanEnd::Natural,
        );
        rampart.main = true;
        assert_eq!(first(&rampart, ty, None), "Rampart: 0:10 - 0:30");
        rampart.cause = SpanEnd::CutShort;
        rampart.end = 22.0;
        assert_eq!(first(&rampart, ty, None), "Rampart: cut short at 0:22");
        rampart.cause = SpanEnd::Natural;
        rampart.end = 45.0;
        rampart.extended_from = Some(30.0);
        assert_eq!(
            first(&rampart, ty, None),
            "Rampart: 0:10 - 0:45 (extended from 0:30)"
        );
    }

    #[test]
    fn marks_carry_the_stacks_left() {
        let ty = lib("sge.panhaima");
        let mut s = span(
            EffectKind::Barrier,
            "Panhaima's Soma",
            40.0,
            51.0,
            SpanEnd::Absorbed,
        );
        s.ticks = vec![SpanTick {
            at: 41.0,
            kind: SpanTickKind::ShieldBroke,
            left: 4,
        }];
        let mark = |kind, at, stacks_left| EffectMark {
            kind,
            row: 0,
            of: crate::logic::mit_bar_geometry::SpanRef {
                child: None,
                span: 0,
            },
            left_px: 0.0,
            width_px: 2.0,
            at,
            stacks_left,
            show_number: false,
        };
        let w = words(ty, None);
        assert_eq!(
            mark_title(&mark(MarkKind::BreakTick, 41.0, Some(4)), &s, &w),
            "Shield broke at 0:41 - 4 stacks left"
        );
        assert_eq!(
            mark_title(&mark(MarkKind::BreakTick, 49.0, Some(0)), &s, &w),
            "Shield broke at 0:49 - no stacks left"
        );
        assert_eq!(
            mark_title(&mark(MarkKind::StackTick, 49.0, Some(1)), &s, &w),
            "Stack used at 0:49 - 1 stack left"
        );
        assert_eq!(
            mark_title(&mark(MarkKind::StackTick, 50.0, Some(0)), &s, &w),
            "Last stack used at 0:50"
        );
        assert_eq!(
            mark_title(&mark(MarkKind::AbsorbedCap, 51.0, None), &s, &w),
            "Last shield absorbed at 0:51"
        );
    }

    #[test]
    fn the_title_lists_the_spans_then_the_notes_before_the_target_warning() {
        let ty = lib("pld.rampart");
        let t = bar_title(&BarTitleArgs {
            ty,
            name: &ty.name,
            magnitude: &format_mit_magnitude(ty),
            effect_time: 90.0,
            active_sec: 20.0,
            recast_sec: ty.cooldown_seconds,
            target_unset: true,
            spans: &["Rampart: 1:30 - 1:40".to_string()],
            notes: &["Ended early at 1:40".to_string()],
        });
        let lines: Vec<&str> = t.lines().collect();
        assert_eq!(lines[2], "Rampart: 1:30 - 1:40");
        assert_eq!(lines[3], "Ended early at 1:40");
        assert!(lines[4].starts_with("⚠ no target picked"));
        assert_eq!(lines.len(), 5);
    }
}
