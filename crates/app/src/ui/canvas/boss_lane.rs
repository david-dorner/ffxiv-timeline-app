//! The boss lane (label with the name, Start and End fields; the label strip
//! with the ability markers; the pin track that places abilities on click).
//!
//! Entry: `cx.new(|cx| BossLane::new(window, cx))` (`canvas/mod.rs`). It is a row of the
//! canvas: the frame it draws into is the [`CanvasFrame`] global.
//!
//! Layout: a row `content_height + 10px` high (including a 10px bottom border), a label
//! pinned to the left edge and the lane content, which is the label strip (its height grows
//! with the packed label rows) over the 64px pin track. Markers are zero-width columns on top.

use std::{cell::Cell, collections::HashMap, rc::Rc, sync::Arc};

use gpui::{
    canvas, div, point, prelude::*, px, relative, AnyElement, App, Bounds, BoxShadow, ClickEvent,
    Context, CursorStyle, Entity, Focusable as _, FontWeight, Hsla, IntoElement, MouseMoveEvent,
    PathBuilder, Pixels, Render, SharedString, Subscription, TextAlign, Window,
};
use gpui_component::{
    input::{InputEvent, Textarea, TextareaState},
    tooltip::Tooltip,
    Sizable as _,
};

use ffxiv_timeline_core::{
    domain::{
        evaluate_timeline::TimelineEvaluation,
        types::{BossAbilityInstance, BossAbilityType, TimelineFile, MAX_NAME_LEN},
    },
    logic::{
        ability_color::ability_text_color,
        boss_label_packing::PackResult,
        boss_lane::{
            commit_boss_name, content_height, end_is_valid, end_title, hover_ghost_width_px,
            hover_sec, is_inert, is_lethal, marker_layout, marker_target_state, marker_title,
            pack_boss_labels, phase_prefix_by_id, start_commit, start_is_valid, start_title,
            strip_newlines, track_click_sec, MarkerLayout, BOSS_NAME_PLACEHOLDER,
        },
        timeline_constants::{snap_x_to_second, BOSS_TRACK_HEIGHT},
    },
    prefs::ability_colors::AbilityColorConfig,
    state::timeline_store::{BossInstanceInput, SelectedKind},
};

use super::{
    boss_placement_picker::BossPlacementPicker,
    frame::{gridlines, sticky_layer, CanvasFrame, Sticky},
    palette::{ghost, marker, z, CanvasPalette, BOSS_ROW_BORDER},
    phase_dividers::PhaseDividers,
    pre_pull_shade::PrePullShade,
    ruler::ruler_height,
};
use crate::{
    app::state::AppState,
    ui::{
        fields::{DraftEvent, FieldLook, TimecodeField},
        focus::{focus_ring_shadows, focus_ring_style},
        popover_fit::fit_popover,
        shared::observe_state,
        theme::{self, parse_hex_color, rgb_hex, rgba_hex},
    },
};

/// Height of a marker label (the packer's `LABEL_HEIGHT`).
const LABEL_HEIGHT: f32 = 18.0;
/// Pixels around a marker's x in which its label / leader can still be on screen.
const MARKER_REACH_PX: f32 = 160.0;

/// Memo of the label packing: it depends on the document, the zoom and the lane width only.
struct PackCache {
    timeline: Arc<TimelineFile>,
    px_per_sec: f64,
    start_sec: f64,
    lane_width_px: f64,
    prefixes: HashMap<String, String>,
    packed: PackResult,
}

pub struct BossLane {
    state: Entity<AppState>,
    /// The boss name editor (a one-row auto-growing, wrapping textarea).
    name: Entity<TextareaState>,
    /// The stored boss name the draft was last synced from.
    name_seen: String,
    start: Entity<TimecodeField>,
    end: Entity<TimecodeField>,
    /// Snapped second under the pointer, never negative.
    hover_sec: Option<f64>,
    /// Where the placement picker is open.
    picker_at: Option<f64>,
    /// Escape key interception while the picker is open (any focus); dropped when it closes.
    escape_sub: Option<Subscription>,
    /// Window bounds of the pin track at the last paint (snaps pointer x to a second).
    track: Rc<Cell<Bounds<Pixels>>>,
    pack: Option<PackCache>,
    /// `AppState::boss_selection_serial` the centring effect last ran for.
    selection_seen: Option<u64>,
    _subs: Vec<Subscription>,
}

