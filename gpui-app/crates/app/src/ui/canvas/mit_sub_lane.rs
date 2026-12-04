//! One (player slot, mit type) sub-lane. Called by `player_lane.rs`.
//!
//! A sub-lane is `[sticky label][charge-row tracks]`: one track per charge of the mit
//! (`max_charges`), each its own placement strip with the hover ghost, the click-to-place
//! gesture, the shared-recast bands, the boss-hit guides and the [`MitBar`]s of the row.
//! Legality (charge-row bucketing, blockers, partner windows) is `domain::placement`.
//!
//! The mit jump (Conflicts panel "go to") is handled here, not in the bar:
//! a bar far outside the viewport is not built (culling), so the lane that owns the mit
//! scrolls its x into view and plays the flash; the bar only draws the ring it is handed.

use std::{cell::Cell, collections::HashMap, rc::Rc, time::Instant};

use gpui::{
    canvas, div, prelude::*, px, relative, AnyElement, App, Bounds, ClickEvent, MouseMoveEvent,
    Pixels, RenderOnce, SharedString, Window,
};
use gpui_component::tooltip::Tooltip;

use ffxiv_timeline_core::{
    data::mit_library::get_mit_by_id,
    domain::{
        placement::legal_row_placement,
        types::{instance_active_duration_seconds, MitigationInstance, MitigationType, PlayerSlot},
    },
    logic::damage_chip::DamageMark,
    state::timeline_store::MitInstanceInput,
};

use super::{
    frame::{gridlines, sticky_layer, CanvasFrame, Sticky},
    lane_model::LaneModel,
    mit_bar::{self, MitBar},
    palette::{placement_ghost, z, CanvasPalette, LABEL_WIDTH},
    phase_dividers::PhaseDividers,
    pre_pull_shade::PrePullShade,
};
use crate::{
    app::state::AppState,
    ui::{
        anim,
        shared::MitIcon,
        theme::{self, rgba_hex},
    },
};

/// Inset of the hover ghost from the top and bottom of the track.
const GHOST_INSET: f32 = 2.0;
/// Height of a shared-cooldown band.
const SHARED_CD_HEIGHT: f32 = 13.0;
/// Pixels past the visible track in which bars / bands are still built.
const CULL_EXTRA: f32 = 40.0;
/// Pixels above and below the scroll viewport in which a track still builds its content.
const V_CULL_MARGIN: f32 = 100.0;

/// Whether a track whose last measured content-space span is `(top, bottom)` lies outside the
/// scroll viewport of `frame`. An unmeasured track (`(0, 0)`) counts as visible.
fn above_or_below_viewport(frame: &CanvasFrame, (top, bottom): (f32, f32)) -> bool {
    bottom > top
        && (bottom < frame.scroll_y - V_CULL_MARGIN
            || top > frame.scroll_y + f32::from(frame.viewport.height) + V_CULL_MARGIN)
}

#[derive(IntoElement)]
pub struct MitSubLane {
    pub slot: PlayerSlot,
    pub mit_type: &'static MitigationType,
    pub model: Rc<LaneModel>,
    pub damage_marks: Rc<Vec<DamageMark>>,
    /// The last sub-lane of a slot has no bottom border.
    pub last: bool,
}

impl MitSubLane {
    pub fn new(
        slot: PlayerSlot,
        mit_type: &'static MitigationType,
        model: Rc<LaneModel>,
        damage_marks: Rc<Vec<DamageMark>>,
        last: bool,
    ) -> Self {
        Self {
            slot,
            mit_type,
            model,
            damage_marks,
            last,
        }
    }
}

/// Per charge-row interaction state.
struct RowUi {
    /// The second under the pointer when a placement there is legal.
    hover: Option<f64>,
    /// Window bounds of the track, last paint.
    track: Rc<Cell<Bounds<Pixels>>>,
    /// Content-space `(top, bottom)` of the track, last paint (the scroll target rows).
    content_y: Rc<Cell<(f32, f32)>>,
    /// `MitJump::generation` already handled by this row.
    seen_jump: u64,
    /// The running flash: the instance id and its start.
    flash: Option<(String, Instant)>,
}

/// The name column's content width: `140 - 2 * 0.5rem padding - 1px border - 23px icon - 0.4rem gap`.
const NAME_WIDTH: f32 = LABEL_WIDTH - 16.0 - 1.0 - 23.0 - 6.4;

