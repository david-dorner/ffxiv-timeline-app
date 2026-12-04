//! One mitigation placement bar (drag, resize, select). Called by `mit_sub_lane.rs`.
//!
//! The bar is one absolutely positioned box (height = Timeline icon size + 2) centred in its
//! charge-row track, made of the active band, the held / execution-zone extensions, the
//! hatched cooldown tail, tier overlays, the "+" marker, the centred icon, the gated child
//! overlays and the target picker popover. Everything numeric comes from
//! `logic::mit_bar_geometry` / `logic::mit_bar`; legality and drag ranges from
//! `domain::placement`.
//!
//! Gestures (`DRAG_THRESHOLD_PX` click-vs-drag, whole-second snapping, clamping) are
//! `logic::mit_bar::DragGesture`s held in per-bar keyed state; while one is active a `canvas`
//! painted inside the bar registers window-level move / up listeners (they keep the
//! gesture going when the pointer leaves the bar, see `ui/drag.rs`).

use std::{collections::HashSet, rc::Rc};

use gpui::{
    canvas, div, point, prelude::*, px, relative, AnyElement, App, ContentMask, DispatchPhase,
    ElementId, Entity, FontWeight, Hsla, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent,
    PathBuilder, RenderOnce, SharedString, Window,
};
use gpui_component::tooltip::Tooltip;

use ffxiv_timeline_core::{
    data::mit_library::{get_gated_children_of, get_mit_by_id},
    domain::{
        damage::effective_cooldown_seconds,
        placement::{bar_drag_range, child_drag_range, BarDragRangeArgs, ChildDragRangeArgs},
        targeting::targeting_for_mit,
        types::{
            instance_active_duration_seconds, JobOrUnset, MitAffects, MitigationInstance,
            MitigationType,
        },
    },
    logic::{
        mit_bar::{
            bar_target_state, bar_title, child_exec_zone, child_icon_title, child_render_times,
            conditional_marker, held_extension_title, resize_handle_title, DragGesture, GestureEnd,
            REMOVE_CHILD_TITLE, TARGET_BADGE_TITLE, ZONE_EXTENSION_TITLE,
        },
        mit_bar_geometry::{
            compute_bar_geometry, compute_child_geometry, ComputeBarGeometryArgs,
            ComputeChildGeometryArgs,
        },
    },
    state::timeline_store::{MitInstancePatch, SelectedKind},
};

use super::{
    frame::CanvasFrame,
    palette::{bar, LanePalette},
};
use crate::{
    app::state::AppState,
    ui::{
        focus::css_outline,
        icons::mit_icon,
        panels::target_picker::{TargetPicker, TargetPickerProps},
        shared::{job_color, MitIcon},
        theme::{self, rgb_hex, rgba_hex},
    },
};

/// Minimum width of the active band.
const MIN_DURATION_PX: f32 = 8.0;
/// gpui floors a half-pixel position. Centring a box in an odd free space lands on `k + .5`,
/// which must round up: centring offsets add this.
pub(super) const SNAP_UP: f32 = 0.5;
/// Gap between the bar and its popover.
const POPOVER_GAP: f32 = 4.0;
/// Width of the held-duration resize handle (centred on the active band's right edge).
const HANDLE_WIDTH: f32 = 6.0;
/// Width and height of the target badge.
const BADGE_SIZE: f32 = 18.0;

/// Ids of the bars that were ever rendered in this session (the target picker auto-opens
/// only for a bar that is seen for the first time, never when it re-appears).
#[derive(Default)]
struct SeenBars(HashSet<String>);
impl gpui::Global for SeenBars {}

/// Per-bar interaction state (drag time, held duration, picker open, the gestures).
#[derive(Default)]
pub(super) struct BarUi {
    drag: Option<DragGesture>,
    drag_time: Option<f64>,
    held: Option<DragGesture>,
    drag_held: Option<f64>,
    picker_open: bool,
}

impl BarUi {
    fn active(&self) -> bool {
        self.drag.is_some() || self.held.is_some()
    }
}

/// Per-child-icon gesture state.
#[derive(Default)]
pub(super) struct ChildUi {
    drag: Option<DragGesture>,
    drag_t: Option<f64>,
}

#[derive(IntoElement)]
pub struct MitBar {
    pub instance: MitigationInstance,
    pub mit_type: &'static MitigationType,
    /// Other placements on this bar's charge-row (may include the bar itself).
    pub row_siblings: Rc<Vec<MitigationInstance>>,
    /// Placements of shared-recast partner mits on the same slot.
    pub partner_instances: Rc<Vec<MitigationInstance>>,
    /// Flash of the bar (or of one of its child icons): the instance id and the
    /// strength 0..1 of the running animation.
    pub flash: Option<(String, f32)>,
    /// The interaction state of the bar and of its children (see [`bar_states`]).
    pub states: BarStates,
    /// The placements gated on this bar, in document order.
    pub children: Rc<Vec<MitigationInstance>>,
    /// The bar's layout at rest, used while no gesture moves or resizes it.
    pub rest: Rc<BarLayout>,
}