impl BossLane {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (state, state_sub) = observe_state(cx);
        let (name_text, pre_pull, fight_end) = state
            .read(cx)
            .timeline()
            .map(|t| {
                (
                    t.metadata.boss_name.clone(),
                    t.metadata.pre_pull_duration_sec.unwrap_or(0.0),
                    t.metadata.fight_duration_sec,
                )
            })
            .unwrap_or_default();

        let name = cx.new(|cx| {
            let mut s = TextareaState::new(window, cx)
                .auto_grow(1, 8)
                .submit_on_enter(true)
                .placeholder(BOSS_NAME_PLACEHOLDER)
                .default_value(name_text.clone());
            s.set_text_align(TextAlign::Center, cx);
            s
        });
        let start = cx.new(|cx| {
            TimecodeField::new_timecode(-pre_pull, FieldLook::BossLength, window, cx)
                .validate(|n| start_is_valid(*n))
        });
        let end = cx.new(|cx| {
            TimecodeField::new_timecode(fight_end, FieldLook::BossLength, window, cx)
                .validate(|n| end_is_valid(*n))
        });

        let subs = vec![
            state_sub,
            cx.subscribe_in(&name, window, Self::on_name_event),
            cx.subscribe_in(
                &start,
                window,
                |this, field, ev: &DraftEvent<f64>, window, cx| {
                    if let DraftEvent::Commit(n) = ev {
                        this.commit_start(field, *n, window, cx);
                    }
                },
            ),
            cx.subscribe_in(
                &end,
                window,
                |this, field, ev: &DraftEvent<f64>, window, cx| {
                    if let DraftEvent::Commit(n) = ev {
                        this.commit_end(field, *n, window, cx);
                    }
                },
            ),
        ];
        Self {
            state,
            name,
            name_seen: name_text,
            start,
            end,
            hover_sec: None,
            picker_at: None,
            escape_sub: None,
            track: Rc::new(Cell::new(Bounds::default())),
            pack: None,
            selection_seen: None,
            _subs: subs,
        }
    }

    // ── Boss name draft ───────────────────────────────────────────────────────

    fn on_name_event(
        &mut self,
        state: &Entity<TextareaState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            // Wrapping is purely visual: strip newlines and cap the length at `MAX_NAME_LEN`.
            InputEvent::Change => {
                let draft = state.read(cx).value().to_string();
                let clean: String = strip_newlines(&draft).chars().take(MAX_NAME_LEN).collect();
                if clean != draft {
                    state.update(cx, |s, cx| s.set_value(clean, window, cx));
                }
            }
            InputEvent::PressEnter { .. } => window.blur(cx),
            InputEvent::Focus => {}
            InputEvent::Blur => {
                let draft = state.read(cx).value().to_string();
                let current = self
                    .state
                    .read(cx)
                    .timeline()
                    .map(|t| t.metadata.boss_name.clone())
                    .unwrap_or_default();
                if let Some(next) = commit_boss_name(&draft, &current) {
                    self.state.update(cx, |s, cx| {
                        s.edit(cx, |store, _| store.set_boss_name(&next));
                    });
                }
            }
        }
    }

    // ── Start / End ───────────────────────────────────────────────────────────

    /// Commit of the Start field: out of range paints the field invalid and reverts it.
    fn commit_start(
        &mut self,
        field: &Entity<TimecodeField>,
        n: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match start_commit(n) {
            Err(()) => field.update(cx, |f, cx| f.reject(window, cx)),
            Ok(duration) => {
                self.state.update(cx, |s, cx| {
                    s.edit(cx, |store, _| store.set_pre_pull_duration(duration));
                });
                let stored = self
                    .state
                    .read(cx)
                    .timeline()
                    .map_or(0.0, |t| t.metadata.pre_pull_duration_sec.unwrap_or(0.0));
                field.update(cx, |f, cx| f.set_value(-stored, window, cx));
            }
        }
    }

    /// Commit of the End field: the store clamps (1s .. 30:00) and culls what is past it.
    fn commit_end(
        &mut self,
        field: &Entity<TimecodeField>,
        n: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.update(cx, |s, cx| {
            s.edit(cx, |store, _| store.set_fight_duration(n));
        });
        let stored = self
            .state
            .read(cx)
            .timeline()
            .map_or(n, |t| t.metadata.fight_duration_sec);
        field.update(cx, |f, cx| f.set_value(stored, window, cx));
    }

    // ── Track pointer ─────────────────────────────────────────────────────────

    /// The whole second under window x `x` on the pin track.
    fn snap(&self, x: Pixels, px_per_sec: f64, duration: f64, start: f64) -> f64 {
        snap_x_to_second(
            f64::from(x),
            f64::from(self.track.get().origin.x),
            px_per_sec,
            duration,
            start,
        )
    }

    fn set_hover(&mut self, sec: Option<f64>, cx: &mut Context<Self>) {
        if self.hover_sec != sec {
            self.hover_sec = sec;
            cx.notify();
        }
    }

    /// The pick of the placement picker: adds an instance of `type_id` at `sec` with no targets.
    fn place(&mut self, type_id: String, sec: f64, cx: &mut Context<Self>) {
        // A full timeline (instance cap) refuses the placement; the picker closes either way.
        let _ = self.state.update(cx, |s, cx| {
            s.edit(cx, |store, _| {
                store.add_boss_ability_instance(BossInstanceInput {
                    type_id,
                    effect_time: sec,
                    target_slot_ids: Vec::new(),
                })
            })
        });
        self.picker_at = None;
        self.escape_sub = None;
        self.hover_sec = None;
        cx.notify();
    }

    fn open_picker(&mut self, sec: f64, window: &mut Window, cx: &mut Context<Self>) {
        self.picker_at = Some(sec);
        // Escape closes the picker whichever element has focus.
        let this = cx.weak_entity();
        let window_id = window.window_handle().window_id();
        self.escape_sub = Some(cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle().window_id() != window_id || event.keystroke.key != "escape" {
                return;
            }
            this.update(cx, |t, cx| t.close_picker(cx)).ok();
        }));
        cx.notify();
    }

    fn close_picker(&mut self, cx: &mut Context<Self>) {
        self.escape_sub = None;
        if self.picker_at.take().is_some() {
            cx.notify();
        }
    }

    // ── Packing memo ──────────────────────────────────────────────────────────

    fn ensure_pack(&mut self, timeline: &Arc<TimelineFile>, frame: &CanvasFrame) {
        let fresh = self.pack.as_ref().is_some_and(|c| {
            Arc::ptr_eq(&c.timeline, timeline)
                && c.px_per_sec == frame.px_per_sec
                && c.start_sec == frame.start_sec
                && c.lane_width_px == frame.lane_width_px
        });
        if fresh {
            return;
        }
        let prefixes = phase_prefix_by_id(&timeline.boss_ability_instances, &timeline.phases);
        let packed = pack_boss_labels(
            &timeline.boss_ability_instances,
            &timeline.boss_ability_types,
            &prefixes,
            frame.px_per_sec,
            frame.start_sec,
            frame.lane_width_px,
        );
        self.pack = Some(PackCache {
            timeline: timeline.clone(),
            px_per_sec: frame.px_per_sec,
            start_sec: frame.start_sec,
            lane_width_px: frame.lane_width_px,
            prefixes,
            packed,
        });
    }
}