/// The name broken into lines at word boundaries to fit the name column width. gpui's own
/// wrapper sums unshaped glyph advances, which cannot tell "Bloodwhetting" (fits) from
/// "Divine Benison" (wraps) in a 93.6px column, so the lines are decided from the shaped width.
fn wrapped_name(window: &Window, name: &str) -> SharedString {
    let width = |text: &str| -> f32 {
        let mut style = window.text_style();
        style.font_size = theme::rem(0.9).into();
        let run = style.to_run(text.len());
        f32::from(
            window
                .text_system()
                .layout_line(text, theme::rem(0.9), &[run], None)
                .width,
        )
    };
    if width(name) <= NAME_WIDTH {
        return name.to_string().into();
    }
    let mut lines: Vec<String> = Vec::new();
    for word in name.split(' ') {
        match lines.last_mut() {
            Some(line) if width(&format!("{line} {word}")) <= NAME_WIDTH => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
        .join(
            "
",
        )
        .into()
}

/// Line breaks of a mit's name never change, so each name is shaped once.
#[derive(Default)]
struct WrappedNames(HashMap<String, SharedString>);
impl gpui::Global for WrappedNames {}

fn cached_wrapped_name(window: &Window, cx: &mut App, ty: &MitigationType) -> SharedString {
    if let Some(name) = cx.default_global::<WrappedNames>().0.get(&ty.id) {
        return name.clone();
    }
    let name = wrapped_name(window, &ty.name);
    cx.default_global::<WrappedNames>()
        .0
        .insert(ty.id.clone(), name.clone());
    name
}

/// The sub-lane label content: the icon and the name.
fn label_box(
    p: &CanvasPalette,
    ty: &'static MitigationType,
    key: &str,
    name: SharedString,
) -> gpui::Div {
    let icon = div().flex_none().child(
        MitIcon::new(
            SharedString::from(format!("sub-lane-icon-{key}")),
            ty.name.clone(),
        )
        .size(px(23.0))
        .title(ty.name.clone()),
    );
    let name_box = div()
        .flex_1()
        .min_w_0()
        .text_center()
        // A line is 16.5625px for 14.4px text (a two-line name is 33.125px and its lane
        // 34.125px). gpui rounds a line to whole pixels (16.56 would
        // become 17 and grow the lane by a pixel), so the lines are 16px and the odd
        // 1.125px of a two-line name is bottom padding.
        .line_height(px(16.0))
        .pb(px(1.125))
        .child(name);
    div()
        .w(px(LABEL_WIDTH))
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .justify_start()
        .gap(theme::rem(0.4))
        .px(theme::rem(0.5))
        .bg(p.label_bg)
        .border_r_1()
        .border_color(p.label_border)
        .text_size(theme::rem(0.9))
        .text_color(p.label_text)
        .child(icon)
        .child(name_box)
}

impl RenderOnce for MitSubLane {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let _perf = crate::ui::perf::scope("MitSubLane");
        let frame = CanvasFrame::get(cx);
        let p = frame.palette;
        let ty = self.mit_type;
        let (dims, jump) = {
            let app = AppState::get(cx).read(cx);
            (app.view().row_size.dimensions(), app.mit_jump().cloned())
        };
        let model = self.model.clone();
        let (timeline, evaluation) = (model.timeline().clone(), model.evaluation().clone());
        let all_mits = &timeline.mitigation_instances;
        let lane_key = format!("{}-{}", self.slot.id, ty.id);

        // Legality for this sub-lane, resolved once per document.
        let lane = model.lane(&self.slot, ty);
        let placement = lane.placement.clone();
        let partner_instances = lane.partner_instances.clone();
        let layouts = lane.layouts(&frame, ty, &timeline, &evaluation);

        // The label is pinned at the left edge of the scroll viewport, above the tracks.
        let label = label_box(&p, ty, &lane_key, cached_wrapped_name(window, cx, ty))
            .id(SharedString::from(format!("sub-lane-label-{lane_key}")))
            .block_mouse_except_scroll()
            .tooltip({
                let name = ty.name.clone();
                move |window, cx| Tooltip::new(name.clone()).build(window, cx)
            });

        // ── Charge rows ──
        let rows = placement.rows.len();
        let mut stack = div().flex().flex_col().flex_auto().min_w_0();
        for (row_idx, row_instances) in lane.rows.iter().enumerate() {
            let track = charge_row(
                RowCtx {
                    frame: &frame,
                    slot: &self.slot,
                    ty,
                    placement: &placement,
                    partner_instances: &partner_instances,
                    damage_marks: &self.damage_marks,
                    row_idx,
                    row_instances,
                    layouts: &layouts[row_idx],
                    model: &model,
                    all_mits,
                    roster: &timeline.roster,
                    jump: jump.as_ref(),
                    lane_key: &lane_key,
                    evaluation: &evaluation,
                    border_below: ty.max_charges > 1 && row_idx + 1 < rows,
                },
                window,
                cx,
            );
            stack = stack.child(track);
        }

        let min_h = dims.sub_lane_height as f32 * ty.max_charges.max(1) as f32;
        div()
            .flex()
            .flex_row()
            .flex_auto()
            .flex_shrink_0()
            .min_h(px(min_h))
            .when(!self.last, |d| {
                d.border_b_1().border_color(p.sub_lane_border)
            })
            .child(sticky_layer(z::LABEL, Sticky::X, label))
            .child(stack)
            .into_any_element()
    }
}

struct RowCtx<'a> {
    frame: &'a CanvasFrame,
    slot: &'a PlayerSlot,
    ty: &'static MitigationType,
    placement: &'a Rc<ffxiv_timeline_core::domain::placement::SubLanePlacement>,
    partner_instances: &'a Rc<Vec<MitigationInstance>>,
    damage_marks: &'a Rc<Vec<DamageMark>>,
    row_idx: usize,
    row_instances: &'a Rc<Vec<MitigationInstance>>,
    /// The layout of each of `row_instances` at rest.
    layouts: &'a [Rc<mit_bar::BarLayout>],
    model: &'a LaneModel,
    all_mits: &'a [MitigationInstance],
    roster: &'a [PlayerSlot],
    jump: Option<&'a crate::app::state::MitJump>,
    lane_key: &'a str,
    evaluation: &'a ffxiv_timeline_core::domain::evaluate_timeline::TimelineEvaluation,
    border_below: bool,
}