impl MitBar {
    pub fn new(
        instance: MitigationInstance,
        mit_type: &'static MitigationType,
        row_siblings: Rc<Vec<MitigationInstance>>,
        partner_instances: Rc<Vec<MitigationInstance>>,
        states: BarStates,
        children: Rc<Vec<MitigationInstance>>,
        rest: Rc<BarLayout>,
    ) -> Self {
        Self {
            instance,
            mit_type,
            row_siblings,
            partner_instances,
            flash: None,
            states,
            children,
            rest,
        }
    }

    pub fn flash(mut self, flash: Option<(String, f32)>) -> Self {
        self.flash = flash;
        self
    }
}

/// Diagonal stripes of `colour` over the element, alternating with gaps of the same width:
/// paint the gap colour as the background and pass the stripe colour. The stripes run
/// from top-left to bottom-right ("\"), start at the element's bottom-left corner and are
/// `band` px thick measured across the stripe. (gpui's `pattern_slash` runs the other way.)
pub(super) fn hatch(band: f32, colour: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            if w <= 0.0 || h <= 0.0 {
                return;
            }
            // Only the part inside the clip (the scroll viewport) is worth tessellating.
            let mask = window.content_mask().bounds.intersect(&bounds);
            let (vx0, vx1) = (
                f32::from(mask.left() - bounds.left()),
                f32::from(mask.right() - bounds.left()),
            );
            if vx1 <= vx0 {
                return;
            }
            // A stripe is the band `c0 <= x - y <= c1` with `c0 = k * period - h`.
            let width = band * std::f32::consts::SQRT_2;
            let period = 2.0 * width;
            let k0 = (((vx0 - width) / period).floor() as i32).max(0);
            let k1 = ((vx1 + h) / period).floor() as i32;
            let mut path = PathBuilder::fill();
            let (ox, oy) = (bounds.origin.x, bounds.origin.y);
            for k in k0..=k1 {
                let c0 = k as f32 * period - h;
                let c1 = c0 + width;
                path.move_to(point(ox + px(c0 - 1.0), oy - px(1.0)));
                path.line_to(point(ox + px(c1 - 1.0), oy - px(1.0)));
                path.line_to(point(ox + px(c1 + h + 1.0), oy + px(h + 1.0)));
                path.line_to(point(ox + px(c0 + h + 1.0), oy + px(h + 1.0)));
                path.close();
            }
            if let Ok(path) = path.build() {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    window.paint_path(path, colour)
                });
            }
        },
    )
    .absolute()
    .size_full()
}

/// The stripe colour that composites over the background `b` to give the target colour `a`.
fn stripe_over(a: Hsla, b: Hsla) -> Hsla {
    Hsla {
        a: ((a.a - b.a) / (1.0 - b.a)).clamp(0.0, 1.0),
        ..a
    }
}

/// A cooldown stripe fill (6px stripes of `a` over `b`) with its border; the caller positions
/// it and sets the radii.
pub(super) fn cooldown_fill(pal: &LanePalette) -> gpui::Div {
    div()
        .relative()
        .bg(pal.cooldown_b)
        .border_color(pal.cooldown_border)
        .child(hatch(6.0, stripe_over(pal.cooldown_a, pal.cooldown_b)))
}

/// The boxes of a bar: the geometry plus the x of every segment inside the bar.
pub struct BarLayout {
    geo: ffxiv_timeline_core::logic::mit_bar_geometry::BarGeometry,
    pub(super) left: f32,
    pub(super) total_w: f32,
    dur_w: f32,
    held_w: f32,
    zone_w: f32,
    tail_w: f32,
    x_held: f32,
    x_zone: f32,
    x_tail: f32,
}

fn layout(
    frame: &CanvasFrame,
    inst: &MitigationInstance,
    ty: &'static MitigationType,
    render_t: f64,
    held_sec: f64,
    all_mits: &[MitigationInstance],
    states: &std::collections::HashMap<
        String,
        ffxiv_timeline_core::domain::damage::MitInstanceState,
    >,
) -> BarLayout {
    let effective_cd =
        effective_cooldown_seconds(inst, ty, all_mits, &|id| get_mit_by_id(id), states);
    let child_types = get_gated_children_of(&ty.id);
    let geo = compute_bar_geometry(&ComputeBarGeometryArgs {
        effect_time: render_t,
        ty,
        px_per_sec: frame.px_per_sec,
        lane_duration_sec: frame.lane_duration_sec,
        lane_start_sec: Some(frame.start_sec),
        effective_cd_sec: effective_cd,
        dispelled_at: states.get(&inst.id).and_then(|s| s.dispelled_at),
        held_duration_sec: held_sec,
        child_types: &child_types,
    });
    let dur_w = (geo.duration_px as f32).max(MIN_DURATION_PX);
    let held_w = geo.held_extension_px as f32;
    let zone_w = geo.zone_extension_px as f32;
    let tail_w = geo.cooldown_tail_px as f32;
    let x_held = dur_w;
    let x_zone = x_held + held_w;
    let x_tail = x_zone + zone_w;
    BarLayout {
        left: geo.left_px as f32,
        total_w: x_tail + tail_w,
        geo,
        dur_w,
        held_w,
        zone_w,
        tail_w,
        x_held,
        x_zone,
        x_tail,
    }
}