/// What a marker needs to draw itself.
struct MarkerView {
    id: String,
    left_px: f32,
    label_dx: f32,
    label_top: f32,
    display_name: SharedString,
    title: SharedString,
    pin_top: f32,
    pin_height: f32,
    /// `(svg_left, svg_top, svg_width, svg_height, label_x, pin_x)`.
    leader: Option<[f32; 6]>,
    lethal: bool,
    needs_target: bool,
    selected: bool,
    /// A tank buster: the label carries a tank-coloured stripe.
    tank_buster: bool,
    type_color: Option<Hsla>,
}

impl Render for BossLane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _perf = crate::ui::perf::scope("BossLane");
        let app = self.state.read(cx);
        let Some(timeline) = app.timeline() else {
            return div().into_any_element();
        };
        let evaluation = app.evaluation();
        let colors = app.ability_colors().clone();
        let selected_id = app
            .selected_instance()
            .filter(|s| s.kind == SelectedKind::Boss)
            .map(|s| s.id.clone());
        let selection_serial = app.boss_selection_serial();

        let frame = CanvasFrame::get(cx);
        let p = frame.palette;
        let (px_per_sec, start_sec, lane_w) =
            (frame.px_per_sec, frame.start_sec, frame.lane_width_px);
        let duration = frame.lane_duration_sec;

        // Draft <-> store sync of the name and the two fields.
        let stored_name = timeline.metadata.boss_name.clone();
        if stored_name != self.name_seen {
            self.name_seen = stored_name.clone();
            self.name
                .update(cx, |s, cx| s.set_value(stored_name, window, cx));
        }
        let stored_start = -timeline.metadata.pre_pull_duration_sec.unwrap_or(0.0);
        let stored_end = timeline.metadata.fight_duration_sec;
        for (field, stored) in [(&self.start, stored_start), (&self.end, stored_end)] {
            if *field.read(cx).value() != stored {
                field.update(cx, |f, cx| f.set_value(stored, window, cx));
            }
            field.update(cx, |f, cx| {
                f.set_text_color(Some(p.boss_label_text), cx);
                f.set_hover_colors(p.boss_field_border, p.boss_field_bg, cx);
            });
        }

        self.ensure_pack(&timeline, &frame);
        let rows = self.pack.as_ref().map_or(0, |c| c.packed.row_count);
        let (strip_h, content_h) = {
            let (strip, content) = content_height(rows);
            (strip as f32, content as f32)
        };

        // Panel -> canvas sync: centre the selected marker. Waits until the
        // canvas has measured its viewport.
        if self.selection_seen != Some(selection_serial) && f32::from(frame.viewport.width) > 0.0 {
            self.selection_seen = Some(selection_serial);
            if let Some(inst) = selected_id
                .as_deref()
                .and_then(|id| timeline.boss_ability_instances.iter().find(|i| i.id == id))
            {
                let top = ruler_height(timeline.phases.len());
                frame.scroll_marker_into_view(
                    window,
                    frame.x_of(inst.effect_time),
                    top,
                    top + content_h,
                );
            }
        }

        let types = &timeline.boss_ability_types;
        let inert = is_inert(types.len());

        // The markers whose label, leader or pin can be on screen.
        let markers: Vec<MarkerView> = {
            let Some(cache) = self.pack.as_ref() else {
                return div().into_any_element();
            };
            let type_map: HashMap<&str, &BossAbilityType> =
                types.iter().map(|t| (t.id.as_str(), t)).collect();
            timeline
                .boss_ability_instances
                .iter()
                .filter_map(|inst| {
                    // Orphan instance (type missing): the store cascade should prevent it.
                    let ty = *type_map.get(inst.type_id.as_str())?;
                    if !frame.is_visible(frame.x_of(inst.effect_time), MARKER_REACH_PX) {
                        return None;
                    }
                    let prefix = cache.prefixes.get(&inst.id).map_or("", String::as_str);
                    let row = cache
                        .packed
                        .row_by_instance_id
                        .get(&inst.id)
                        .copied()
                        .unwrap_or(0);
                    let layout = marker_layout(
                        inst.effect_time,
                        &format!("{prefix}{}", ty.name),
                        row,
                        f64::from(strip_h),
                        start_sec,
                        px_per_sec,
                        lane_w,
                    );
                    Some(marker_view(
                        inst,
                        ty,
                        layout,
                        &evaluation,
                        &colors,
                        selected_id.as_deref(),
                    ))
                })
                .collect()
        };

        let label = self.label(&frame, content_h, window, cx);

        // ── Pin track ──
        let this = cx.entity();
        let track_cell = self.track.clone();
        let hover_ghost = if inert || self.picker_at.is_some() {
            None
        } else {
            self.hover_sec
        };
        let mut track = div()
            .id("boss-lane-track")
            .absolute()
            .left_0()
            .top(px(strip_h))
            .w_full()
            .h(px(BOSS_TRACK_HEIGHT as f32))
            .bg(p.boss_track_bg)
            .cursor(if inert {
                CursorStyle::Arrow
            } else {
                CursorStyle::Crosshair
            })
            .when(inert, |d| d.opacity(0.6))
            .child(
                canvas(move |bounds, _, _| track_cell.set(bounds), |_, _, _, _| ())
                    .absolute()
                    .size_full(),
            )
            .child(gridlines(&frame))
            .child(PrePullShade::new())
            .child(PhaseDividers::new());
        if let Some(sec) = hover_ghost {
            track = track.child(
                div()
                    .absolute()
                    .top(px(2.0))
                    .bottom(px(2.0))
                    .left(px(frame.x_of(sec)))
                    .w(px(hover_ghost_width_px(px_per_sec) as f32))
                    .rounded(px(theme::RADIUS_SM))
                    .border_1()
                    .border_color(rgba_hex(ghost::BORDER))
                    .bg(rgba_hex(ghost::FILL)),
            );
        }
        if let Some(sec) = self.picker_at {
            let pick_this = this.clone();
            let close_this = this.clone();
            let picker = BossPlacementPicker::new(
                types.clone(),
                move |type_id, _, cx| {
                    pick_this.update(cx, |t, cx| t.place(type_id, sec, cx));
                },
                move |_, cx: &mut App| {
                    close_this.update(cx, |t, cx| t.close_picker(cx));
                },
            );
            // Anchored 4px below the track and centred on the second, painted above every row
            // and pinned label; flips above the track when there is no room below.
            let anchor = div()
                .absolute()
                .left(px(frame.x_of(sec)))
                .top(px(BOSS_TRACK_HEIGHT as f32 + 4.0))
                .w(px(0.0))
                .flex()
                .justify_center()
                .child(picker);
            track = track.child(fit_popover(anchor, z::BOSS_PICKER));
        }
        if !inert {
            track = track
                .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
                    let sec = this.snap(ev.position.x, px_per_sec, duration, start_sec);
                    // The Pre-pull section is mit-only: no boss ghost there.
                    this.set_hover(hover_sec(sec), cx);
                }))
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    if !*hovered {
                        this.set_hover(None, cx);
                    }
                }))
                .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                    let sec = this.snap(ev.position().x, px_per_sec, duration, start_sec);
                    let Some(sec) = track_click_sec(sec) else {
                        return;
                    };
                    this.open_picker(sec, window, cx);
                    this.state.update(cx, |s, cx| s.deselect_instance(cx));
                }));
        }

        // ── Strip + markers ──
        let strip = div()
            .relative()
            .w_full()
            .h(px(strip_h))
            .bg(p.strip_bg)
            .border_b_1()
            .border_color(p.strip_border);
        let mut content = div()
            .relative()
            .flex_none()
            .w(px(frame.width()))
            .h(px(content_h))
            .child(strip)
            .child(track);
        for m in markers {
            content = content.child(self.marker(m, &p, window, cx));
        }

        div()
            .relative()
            .flex()
            .flex_none()
            .w_full()
            .h(px(content_h + BOSS_ROW_BORDER))
            .border_b(px(BOSS_ROW_BORDER))
            .border_color(p.boss_row_border)
            .child(sticky_layer(z::LABEL, Sticky::X, label))
            .child(content)
            .into_any_element()
    }
}

