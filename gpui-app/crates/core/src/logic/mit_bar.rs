//! Pure computations behind the canvas mit bar and its gated-child overlay.
//!
//! | Function | What |
//! |---|---|
//! | [`DRAG_THRESHOLD_PX`] | click-vs-drag threshold |
//! | [`DragGesture`] | pointer gesture state machine shared by the bar move-drag, the held-duration resize and the child-icon drag (snap `start + round(dx / px_per_sec)`, clamp, commit-or-select) |
//! | [`bar_target_state`] | needs-target / target-unset / picked target slot |
//! | [`bar_title`] | bar tooltip |
//! | [`held_extension_title`], [`resize_handle_title`] | held-ability tooltips |
//! | [`conditional_marker`] | conditional / dispel marker visibility, tooltip, `right` offset (`+ 2`) |
//! | [`child_exec_zone`], [`child_render_times`], [`child_icon_title`] | child overlay inputs / tooltip |
//!
//! Not extracted (view-only): pointer capture, style composition, the target
//! picker popover wiring (its rules live in `logic::target_picker`), and the
//! auto-open picker (a one-shot view concern: open the picker on first render of a
//! freshly placed target mit that still has `target_unset`, but not for an instance
//! re-created by undo/redo).

use super::timeline_constants::seconds_to_timecode;
use crate::domain::placement::SecRange;
use crate::domain::targeting::targeting_for_mit;
use crate::domain::types::{
    format_mit_magnitude, js_round, MitigationInstance, MitigationType, PlayerSlot,
};
use crate::util::js_number_to_string;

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
    pub start_client_x: f64,
    pub start_value: f64,
    pub min: f64,
    pub max: f64,
    pub dragging: bool,
}

impl DragGesture {
    pub fn begin(start_client_x: f64, start_value: f64, min: f64, max: f64) -> DragGesture {
        DragGesture {
            start_client_x,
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
    pub fn begin_bar(start_client_x: f64, effect_time: f64, range: SecRange) -> DragGesture {
        if range.min_sec > range.max_sec {
            DragGesture::begin(start_client_x, effect_time, effect_time, effect_time)
        } else {
            DragGesture::begin(start_client_x, effect_time, range.min_sec, range.max_sec)
        }
    }

    /// `None` while still under [`DRAG_THRESHOLD_PX`] (and not yet dragging);
    /// otherwise the snapped, clamped value to render: whole
    /// seconds, matching placement's snap.
    pub fn move_to(&mut self, client_x: f64, px_per_sec: f64) -> Option<f64> {
        let dx = client_x - self.start_client_x;
        if !self.dragging {
            if dx.abs() < DRAG_THRESHOLD_PX {
                return None;
            }
            self.dragging = true;
        }
        let raw = self.start_value + js_round(dx / px_per_sec);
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

/// Bar tooltip: `"{name} @ {m:ss}\n{magnitude} · {active} / {cd}s cd"` plus a warning
/// line when the target is unset. `held_duration_sec` is the effective
/// (possibly mid-drag) held value.
pub fn bar_title(
    ty: &MitigationType,
    render_effect_time: f64,
    held_duration_sec: f64,
    target_unset: bool,
) -> String {
    let title_active = match ty.min_duration_seconds {
        Some(min) => format!(
            "{}s active (held, {}–{}s)",
            js_number_to_string(held_duration_sec),
            js_number_to_string(min),
            js_number_to_string(ty.duration_seconds)
        ),
        None => format!("{}s active", js_number_to_string(ty.duration_seconds)),
    };
    format!(
        "{} @ {}\n{} · {} / {}s cd{}",
        ty.name,
        seconds_to_timecode(render_effect_time),
        format_mit_magnitude(ty),
        title_active,
        js_number_to_string(ty.cooldown_seconds),
        if target_unset {
            "\n⚠ no target picked — click the ? badge to assign"
        } else {
            ""
        }
    )
}

/// Tooltip of the faded held-extension segment.
pub fn held_extension_title(ty: &MitigationType) -> String {
    format!(
        "Drag the right edge to extend up to {}s",
        js_number_to_string(ty.duration_seconds)
    )
}

/// Tooltip of the right-edge resize handle of a held ability.
pub fn resize_handle_title(ty: &MitigationType, held_duration_sec: f64) -> String {
    format!(
        "Hold duration: {}s (drag to {}–{}s)",
        js_number_to_string(held_duration_sec),
        js_number_to_string(ty.min_duration_seconds.unwrap_or(f64::NAN)),
        js_number_to_string(ty.duration_seconds)
    )
}

/// Tooltips of the fixed bar segments.
pub const ZONE_EXTENSION_TITLE: &str = "Execution zone (extends past active duration)";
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::mit_library::get_mit_by_id;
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
        // 25.0px => 2.5 rounds half up (js_round) -> 3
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

    #[test]
    fn titles_match_their_templates() {
        let rampart = lib("pld.rampart");
        assert_eq!(
            bar_title(rampart, 90.0, 20.0, false),
            format!(
                "Rampart @ 1:30\n{} · 20s active / 90s cd",
                format_mit_magnitude(rampart)
            )
        );
        assert!(bar_title(rampart, 90.0, 20.0, true)
            .ends_with("\n⚠ no target picked — click the ? badge to assign"));
        let poa = lib("pld.passage_of_arms");
        assert!(bar_title(poa, 0.0, 12.0, false).contains("12s active (held, 5–23s)"));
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
}