/// The layout of a bar at rest (culling, the bar itself, the mit-jump scroll target).
pub(super) fn rest_layout(
    frame: &CanvasFrame,
    inst: &MitigationInstance,
    ty: &'static MitigationType,
    all_mits: &[MitigationInstance],
    states: &std::collections::HashMap<
        String,
        ffxiv_timeline_core::domain::damage::MitInstanceState,
    >,
) -> BarLayout {
    let held = instance_active_duration_seconds(ty, Some(inst));
    layout(frame, inst, ty, inst.effect_time, held, all_mits, states)
}

/// Track extent `(left, width)` of a bar at rest.
pub(super) fn bar_extent(
    frame: &CanvasFrame,
    inst: &MitigationInstance,
    ty: &'static MitigationType,
    all_mits: &[MitigationInstance],
    states: &std::collections::HashMap<
        String,
        ffxiv_timeline_core::domain::damage::MitInstanceState,
    >,
) -> (f32, f32) {
    let l = rest_layout(frame, inst, ty, all_mits, states);
    (l.left, l.total_w)
}

/// The interaction state of a bar and of its gated children, held by the lane (the state key
/// depends on where in the element tree it is created, and the lane needs the state to decide
/// whether a bar scrolled out of view may be dropped).
#[derive(Clone)]
pub struct BarStates {
    ui: Entity<BarUi>,
    children: Vec<(String, Entity<ChildUi>)>,
    /// A gesture is running on the bar or one of its children, or its picker is open.
    pub busy: bool,
}

/// Creates (or finds) the state of a bar the lane is about to render or cull. The state is
/// created the first time the lane sees the bar: a placed mit that still
/// needs a target opens its picker then, never for an instance that comes back through
/// undo / redo, never when the bar scrolls into view later.
pub(super) fn bar_states(
    window: &mut Window,
    cx: &mut App,
    inst: &MitigationInstance,
    ty: &'static MitigationType,
    roster: &[ffxiv_timeline_core::domain::types::PlayerSlot],
    gated_children: &[MitigationInstance],
) -> BarStates {
    let seen = cx.default_global::<SeenBars>();
    let first_mount = !seen.0.contains(inst.id.as_str()) && seen.0.insert(inst.id.clone());
    let auto_open = first_mount
        && bar_target_state(inst, ty, roster).target_unset
        && !AppState::get(cx).read(cx).is_restored_view();
    let ui = window.use_keyed_state(bar_key(&inst.id), cx, move |_, _| BarUi {
        picker_open: auto_open,
        ..BarUi::default()
    });
    let mut busy = {
        let u = ui.read(cx);
        u.active() || u.picker_open
    };
    let mut children = Vec::new();
    for m in gated_children {
        let c = window.use_keyed_state(
            SharedString::from(format!("mit-child-{}", m.id)),
            cx,
            |_, _| ChildUi::default(),
        );
        busy |= c.read(cx).drag.is_some();
        children.push((m.id.clone(), c));
    }
    BarStates { ui, children, busy }
}

fn bar_key(id: &str) -> ElementId {
    SharedString::from(format!("mit-bar-{id}")).into()
}

fn patch(cx: &mut App, id: &str, patch: MitInstancePatch) {
    AppState::get(cx).update(cx, |s, cx| {
        s.edit(cx, |store, _| store.update_mitigation_instance(id, patch));
    });
}

fn select(cx: &mut App, id: &str) {
    AppState::get(cx).update(cx, |s, cx| s.select_mit_instance(id, cx));
}

/// What a finished gesture asks the store to do (applied after the view state is cleared).
enum Finish {
    Select,
    Move(f64),
    Held(f64),
    Nothing,
}