impl BossLane {
    /// The boss label (merged with the job gutter's width in Top / Bottom).
    fn label(
        &self,
        frame: &CanvasFrame,
        height: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = frame.palette;
        let focused = self.name.read(cx).focus_handle(cx).is_focused(window);
        let name_box = div()
            .id("boss-name-input")
            .w_full()
            .min_w_0()
            .px(theme::rem(0.3))
            .py(theme::rem(0.15))
            .rounded(px(theme::RADIUS_SM))
            .border_1()
            .border_color(if focused {
                p.boss_field_border
            } else {
                Hsla::transparent_black()
            })
            .when(focused, |d| d.bg(p.boss_field_bg))
            .when(!focused, |d| {
                d.hover(|s| s.border_color(p.boss_field_border).bg(p.boss_field_bg))
            })
            // The kit pads a multi-line editor by `Size::input_px` (4px at `XSmall`, 0 vertical);
            // the negative margin takes that padding back.
            .child(
                div().mx(px(-4.0)).child(
                    Textarea::new(&self.name)
                        .xsmall()
                        .appearance(false)
                        .bordered(false)
                        .text_center()
                        .text_color(p.boss_label_text)
                        .text_size(theme::rem(0.9))
                        .line_height(relative(1.2))
                        .font_weight(FontWeight::BOLD),
                ),
            );

        let row = |label: &'static str, field: &Entity<TimecodeField>, title: String| {
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap(theme::rem(0.3))
                .text_size(theme::rem(0.9))
                .line_height(theme::line_height(0.0, 0.9))
                .font_weight(FontWeight::SEMIBOLD)
                .child(div().flex_none().text_color(p.boss_prefix).child(label))
                .child(
                    div()
                        .id(SharedString::from(format!("boss-{label}-field")))
                        .child(field.clone())
                        .tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx)),
                )
        };

        div()
            .flex_none()
            .w(px(frame.label_region_px))
            .h(px(height))
            .flex()
            .flex_col()
            .items_stretch()
            .justify_center()
            .gap(theme::rem(0.2))
            .px(theme::rem(0.5))
            .py(theme::rem(0.4))
            .bg(p.boss_label_bg)
            .border_r_1()
            .border_color(p.label_border)
            .text_color(p.boss_label_text)
            .text_size(theme::rem(0.7))
            .font_weight(FontWeight::SEMIBOLD)
            .child(name_box)
            .child(row("Start:", &self.start, start_title()))
            .child(row("End:", &self.end, end_title()))
            .into_any_element()
    }

    /// A marker: label button, leader line and pin at the instance's effect time.
    fn marker(
        &self,
        m: MarkerView,
        p: &CanvasPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focus = window
            .use_keyed_state(
                SharedString::from(format!("boss-marker-focus-{}", m.id)),
                cx,
                |_, cx| cx.focus_handle(),
            )
            .read(cx)
            .clone();

        // The pin colours: needs-target wins over lethal.
        let (pin_colour, pin_glow, leader_colour, glow_blur) = if m.needs_target {
            (
                marker::NEEDS_TARGET_PIN,
                marker::NEEDS_TARGET_PIN_GLOW,
                marker::NEEDS_TARGET_LEADER,
                6.0,
            )
        } else if m.lethal {
            (
                marker::LETHAL_PIN,
                marker::LETHAL_PIN_GLOW,
                marker::LETHAL_LEADER,
                6.0,
            )
        } else {
            (marker::PIN, marker::PIN_GLOW, marker::LEADER, 4.0)
        };

        // Label colours.
        let (label_bg, label_text) = if m.needs_target {
            (
                rgb_hex(marker::NEEDS_TARGET_PIN),
                rgb_hex(marker::NEEDS_TARGET_LABEL_TEXT),
            )
        } else {
            (
                p.marker_label_bg,
                m.type_color.unwrap_or(p.marker_label_text),
            )
        };
        let ring = BoxShadow {
            color: p.marker_selected_ring,
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(0.0),
            spread_radius: px(2.0),
            inset: false,
        };

        // A tank buster's label starts with a 3px stripe in the tank accent, inside the border.
        let stripe = BoxShadow {
            color: rgb_hex(theme::TANK_BUSTER),
            offset: point(px(5.0), px(0.0)),
            blur_radius: px(0.0),
            spread_radius: px(0.0),
            inset: true,
        };
        let mut label_shadows = Vec::new();
        if m.tank_buster {
            label_shadows.push(stripe.clone());
        }
        if m.selected {
            label_shadows.push(ring.clone());
        }
        let select = {
            let state = self.state.clone();
            let id = m.id.clone();
            move |_: &mut Window, cx: &mut App| {
                state.update(cx, |s, cx| s.select_boss_instance(&id, cx));
            }
        };
        let select_key = select.clone();
        let title = m.title.clone();
        let label = div()
            .id(SharedString::from(format!("boss-marker-label-{}", m.id)))
            .track_focus(&focus.tab_stop(true))
            .flex_none()
            .max_w(px(140.0))
            .h(px(LABEL_HEIGHT))
            .px(px(5.0))
            .py(px(1.0))
            .rounded(px(theme::RADIUS_SM))
            .border_2()
            .border_color(if m.lethal {
                p.marker_lethal_border
            } else {
                Hsla::transparent_black()
            })
            .bg(label_bg)
            .text_color(label_text)
            .text_size(theme::rem(0.7))
            .line_height(px(12.0))
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .overflow_hidden()
            .text_ellipsis()
            .cursor_pointer()
            .when(m.tank_buster, |d| d.pl(px(8.0)))
            .when(!label_shadows.is_empty(), |d| d.shadow(label_shadows))
            .focus_visible(|s| {
                let mut shadows = focus_ring_shadows();
                if m.tank_buster {
                    shadows.push(stripe.clone());
                }
                if m.selected {
                    shadows.push(ring.clone());
                }
                focus_ring_style(s, shadows)
            })
            // An occluding label keeps the track from seeing the click.
            .block_mouse_except_scroll()
            .tooltip({
                let title = title.clone();
                move |window, cx| Tooltip::new(title.clone()).build(window, cx)
            })
            .on_click(move |_, window, cx| select(window, cx))
            .on_key_down(move |ev, window, cx| {
                if matches!(ev.keystroke.key.as_str(), "enter" | "space") {
                    select_key(window, cx);
                }
            })
            .child(m.display_name.clone());

        let mut column = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(m.left_px))
            .w(px(0.0))
            .child(
                div()
                    .absolute()
                    .left(px(m.label_dx))
                    .top(px(m.label_top))
                    .w(px(0.0))
                    .h(px(LABEL_HEIGHT))
                    .flex()
                    .justify_center()
                    .child(label),
            );
        if let Some([svg_left, svg_top, svg_w, svg_h, label_x, pin_x]) = m.leader {
            column = column.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let mut line = PathBuilder::stroke(px(1.0));
                        line.move_to(point(bounds.origin.x + px(label_x), bounds.origin.y));
                        line.line_to(point(
                            bounds.origin.x + px(pin_x),
                            bounds.origin.y + bounds.size.height,
                        ));
                        if let Ok(path) = line.build() {
                            window.paint_path(path, rgba_hex(leader_colour));
                        }
                    },
                )
                .absolute()
                .left(px(svg_left))
                .top(px(svg_top))
                .w(px(svg_w))
                .h(px(svg_h)),
            );
        }
        column
            .child(
                div()
                    .id(SharedString::from(format!("boss-marker-pin-{}", m.id)))
                    .absolute()
                    .left(px(-1.0))
                    .top(px(m.pin_top))
                    .w(px(2.0))
                    .h(px(m.pin_height))
                    .bg(rgb_hex(pin_colour))
                    .shadow(vec![BoxShadow {
                        color: rgba_hex(pin_glow),
                        offset: point(px(0.0), px(0.0)),
                        blur_radius: px(glow_blur),
                        spread_radius: px(0.0),
                        inset: false,
                    }])
                    .block_mouse_except_scroll()
                    .tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx)),
            )
            .into_any_element()
    }
}