/// One charge-row track.
fn charge_row(c: RowCtx<'_>, window: &mut Window, cx: &mut App) -> AnyElement {
    let frame = c.frame;
    let p = frame.palette;
    let ty = c.ty;
    let (px_per_sec, lane_duration, start_sec) =
        (frame.px_per_sec, frame.lane_duration_sec, frame.start_sec);
    let key = SharedString::from(format!("sub-lane-row-{}-{}", c.lane_key, c.row_idx));
    let ui = window.use_keyed_state(key.clone(), cx, {
        let seen = c.jump.map_or(0, |j| j.generation);
        move |_, _| RowUi {
            hover: None,
            track: Rc::new(Cell::new(Bounds::default())),
            content_y: Rc::new(Cell::new((0.0, 0.0))),
            seen_jump: seen,
            flash: None,
        }
    });

    // The mit jump: this row owns the target when it is one of its bars or a child on one.
    let (track_cell, content_y_cell, hover, flash) = {
        let u = ui.read(cx);
        (
            u.track.clone(),
            u.content_y.clone(),
            u.hover,
            u.flash.clone(),
        )
    };
    let mut flash = flash;
    if let Some(j) = c.jump {
        let seen = ui.read(cx).seen_jump;
        if j.generation != seen {
            let target_t = c
                .row_instances
                .iter()
                .find(|m| m.id == j.mit_id)
                .map(|m| (m, true))
                .or_else(|| {
                    let child = c.all_mits.iter().find(|m| m.id == j.mit_id)?;
                    let parent_id = child.parent_instance_id.as_deref()?;
                    c.row_instances
                        .iter()
                        .find(|m| m.id == parent_id)
                        .map(|_| (child, false))
                });
            if let Some((target, is_bar)) = target_t {
                let x = if is_bar {
                    match get_mit_by_id(&target.type_id) {
                        Some(t) => {
                            let (left, width) = mit_bar::bar_extent(
                                frame,
                                target,
                                t,
                                c.all_mits,
                                &c.evaluation.per_instance,
                            );
                            left + width / 2.0
                        }
                        None => frame.x_of(target.effect_time),
                    }
                } else {
                    frame.x_of(target.effect_time)
                };
                let (top, bottom) = content_y_cell.get();
                frame.scroll_marker_into_view(window, x, top, bottom);
                flash = Some((j.mit_id.clone(), Instant::now()));
            }
            let generation = j.generation;
            let flash_now = flash.clone();
            ui.update(cx, |u, _| {
                u.seen_jump = generation;
                u.flash = flash_now;
            });
        }
    }
    let flash_strength = flash.as_ref().and_then(|(id, started)| {
        let elapsed = started.elapsed().as_secs_f32();
        let total = theme::FLASH_MS as f32 / 1000.0;
        if elapsed >= total {
            return None;
        }
        window.request_animation_frame();
        Some((id.clone(), anim::flash_keyframes().sample(elapsed / total)))
    });

    // Mits may sit anywhere in [start, End] where the row is free.
    let placement = c.placement.clone();
    let row_idx = c.row_idx;
    let legal = move |raw: f64| -> Option<f64> {
        if raw < start_sec || raw > lane_duration {
            return None;
        }
        legal_row_placement(&placement, row_idx, raw).then_some(raw)
    };

    // ── Track: gridlines, shade, dividers, guides, shared-cd, ghost, bars ──
    let lane_w = frame.width();
    let visible = frame.visible();
    // A track scrolled out of view keeps its box but builds none of its content (it is all
    // absolutely positioned, so the layout is unchanged); bars that are busy stay.
    let off_screen = above_or_below_viewport(frame, content_y_cell.get());
    let mut track = div()
        .id(key)
        .relative()
        .flex_1()
        .min_h_0()
        .w(px(lane_w))
        .bg(p.sub_lane_track_bg)
        .cursor_crosshair()
        .when(c.border_below, |d| {
            d.border_b_1().border_color(p.sub_lane_border)
        })
        .child({
            let (measure_frame, check_frame) = (frame.clone(), frame.clone());
            let track_cell = track_cell.clone();
            let content_y_measured = content_y_cell.clone();
            let content_y_checked = content_y_cell.clone();
            canvas(
                move |bounds, _, _| {
                    track_cell.set(bounds);
                    let (_, top) = measure_frame.window_to_content(bounds.origin);
                    content_y_measured.set((top, top + f32::from(bounds.size.height)));
                },
                // The track moved into or out of view since it was built (a layout change):
                // build it again with its new position.
                move |_, _, window, _| {
                    if above_or_below_viewport(&check_frame, content_y_checked.get()) != off_screen
                    {
                        window.request_animation_frame();
                    }
                },
            )
            .absolute()
            .size_full()
        })
        .when(!off_screen, |t| {
            t.child(gridlines(frame))
                .child(PrePullShade::new())
                .child(PhaseDividers::new())
        });

    if frame.boss_guides && !off_screen {
        for m in c.damage_marks.iter() {
            let x = frame.x_of(m.effect_time);
            if !frame.is_visible(x, 4.0) {
                continue;
            }
            let (colour, glow) = if m.lethal {
                (p.damage_guide_lethal, Some(lethal_glow(p.light)))
            } else {
                (p.damage_guide, None)
            };
            track = track.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(x))
                    .w(px(1.0))
                    .bg(colour)
                    .when_some(glow, |d, g| d.shadow(vec![g])),
            );
        }
    }

    let lane_pal = super::palette::LanePalette::of(p.light);
    for (partner, window_) in c
        .partner_instances
        .iter()
        .zip(c.placement.partner_windows.iter())
        .filter(|_| !off_screen)
    {
        let _ = partner;
        let left_sec = start_sec.max(window_.start_sec);
        let width_sec = (window_.end_sec.min(lane_duration) - left_sec).max(0.0);
        if width_sec <= 0.0 {
            continue;
        }
        let left = ((left_sec - start_sec) * px_per_sec) as f32;
        let width = (width_sec * px_per_sec) as f32;
        if left > visible.end + CULL_EXTRA || left + width < visible.start - CULL_EXTRA {
            continue;
        }
        track = track.child(
            mit_bar::cooldown_fill(&lane_pal)
                .absolute()
                .left(px(left))
                .top(relative(0.5))
                .mt(px(-SHARED_CD_HEIGHT / 2.0 + mit_bar::SNAP_UP))
                .w(px(width))
                .h(px(SHARED_CD_HEIGHT))
                .border_1()
                .rounded(px(theme::RADIUS_SM)),
        );
    }

    // The ghost: what the bar will look like right after placement.
    if let Some(sec) = hover.filter(|_| !off_screen) {
        let default_active = instance_active_duration_seconds(ty, None);
        let active_px = (default_active.min(lane_duration - sec)).max(0.0) * px_per_sec;
        let tail_px = ((ty.cooldown_seconds - default_active)
            .min(lane_duration - sec - default_active))
        .max(0.0)
            * px_per_sec;
        let mut ghost = div()
            .absolute()
            .top(px(GHOST_INSET))
            .bottom(px(GHOST_INSET))
            .left(px(frame.x_of(sec)))
            .flex()
            .flex_row()
            .child(
                div()
                    .h_full()
                    .w(px(active_px as f32))
                    .flex_none()
                    .border_1()
                    .border_color(rgba_hex(placement_ghost::ACTIVE_BORDER))
                    .bg(rgba_hex(placement_ghost::ACTIVE_FILL))
                    .rounded_tl(px(theme::RADIUS_SM))
                    .rounded_bl(px(theme::RADIUS_SM)),
            );
        if tail_px > 0.0 {
            ghost = ghost.child(
                div()
                    .h(relative(0.5))
                    .self_center()
                    .w(px(tail_px as f32))
                    .flex_none()
                    .border_t_1()
                    .border_r_1()
                    .border_b_1()
                    .border_color(rgba_hex(placement_ghost::COOLDOWN_BORDER))
                    .bg(rgba_hex(placement_ghost::COOLDOWN_FILL))
                    .rounded_tr(px(theme::RADIUS_SM))
                    .rounded_br(px(theme::RADIUS_SM)),
            );
        }
        track = track.child(ghost);
    }

    // Bars. A bar outside the viewport is not built unless it is busy (dragging, picker open).
    for (inst, rest) in c.row_instances.iter().zip(c.layouts) {
        let (left, width) = (rest.left, rest.total_w);
        crate::ui::perf::count("n_bars_seen");
        let children = c.model.children(&inst.id);
        let states = {
            let _perf = crate::ui::perf::scope("bar_states");
            mit_bar::bar_states(window, cx, inst, ty, c.roster, &children)
        };
        if !states.busy
            && (off_screen
                || left > visible.end + CULL_EXTRA
                || left + width < visible.start - CULL_EXTRA)
        {
            continue;
        }
        track = track.child(
            MitBar::new(
                inst.clone(),
                ty,
                c.row_instances.clone(),
                c.partner_instances.clone(),
                states,
                children,
                rest.clone(),
            )
            .flash(flash_strength.clone()),
        );
    }

    // ── Pointer: ghost on a legal second, click places ──
    let slot_id = c.slot.id.clone();
    let type_id = ty.id.clone();
    let track = track
        .on_mouse_move({
            let ui = ui.clone();
            let frame = frame.clone();
            let track_cell = track_cell.clone();
            let legal = legal.clone();
            move |ev: &MouseMoveEvent, _, cx| {
                let raw = frame.snap_second(ev.position.x, track_cell.get().origin.x);
                let next = legal(raw);
                ui.update(cx, |u, cx| {
                    if u.hover != next {
                        u.hover = next;
                        cx.notify();
                    }
                });
            }
        })
        .on_hover({
            let ui = ui.clone();
            move |hovered: &bool, _, cx| {
                if !*hovered {
                    ui.update(cx, |u, cx| {
                        if u.hover.take().is_some() {
                            cx.notify();
                        }
                    });
                }
            }
        })
        .on_click({
            let ui = ui.clone();
            let frame = frame.clone();
            move |ev: &ClickEvent, _, cx| {
                let raw = frame.snap_second(ev.position().x, track_cell.get().origin.x);
                let Some(sec) = legal(raw) else {
                    return;
                };
                let input = MitInstanceInput {
                    type_id: type_id.clone(),
                    player_slot_id: slot_id.clone(),
                    effect_time: sec,
                    target_slot_ids: Vec::new(),
                    charge_row: Some(row_idx as u32),
                    parent_instance_id: None,
                    held_duration_seconds: None,
                };
                AppState::get(cx).update(cx, |s, cx| {
                    // A refused placement (instance cap) leaves the document untouched.
                    let _ = s.edit(cx, |store, _| store.add_mitigation_instance(input));
                });
                ui.update(cx, |u, cx| {
                    u.hover = None;
                    cx.notify();
                });
            }
        });
    track.into_any_element()
}

/// Glow of a lethal boss-hit guide: 3px blur, `rgba(255,90,90,.4)` (light `rgba(206,40,40,.3)`).
fn lethal_glow(light: bool) -> gpui::BoxShadow {
    gpui::BoxShadow {
        color: if light {
            rgba_hex(0xce28284d)
        } else {
            rgba_hex(0xff5a5a66)
        },
        offset: gpui::point(px(0.0), px(0.0)),
        blur_radius: px(3.0),
        spread_radius: px(0.0),
        inset: false,
    }
}