impl RenderOnce for MitBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let _perf = crate::ui::perf::scope("MitBar");
        crate::ui::perf::count("n_MitBar");
        let frame = CanvasFrame::get(cx);
        let pal = LanePalette::of(frame.palette.light);
        let inst = self.instance;
        let ty = self.mit_type;
        let (px_per_sec, lane_duration, start_sec) =
            (frame.px_per_sec, frame.lane_duration_sec, frame.start_sec);

        // ── Everything read from the shared state, owned so the borrow ends here ──
        let app_entity = AppState::get(cx);
        let (timeline, evaluation, dims, selected_id) = {
            let app = app_entity.read(cx);
            let Some(timeline) = app.timeline() else {
                return div().into_any_element();
            };
            (
                timeline,
                app.evaluation(),
                app.view().row_size.dimensions(),
                app.selected_instance()
                    .filter(|s| s.kind == SelectedKind::Mit)
                    .map(|s| s.id.clone()),
            )
        };
        let (bar_h, icon_size) = (dims.mit_bar_height as f32, dims.mit_icon_size as f32);
        let all_mits = &timeline.mitigation_instances;
        let roster = &timeline.roster;
        let state_of = evaluation.per_instance.get(&inst.id);
        let selected = selected_id.as_deref() == Some(inst.id.as_str());
        let in_conflict = evaluation.conflicted_ids.contains(&inst.id);
        let target = bar_target_state(&inst, ty, roster);
        let target_slot = target.target_slot_index.and_then(|i| roster.get(i));
        let color = job_color(JobOrUnset::Job(ty.job));

        let ui = self.states.ui.clone();
        let (drag, drag_time, held_gesture, drag_held, picker_open) = {
            let u = ui.read(cx);
            (u.drag, u.drag_time, u.held, u.drag_held, u.picker_open)
        };

        let render_t = drag_time.unwrap_or(inst.effect_time);
        let drag_delta = render_t - inst.effect_time;
        let is_held_ability = ty.min_duration_seconds.is_some();
        let held_sec = drag_held.unwrap_or(instance_active_duration_seconds(ty, Some(&inst)));
        let dragging = drag.is_some_and(|g| g.dragging);
        let resizing = held_gesture.is_some_and(|g| g.dragging);
        // A tooltip is built once per hover, so while a gesture moves the bar it would keep the
        // text of the moment it appeared; hide them until the gesture ends.
        let gesture = dragging || resizing;

        let children: Vec<(MitigationInstance, &'static MitigationType)> = self
            .children
            .iter()
            .filter_map(|m| get_mit_by_id(&m.type_id).map(|t| (m.clone(), t)))
            .collect();
        let child_instances = self.children.clone();

        let dispelled_at = state_of.and_then(|s| s.dispelled_at);
        let lay = if render_t == inst.effect_time && drag_held.is_none() {
            self.rest.clone()
        } else {
            Rc::new(layout(
                &frame,
                &inst,
                ty,
                render_t,
                held_sec,
                all_mits,
                &evaluation.per_instance,
            ))
        };
        let geo = &lay.geo;
        let (dur_w, held_w, zone_w, tail_w) = (lay.dur_w, lay.held_w, lay.zone_w, lay.tail_w);
        let (x_held, x_zone, x_tail, total_w, left) =
            (lay.x_held, lay.x_zone, lay.x_tail, lay.total_w, lay.left);

        let fill = |share: f32| color.opacity(share);
        let p = frame.palette;

        // ── Active band ──
        let needs_dashed = target.target_unset || in_conflict;
        let border_colour = if needs_dashed {
            rgb_hex(bar::NEEDS_TARGET)
        } else if selected {
            pal.select
        } else {
            pal.bar_border
        };
        let inset_ring = |c: Hsla| gpui::BoxShadow {
            color: c,
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(0.0),
            // Painted under the 1px border, so the visible ring is the 1px inside it.
            spread_radius: px(2.0),
            inset: true,
        };
        let mut duration = div()
            .absolute()
            .left_0()
            .top_0()
            .w(px(dur_w))
            .h(px(bar_h))
            .overflow_hidden()
            .flex()
            .flex_row()
            .items_center()
            .gap(theme::rem(0.3))
            .px(theme::rem(0.4))
            .bg(fill(p.mit_fill_active))
            .rounded_tl(px(theme::RADIUS_SM))
            .rounded_bl(px(theme::RADIUS_SM))
            .border_1()
            .border_color(border_colour)
            .when(needs_dashed, |d| d.border_dashed())
            .when(selected, |d| d.shadow(vec![inset_ring(pal.select_inset)]));
        if target.needs_target && target_slot.is_none() && !picker_open {
            let ui_badge = ui.clone();
            duration = duration.child(
                div()
                    .id("mit-bar-target-badge")
                    .block_mouse_except_scroll()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .ml_auto()
                    .size(px(BADGE_SIZE))
                    .rounded_full()
                    .border_1()
                    .border_dashed()
                    .border_color(rgb_hex(bar::NEEDS_TARGET))
                    .bg(rgba_hex(bar::BADGE_UNSET_BG))
                    .text_color(rgb_hex(bar::BADGE_UNSET_TEXT))
                    .text_size(theme::rem(0.72))
                    .line_height(theme::line_height(1.0, 0.72))
                    .font_weight(FontWeight::BOLD)
                    .cursor_pointer()
                    .tooltip(|window, cx| Tooltip::new(TARGET_BADGE_TITLE).build(window, cx))
                    .on_click(move |_, _, cx| {
                        ui_badge.update(cx, |u, cx| {
                            u.picker_open = !u.picker_open;
                            cx.notify();
                        });
                    })
                    .child("?"),
            );
        }

        // ── The bar ──
        let title: SharedString = bar_title(ty, render_t, held_sec, target.target_unset).into();
        let mut root = div()
            .id(SharedString::from(format!("mit-bar-root-{}", inst.id)))
            .absolute()
            .left(px(left))
            .top(relative(0.5))
            .mt(px(-bar_h / 2.0 + SNAP_UP))
            .w(px(total_w))
            .h(px(bar_h))
            .block_mouse_except_scroll()
            .when(dragging, |d| d.opacity(0.85).cursor_grabbing())
            .when(!dragging, |d| d.cursor_grab());

        // Flow boxes first (they paint under the positioned ones).
        if held_w > 0.0 {
            root = root.child(
                div()
                    .id("mit-bar-held-extension")
                    .absolute()
                    .left(px(x_held))
                    .top_0()
                    .w(px(held_w))
                    .h(px(bar_h))
                    .bg(fill(p.mit_fill_faint))
                    .border_t_1()
                    .border_b_1()
                    .border_r_1()
                    .border_color(pal.held_border)
                    .when(!gesture, |d| {
                        let t: SharedString = held_extension_title(ty).into();
                        d.tooltip(move |window, cx| Tooltip::new(t.clone()).build(window, cx))
                    })
                    // The right edge is dashed: gpui has one border style per quad, so the
                    // dashed edge is its own overlay.
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .right(px(-1.0))
                            .w(px(1.0))
                            .border_r_1()
                            .border_dashed()
                            .border_color(pal.held_dash),
                    ),
            );
        }
        if zone_w > 0.0 {
            root = root.child(
                div()
                    .id("mit-bar-zone-extension")
                    .absolute()
                    .left(px(x_zone))
                    .top_0()
                    .w(px(zone_w))
                    .h(px(bar_h))
                    .bg(fill(p.mit_fill_faint))
                    .border_t_1()
                    .border_b_1()
                    .border_r_1()
                    .border_color(rgba_hex(bar::ZONE_EXTENSION_BORDER))
                    .tooltip(|window, cx| Tooltip::new(ZONE_EXTENSION_TITLE).build(window, cx)),
            );
        }
        if tail_w > 0.0 {
            let tail_h = bar_h / 2.0;
            let mut tail = cooldown_fill(&pal)
                .absolute()
                .left(px(x_tail))
                .top(px((bar_h - tail_h) / 2.0 + SNAP_UP))
                .w(px(tail_w))
                .h(px(tail_h))
                .border_t_1()
                .border_b_1()
                .border_r_1()
                .rounded_tr(px(theme::RADIUS_SM))
                .rounded_br(px(theme::RADIUS_SM));
            if selected {
                tail = tail
                    .border_color(pal.select)
                    .shadow(vec![inset_ring(pal.select_inset)]);
            }
            root = root.child(tail);
        }
        root = root.child(duration);

        // Has-target outline: a 2px dashed border in the target's job colour, inside the bar.
        if let Some(slot) = target_slot {
            root = root.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(px(dur_w))
                    .h(px(bar_h))
                    .border_2()
                    .border_dashed()
                    .border_color(job_color(slot.job))
                    .rounded_tl(px(theme::RADIUS_SM))
                    .rounded_bl(px(theme::RADIUS_SM)),
            );
        }

        // Paint layer 1: inner execution-zone borders, tier overlays.
        if let Some(zone_inner) = geo.zone_inner_px {
            root = root.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(px(zone_inner as f32))
                    .h(px(bar_h))
                    .border_t_1()
                    .border_b_1()
                    .border_color(pal.zone_inner),
            );
        }
        for tier in &geo.tiers {
            root = root.child(
                div()
                    .absolute()
                    .left(px(tier.left_px as f32))
                    .top_0()
                    .w(px(tier.width_px as f32))
                    .h(px(bar_h))
                    .bg(fill(p.mit_fill_strong)),
            );
        }

        // Child bands (layer 1), then the icons (layer 3) after everything else.
        let mut child_icons: Vec<AnyElement> = Vec::new();
        let mut child_gesture = false;
        for (child, child_type) in &children {
            let Some((_, cui)) = self.states.children.iter().find(|(id, _)| *id == child.id) else {
                continue;
            };
            let cui = cui.clone();
            let (c_drag, c_drag_t) = {
                let u = cui.read(cx);
                (u.drag, u.drag_t)
            };
            let (render_child_t, render_parent_t) =
                child_render_times(child.effect_time, inst.effect_time, c_drag_t, drag_delta);
            let cgeo = compute_child_geometry(&ComputeChildGeometryArgs {
                child_effect_time: render_child_t,
                parent_effect_time: render_parent_t,
                child_type,
                parent_duration_sec: ty.duration_seconds,
                px_per_sec,
                lane_duration_sec: lane_duration,
            });
            let child_color = job_color(JobOrUnset::Job(child_type.job));
            let icon_title: SharedString = child_icon_title(child_type, render_child_t, ty).into();
            let child_selected = selected_id.as_deref() == Some(child.id.as_str());
            let child_dragging = c_drag.is_some_and(|g| g.dragging);
            child_gesture |= child_dragging;
            if let Some(b) = cgeo.inner_band {
                root = root.child(
                    div()
                        .absolute()
                        .left(px(b.left_px as f32))
                        .top_0()
                        .w(px(b.width_px as f32))
                        .h(px(bar_h))
                        .rounded(px(2.0))
                        .bg(child_color.opacity(p.mit_fill_child)),
                );
            }
            if let Some(b) = cgeo.extension_band {
                let child_id = child.id.clone();
                let tip = icon_title.clone();
                root = root.child(
                    div()
                        .id(SharedString::from(format!("mit-child-ext-{}", child.id)))
                        .absolute()
                        .left(px(b.left_px as f32))
                        .top_0()
                        .w(px(b.width_px as f32))
                        .h(px(bar_h))
                        .rounded(px(2.0))
                        .block_mouse_except_scroll()
                        .cursor_pointer()
                        .when(!child_dragging, |d| {
                            d.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                        })
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| select(cx, &child_id))
                        .child(hatch(3.0, child_color)),
                );
            }

            // The icon, centred on the child's effect time.
            let exec_zone = child_exec_zone(child_type, ty);
            let sub_flash = self
                .flash
                .as_ref()
                .filter(|(id, _)| *id == child.id)
                .map(|(_, a)| *a);
            let child_clone = child.clone();
            let child_type_ref: &'static MitigationType = child_type;
            let siblings = child_instances.clone();
            let parent_t = inst.effect_time;
            let cui_down = cui.clone();
            let mut icon = div()
                .id(SharedString::from(format!("mit-child-icon-{}", child.id)))
                .absolute()
                .left(px(cgeo.icon_left_px as f32 - icon_size / 2.0))
                .top(relative(0.5))
                .mt(px(-icon_size / 2.0))
                .size(px(icon_size))
                .block_mouse_except_scroll()
                .when(child_dragging, |d| d.opacity(0.85).cursor_grabbing())
                .when(!child_dragging, |d| d.cursor_grab())
                .on_mouse_down(MouseButton::Left, move |ev, _, cx| {
                    let range = child_drag_range(&ChildDragRangeArgs {
                        child: &child_clone,
                        child_type: child_type_ref,
                        parent_effect_time: parent_t,
                        exec_zone_sec: exec_zone,
                        fight_duration_sec: lane_duration,
                        siblings: &siblings,
                    });
                    let g = DragGesture::begin(
                        f64::from(ev.position.x),
                        child_clone.effect_time,
                        range.min_sec,
                        range.max_sec,
                    );
                    cui_down.update(cx, |u, cx| {
                        u.drag = Some(g);
                        u.drag_t = None;
                        cx.notify();
                    });
                })
                .child(if child_dragging {
                    div()
                        .flex_none()
                        .child(mit_icon(&child_type.name, px(icon_size)))
                        .into_any_element()
                } else {
                    MitIcon::new(
                        SharedString::from(format!("mit-child-icon-img-{}", child.id)),
                        child_type.name.clone(),
                    )
                    .size(px(icon_size))
                    .title(child_type.name.clone())
                    .into_any_element()
                });
            if child_selected {
                icon = icon.child(css_outline(2.0, pal.select, 1.0, theme::RADIUS_SM));
                let child_id = child.id.clone();
                icon = icon.child(
                    div()
                        .id(SharedString::from(format!("mit-child-x-{}", child.id)))
                        .absolute()
                        .top(px(-7.0))
                        .right(px(-7.0))
                        .size(px(14.0))
                        .rounded_full()
                        .block_mouse_except_scroll()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(rgb_hex(bar::CHILD_X_BG))
                        .hover(|s| s.bg(rgb_hex(bar::CHILD_X_HOVER)))
                        .text_color(rgb_hex(0xffffff))
                        .text_size(px(12.0))
                        .line_height(px(12.0))
                        .cursor_pointer()
                        .tooltip(|window, cx| Tooltip::new(REMOVE_CHILD_TITLE).build(window, cx))
                        .on_click(move |_, _, cx| {
                            AppState::get(cx).update(cx, |s, cx| {
                                s.edit(cx, |store, _| store.remove_mitigation_instance(&child_id));
                            });
                        })
                        .child("×"),
                );
            }
            if let Some(a) = sub_flash {
                icon = icon.child(flash_ring(a, icon_size, icon_size));
            }
            if c_drag.is_some() {
                icon = icon.child(child_listeners(
                    cui.clone(),
                    child.id.clone(),
                    child.effect_time,
                    px_per_sec,
                ));
            }
            child_icons.push(icon.into_any_element());
        }

        // Paint layer 2: the "+" bonus marker and the centred icon.
        if let Some(marker) = conditional_marker(
            ty.conditional_bonus.is_some(),
            state_of.is_some_and(|s| s.conditional_bonus_applied == Some(true)),
            state_of.is_some_and(|s| s.dispel_bonus_applied == Some(true)),
            geo.right_of_active_px,
        ) {
            root = root.child(
                div()
                    .absolute()
                    .top(px(1.0))
                    .right(px(marker.right_px as f32))
                    .text_size(px(10.0))
                    .line_height(px(10.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(pal.marker)
                    .child("+"),
            );
        }
        root = root.child(
            div()
                .absolute()
                .left(px((px_per_sec / 2.0) as f32 - icon_size / 2.0))
                .top(relative(0.5))
                .mt(px(-icon_size / 2.0))
                .child(mit_icon(&ty.name, px(icon_size))),
        );

        // Paint layer 3: the held-duration handle, then the child icons.
        if is_held_ability && geo.duration_px > 0.0 && dispelled_at.is_none() {
            let ui_handle = ui.clone();
            let (min_held, max_held) =
                (ty.min_duration_seconds.unwrap_or(0.0), ty.duration_seconds);
            let line_rest = (2.0_f32, 2.0_f32);
            let line_active = (1.0_f32, 4.0_f32);
            let handle_tip: SharedString = resize_handle_title(ty, held_sec).into();
            let line = |(x, w): (f32, f32), c: Hsla| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(x))
                    .w(px(w))
                    .bg(c)
            };
            root = root.child(
                div()
                    .id("mit-bar-resize-handle")
                    .group("mit-bar-resize-handle")
                    .absolute()
                    .left(px(geo.duration_px as f32 - 3.0))
                    .top_0()
                    .w(px(HANDLE_WIDTH))
                    .h(px(bar_h))
                    .block_mouse_except_scroll()
                    .cursor_ew_resize()
                    .when(!gesture, |d| {
                        d.tooltip(move |window, cx| {
                            Tooltip::new(handle_tip.clone()).build(window, cx)
                        })
                    })
                    .on_mouse_down(MouseButton::Left, move |ev, _, cx| {
                        let g = DragGesture::begin(
                            f64::from(ev.position.x),
                            held_sec,
                            min_held,
                            max_held,
                        );
                        ui_handle.update(cx, |u, cx| {
                            u.held = Some(g);
                            cx.notify();
                        });
                    })
                    .child(
                        line(line_rest, pal.handle)
                            .when(resizing, |d| d.opacity(0.0))
                            .group_hover("mit-bar-resize-handle", |s| s.opacity(0.0)),
                    )
                    .child(
                        line(line_active, pal.handle_active)
                            .opacity(if resizing { 1.0 } else { 0.0 })
                            .group_hover("mit-bar-resize-handle", |s| s.opacity(1.0)),
                    ),
            );
        }
        for icon in child_icons {
            root = root.child(icon);
        }

        // Flash-on-jump ring, then gesture listeners.
        if let Some((_, a)) = self.flash.as_ref().filter(|(id, _)| *id == inst.id) {
            root = root.child(flash_ring(*a, total_w, bar_h));
        }
        if ui.read(cx).active() {
            let effect_time = inst.effect_time;
            let held_original = instance_active_duration_seconds(ty, Some(&inst));
            root = root.child(bar_listeners(
                ui.clone(),
                inst.id.clone(),
                effect_time,
                held_original,
                px_per_sec,
            ));
        }

        // ── Press: snapshot the legal range and start the gesture ──
        let press = {
            let ui = ui.clone();
            let inst = inst.clone();
            let row_siblings = self.row_siblings.clone();
            let partners = self.partner_instances.clone();
            move |ev: &gpui::MouseDownEvent, _: &mut Window, cx: &mut App| {
                let range = {
                    let app = AppState::get(cx).read(cx);
                    let Some(tl) = app.timeline() else { return };
                    let evaluation = app.evaluation();
                    bar_drag_range(&BarDragRangeArgs {
                        instance: &inst,
                        ty,
                        row_siblings: &row_siblings,
                        partner_instances: &partners,
                        child_instances: &child_instances,
                        fight_duration_sec: tl.metadata.fight_duration_sec,
                        min_sec: Some(start_sec),
                        all_mits: &tl.mitigation_instances,
                        lookup_mit_type: &|id| get_mit_by_id(id),
                        mit_states: &evaluation.per_instance,
                    })
                };
                let g = DragGesture::begin_bar(f64::from(ev.position.x), inst.effect_time, range);
                ui.update(cx, |u, cx| {
                    u.drag = Some(g);
                    u.drag_time = None;
                    cx.notify();
                });
            }
        };
        root = root
            .when(!gesture && !child_gesture, |d| {
                d.tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx))
            })
            .on_mouse_down(MouseButton::Left, press);

        // The target picker popover, below the bar.
        if picker_open && target.needs_target {
            let targeting = targeting_for_mit(&inst, ty);
            let props = TargetPickerProps {
                roster: roster.to_vec(),
                selected_ids: targeting.selection,
                max_selections: targeting.max_count,
                min_selections: Some(targeting.min_count),
                excluded_slot_ids: if ty.affects == MitAffects::Target {
                    vec![inst.player_slot_id.clone()]
                } else {
                    Vec::new()
                },
                on_change: {
                    let id = inst.id.clone();
                    Rc::new(move |ids, _, cx| {
                        patch(
                            cx,
                            &id,
                            MitInstancePatch {
                                target_slot_ids: Some(ids),
                                ..MitInstancePatch::default()
                            },
                        )
                    })
                },
                on_close: {
                    let ui = ui.clone();
                    Rc::new(move |_, cx| {
                        ui.update(cx, |u, cx| {
                            u.picker_open = false;
                            cx.notify();
                        });
                    })
                },
                dismiss_on_outside_click: true,
            };
            let picker = window.use_keyed_state(
                SharedString::from(format!("mit-bar-picker-{}", inst.id)),
                cx,
                {
                    let props = props.clone();
                    move |window, cx| TargetPicker::new(props, window, cx)
                },
            );
            picker.update(cx, |p, cx| p.set_props(props, cx));
            root = root.child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(bar_h + POPOVER_GAP))
                    .child(picker),
            );
        }
        root.into_any_element()
    }
}