/// Resolve everything a marker draws from the document, evaluation and colour preferences.
fn marker_view(
    inst: &BossAbilityInstance,
    ty: &BossAbilityType,
    layout: MarkerLayout,
    evaluation: &TimelineEvaluation,
    colors: &AbilityColorConfig,
    selected_id: Option<&str>,
) -> MarkerView {
    let target = marker_target_state(inst, ty);
    let lethal = is_lethal(&evaluation.damage_by_time, inst.effect_time);
    // The unset-target state wins the text/bg outright, so the type colour is suppressed there.
    let type_color = if target.targets_unset {
        None
    } else {
        ability_text_color(
            ty.damage_type,
            ty.target_pattern,
            colors.surfaced_scheme,
            colors,
        )
        .and_then(parse_hex_color)
        .map(theme::readable_text)
    };
    let title = marker_title(
        &layout.display_name,
        inst.effect_time,
        ty,
        target.targets_unset,
        lethal,
    );
    MarkerView {
        id: inst.id.clone(),
        left_px: layout.left_px as f32,
        label_dx: layout.label_dx as f32,
        label_top: layout.label_top as f32,
        display_name: layout.display_name.into(),
        title: title.into(),
        pin_top: layout.pin_top as f32,
        pin_height: layout.pin_height as f32,
        leader: layout.leader.map(|l| {
            [
                l.svg_left as f32,
                l.svg_top as f32,
                l.svg_width as f32,
                l.svg_height as f32,
                l.label_x as f32,
                l.pin_x as f32,
            ]
        }),
        lethal,
        needs_target: target.targets_unset,
        selected: selected_id == Some(inst.id.as_str()),
        tank_buster: ty.tank_buster.is_some(),
        type_color,
    }
}