/// The jump flash as a ring of width `4 * strength` px and colour `rgba(255,220,80,.75 * strength)`
/// around a `w` x `h` box (a spread shadow of a transparent box would be filled in gpui).
fn flash_ring(strength: f32, w: f32, h: f32) -> impl IntoElement {
    let shadow = crate::ui::anim::mit_bar_flash_shadow(strength);
    let spread = f32::from(shadow.spread_radius);
    div()
        .absolute()
        .left(px(-spread))
        .top(px(-spread))
        .w(px(w + 2.0 * spread))
        .h(px(h + 2.0 * spread))
        .border(px(spread))
        .border_color(shadow.color)
}

/// Window-level move / up listeners of an active bar gesture (the move-drag or the
/// held-duration resize).
fn bar_listeners(
    ui: Entity<BarUi>,
    id: String,
    effect_time: f64,
    held_original: f64,
    px_per_sec: f64,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            window.on_mouse_event({
                let ui = ui.clone();
                move |ev: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let x = f64::from(ev.position.x);
                    ui.update(cx, |u, cx| {
                        let mut changed = false;
                        if let Some(g) = u.drag.as_mut() {
                            let was = g.dragging;
                            if let Some(v) = g.move_to(x, px_per_sec) {
                                if u.drag_time != Some(v) {
                                    u.drag_time = Some(v);
                                    changed = true;
                                }
                            }
                            changed |= was != g.dragging;
                        }
                        if let Some(g) = u.held.as_mut() {
                            let was = g.dragging;
                            if let Some(v) = g.move_to(x, px_per_sec) {
                                if u.drag_held != Some(v) {
                                    u.drag_held = Some(v);
                                    changed = true;
                                }
                            }
                            changed |= was != g.dragging;
                        }
                        if changed {
                            cx.notify();
                        }
                    });
                }
            });
            window.on_mouse_event({
                let ui = ui.clone();
                let id = id.clone();
                move |ev: &MouseUpEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture || ev.button != MouseButton::Left {
                        return;
                    }
                    let finish = ui.update(cx, |u, cx| {
                        let finish = if let Some(g) = u.drag.take() {
                            match g.end(u.drag_time, effect_time) {
                                GestureEnd::Select => Finish::Select,
                                GestureEnd::Commit(v) => Finish::Move(v),
                                GestureEnd::NoChange => Finish::Nothing,
                            }
                        } else if let Some(g) = u.held.take() {
                            match g.end(u.drag_held, held_original) {
                                GestureEnd::Commit(v) => Finish::Held(v),
                                _ => Finish::Nothing,
                            }
                        } else {
                            Finish::Nothing
                        };
                        u.drag_time = None;
                        u.drag_held = None;
                        cx.notify();
                        finish
                    });
                    match finish {
                        Finish::Select => select(cx, &id),
                        Finish::Move(t) => patch(
                            cx,
                            &id,
                            MitInstancePatch {
                                effect_time: Some(t),
                                ..MitInstancePatch::default()
                            },
                        ),
                        Finish::Held(v) => patch(
                            cx,
                            &id,
                            MitInstancePatch {
                                held_duration_seconds: Some(v),
                                ..MitInstancePatch::default()
                            },
                        ),
                        Finish::Nothing => {}
                    }
                }
            });
        },
    )
    .absolute()
    .size_full()
}

/// Window-level move / up listeners of an active child-icon drag.
fn child_listeners(
    ui: Entity<ChildUi>,
    id: String,
    effect_time: f64,
    px_per_sec: f64,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            window.on_mouse_event({
                let ui = ui.clone();
                move |ev: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let x = f64::from(ev.position.x);
                    ui.update(cx, |u, cx| {
                        if let Some(g) = u.drag.as_mut() {
                            let was = g.dragging;
                            let mut changed = false;
                            if let Some(v) = g.move_to(x, px_per_sec) {
                                if u.drag_t != Some(v) {
                                    u.drag_t = Some(v);
                                    changed = true;
                                }
                            }
                            if changed || was != g.dragging {
                                cx.notify();
                            }
                        }
                    });
                }
            });
            window.on_mouse_event({
                let ui = ui.clone();
                let id = id.clone();
                move |ev: &MouseUpEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture || ev.button != MouseButton::Left {
                        return;
                    }
                    let finish = ui.update(cx, |u, cx| {
                        let finish = u.drag.take().map_or(Finish::Nothing, |g| {
                            match g.end(u.drag_t, effect_time) {
                                GestureEnd::Select => Finish::Select,
                                GestureEnd::Commit(v) => Finish::Move(v),
                                GestureEnd::NoChange => Finish::Nothing,
                            }
                        });
                        u.drag_t = None;
                        cx.notify();
                        finish
                    });
                    match finish {
                        Finish::Select => select(cx, &id),
                        Finish::Move(t) => patch(
                            cx,
                            &id,
                            MitInstancePatch {
                                effect_time: Some(t),
                                ..MitInstancePatch::default()
                            },
                        ),
                        _ => {}
                    }
                }
            });
        },
    )
    .absolute()
    .size_full()
}
