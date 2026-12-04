//! The mitigation inspector (right sidebar).
//!
//! Entry: `cx.new(|cx| MitInspectorPanel::new(window, cx))` (the right sidebar, top; shown
//! when a mit is selected).
//!
//! Always renders the mit's reference detail (`MitReferenceDetail`), then the controls the mit
//! has: the embedded target picker (`affects: target` / `target_or_self`), the Hold duration
//! field (held abilities) and the Children list (parent types with gated children).
//! [`SquareButton`] is the shared 20/22px bordered glyph button.

use std::rc::Rc;

use gpui::{
    canvas, div, point, prelude::*, px, App, ClickEvent, Context, Div, ElementId, Entity,
    FocusHandle, FontWeight, Hsla, IntoElement, KeyDownEvent, PathBuilder, Render, SharedString,
    Subscription, Window,
};
use gpui_component::{
    input::{Input, InputEvent, InputState},
    tooltip::Tooltip,
};

use ffxiv_timeline_core::{
    data::mit_library::{get_gated_children_of, get_mit_by_id},
    domain::{
        placement::{child_zone_bounds, SecRange, GATED_CHILD_MIN_GAP_SECONDS},
        targeting::targeting_for_mit,
        types::{instance_active_duration_seconds, MitAffects, MitigationInstance, MitigationType},
    },
    logic::{
        js_format::js_parse_int, target_picker::slot_label, timeline_constants::seconds_to_timecode,
    },
    state::timeline_store::{default_child_positions, MitInstanceInput, MitInstancePatch},
    util::js_number_to_string,
};

use crate::{
    app::state::AppState,
    ui::{
        buttons::ButtonClass,
        controls::{ButtonLook, CssButton},
        focus,
        panels::{
            mit_reference_detail::MitReferenceDetail,
            target_picker::{TargetPicker, TargetPickerProps},
        },
        shared::{observe_state, section_heading, JobIcon},
        text::letter_spaced_upper,
        theme::{self, rgb_hex},
    },
};

// ─── SquareButton ────────────────────────────────────────────────────────────

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Colours of one state of a [`SquareButton`].
#[derive(Clone, Copy)]
pub(super) struct SquareSkin {
    pub bg: Hsla,
    pub border: Hsla,
    pub fg: Hsla,
}

/// A fixed-size bordered glyph button with a hover skin: radius 3, line height of one em,
/// no padding, pointer cursor, focus ring on keyboard focus.
#[derive(IntoElement)]
pub(super) struct SquareButton {
    id: ElementId,
    size: f32,
    glyph: &'static str,
    font_rem: f32,
    italic: bool,
    rest: SquareSkin,
    hover: SquareSkin,
    tooltip: SharedString,
    on_click: ClickHandler,
}

impl SquareButton {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<ElementId>,
        size: f32,
        glyph: &'static str,
        font_rem: f32,
        rest: SquareSkin,
        hover: SquareSkin,
        tooltip: impl Into<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            size,
            glyph,
            font_rem,
            italic: false,
            rest,
            hover,
            tooltip: tooltip.into(),
            on_click: Rc::new(on_click),
        }
    }

    /// Renders the glyph in italics, to match an italic row.
    pub fn italic(mut self, italic: bool) -> Self {
        self.italic = italic;
        self
    }
}

impl RenderOnce for SquareButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let hovered = window.use_keyed_state((self.id.clone(), "hover"), cx, |_, _| false);
        let focus: FocusHandle = window
            .use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let skin = if *hovered.read(cx) {
            self.hover
        } else {
            self.rest
        };
        let ring = focus.is_focused(window) && window.last_input_was_keyboard();
        let tooltip = self.tooltip;
        let on_click = self.on_click;
        div()
            .id(self.id)
            .track_focus(&focus.tab_stop(true))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(self.size))
            .h(px(self.size))
            .rounded(px(theme::RADIUS_SM))
            .border_1()
            .border_color(skin.border)
            .bg(skin.bg)
            .text_color(skin.fg)
            .text_size(theme::rem(self.font_rem))
            .line_height(theme::line_height(1.0, self.font_rem))
            .when(self.italic, |d| d.italic())
            .cursor_pointer()
            .on_hover(move |h, _, cx| {
                hovered.update(cx, |v, cx| {
                    if *v != *h {
                        *v = *h;
                        cx.notify();
                    }
                });
            })
            .on_click(move |e, w, cx| on_click(e, w, cx))
            .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            .when(ring, |d| d.child(focus::chromium_ring(theme::RADIUS_SM)))
            .child(self.glyph)
    }
}

// ─── The panel ───────────────────────────────────────────────────────────────

pub struct MitInspectorPanel {
    state: Entity<AppState>,
    picker: Option<Entity<TargetPicker>>,
    held: Option<(String, Entity<HeldDurationField>)>,
    _state_sub: Subscription,
}

impl MitInspectorPanel {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (state, sub) = observe_state(cx);
        Self {
            state,
            picker: None,
            held: None,
            _state_sub: sub,
        }
    }
}

/// An uppercase letter-spaced caption of the right sidebar: the
/// wrapper carries the text style the shaped glyphs must agree with.
pub(super) fn caption(
    window: &Window,
    text: &str,
    em: f32,
    font_rem: f32,
    weight: FontWeight,
    color: u32,
) -> Div {
    div()
        .text_color(rgb_hex(color))
        .text_size(theme::rem(font_rem))
        .line_height(theme::line_height(0.0, font_rem))
        .font_weight(weight)
        .child(letter_spaced_upper(window, text, em, font_rem, weight))
}

impl Render for MitInspectorPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _perf = crate::ui::perf::scope("MitInspectorPanel");
        let empty = || div().into_any_element();
        let app = self.state.read(cx);
        let Some(timeline) = app.timeline() else {
            return empty();
        };
        let Some(selected) = app
            .selected_instance()
            .filter(|s| s.kind == ffxiv_timeline_core::state::timeline_store::SelectedKind::Mit)
        else {
            return empty();
        };
        let Some(mit) = timeline
            .mitigation_instances
            .iter()
            .find(|m| m.id == selected.id)
        else {
            return empty();
        };
        let Some(ty) = get_mit_by_id(&mit.type_id) else {
            return empty();
        };
        let lane_duration_sec = app.view().zoom.metrics(Some(&timeline)).lane_duration_sec;

        let targeting = targeting_for_mit(mit, ty);
        let child_types = get_gated_children_of(&ty.id);
        let is_held = ty.min_duration_seconds.is_some();
        let slot = timeline.roster.iter().find(|s| s.id == mit.player_slot_id);
        let slot_label_text = slot.map_or_else(|| "—".to_string(), slot_label);

        let state = self.state.clone();
        let close = CssButton::new(
            "mit-inspector-close",
            ButtonLook::Class(ButtonClass::CloseGlyphSmall),
        )
        .label("×")
        .tooltip("Deselect")
        .on_click(move |_, _, cx| state.update(cx, |s, cx| s.deselect_instance(cx)));

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(theme::rem(0.5))
            .child(caption(
                window,
                "Mit",
                0.04,
                0.85,
                FontWeight::BOLD,
                theme::TEXT_LABEL,
            ))
            .child(close);

        let detail_line = div()
            .flex()
            .flex_col()
            .gap(theme::rem(0.15))
            .min_w_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::rem(0.3))
                    .text_color(rgb_hex(theme::TEXT_SUBTLE))
                    .text_size(theme::rem(0.72))
                    .line_height(theme::line_height(0.0, 0.72))
                    .children(slot.map(|s| {
                        JobIcon::new("mit-inspector-slot-icon", s.job)
                            .size(px(16.))
                            .title(slot_label_text.clone())
                    }))
                    .child(slot_label_text.clone())
                    .child("·")
                    .child(seconds_to_timecode(mit.effect_time)),
            );

        let reference = div().child(MitReferenceDetail::new(ty.clone()).block());

        // Embedded target picker.
        let target = (targeting.max_count > 0).then(|| {
            let excluded: Vec<String> = if ty.affects == MitAffects::Target {
                vec![mit.player_slot_id.clone()]
            } else {
                Vec::new()
            };
            let mit_id = mit.id.clone();
            let on_change_state = self.state.clone();
            let on_close_state = self.state.clone();
            let props = TargetPickerProps {
                roster: timeline.roster.to_vec(),
                selected_ids: targeting.selection.clone(),
                max_selections: targeting.max_count,
                min_selections: Some(targeting.min_count),
                excluded_slot_ids: excluded,
                on_change: Rc::new(move |ids, _, cx| {
                    on_change_state.update(cx, |s, cx| {
                        s.edit(cx, |store, _| {
                            store.update_mitigation_instance(
                                &mit_id,
                                MitInstancePatch {
                                    target_slot_ids: Some(ids),
                                    ..Default::default()
                                },
                            )
                        });
                    });
                }),
                // Esc still deselects (via `on_close`); click-outside is owned by the
                // editor's selection model, not the picker.
                on_close: Rc::new(move |_, cx| {
                    on_close_state.update(cx, |s, cx| s.deselect_instance(cx));
                }),
                dismiss_on_outside_click: false,
            };
            let picker = match &self.picker {
                Some(picker) => {
                    picker.update(cx, |p, cx| p.set_props(props, cx));
                    picker.clone()
                }
                None => {
                    let picker = cx.new(|cx| TargetPicker::new(props, window, cx).bare());
                    self.picker = Some(picker.clone());
                    picker
                }
            };
            div()
                .flex()
                .flex_col()
                .gap(theme::rem(0.3))
                .border_t_1()
                .border_color(rgb_hex(theme::INSPECTOR_RULE))
                .pt(theme::rem(0.5))
                .child(picker)
        });
        if target.is_none() {
            self.picker = None;
        }

        // Hold duration.
        let held = is_held.then(|| {
            if self.held.as_ref().is_none_or(|(id, _)| *id != mit.id) {
                let id = mit.id.clone();
                let field = cx.new(|cx| HeldDurationField::new(id, window, cx));
                self.held = Some((mit.id.clone(), field));
            }
            self.held.as_ref().map(|(_, f)| f.clone())
        });
        if !is_held {
            self.held = None;
        }

        // Children.
        let children = (!child_types.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap(theme::rem(0.3))
                .border_t_1()
                .border_color(rgb_hex(theme::INSPECTOR_RULE))
                .pt(theme::rem(0.5))
                .child(section_heading(window, "Children", 0.72))
                .children(child_types.iter().map(|ct| {
                    child_slot_list(
                        &self.state,
                        mit,
                        ty,
                        ct,
                        &timeline.mitigation_instances,
                        lane_duration_sec,
                    )
                }))
        });

        div()
            .id("mit-inspector-panel")
            .flex()
            .flex_col()
            .flex_none()
            .gap(theme::rem(0.55))
            .px(theme::rem(0.9))
            .py(theme::rem(0.75))
            .border_b_1()
            .border_color(rgb_hex(theme::BORDER))
            .child(header)
            .child(detail_line)
            .child(reference)
            .children(target)
            .children(held.flatten())
            .children(children)
            .into_any_element()
    }
}

// ─── Children ────────────────────────────────────────────────────────────────

fn square_skins(
    rest_bg: Hsla,
    hover_bg: Hsla,
    hover_border: Hsla,
    hover_fg: Hsla,
) -> (SquareSkin, SquareSkin) {
    (
        SquareSkin {
            bg: rest_bg,
            border: rgb_hex(theme::BORDER_FIELD),
            fg: rgb_hex(theme::TEXT_LABEL),
        },
        SquareSkin {
            bg: hover_bg,
            border: hover_border,
            fg: hover_fg,
        },
    )
}

/// One row per charge of one gated child type of the selected parent.
fn child_slot_list(
    state: &Entity<AppState>,
    parent: &MitigationInstance,
    parent_type: &MitigationType,
    child_type: &MitigationType,
    all_mits: &[MitigationInstance],
    lane_duration_sec: f64,
) -> impl IntoElement {
    let instances: Vec<&MitigationInstance> = all_mits
        .iter()
        .filter(|m| {
            m.type_id == child_type.id && m.parent_instance_id.as_deref() == Some(&parent.id)
        })
        .collect();
    let exec_zone = child_type
        .execution_zone_seconds
        .unwrap_or(parent_type.duration_seconds);
    let canonical = default_child_positions(parent.effect_time, child_type.max_charges);
    // Match the drag-time clamp: the same zone bounds the canvas uses.
    let SecRange {
        min_sec: zone_min,
        max_sec: zone_max,
    } = child_zone_bounds(parent.effect_time, exec_zone, lane_duration_sec);

    // Pick a placement for a re-added child at `row`. Start at the canonical position; if
    // it's within the 2s gap of any existing sibling, shift to the nearest side that has
    // room. Always clamped to the execution zone.
    let pick_re_add_position = |row: usize| -> f64 {
        let clamp = |v: f64| v.min(zone_max).max(zone_min);
        let mut candidate = clamp(canonical.get(row).copied().unwrap_or(zone_min));
        for sib in &instances {
            if (candidate - sib.effect_time).abs() < GATED_CHILD_MIN_GAP_SECONDS {
                let right = sib.effect_time + GATED_CHILD_MIN_GAP_SECONDS;
                let left = sib.effect_time - GATED_CHILD_MIN_GAP_SECONDS;
                let right_fits = right <= zone_max;
                let left_fits = left >= zone_min;
                candidate = if right_fits && !left_fits {
                    right
                } else if left_fits && !right_fits {
                    left
                } else {
                    right
                };
                candidate = clamp(candidate);
            }
        }
        candidate
    };

    let mut rows = Vec::new();
    for row in 0..child_type.max_charges as usize {
        let inst = instances
            .iter()
            .find(|m| m.charge_row.unwrap_or(0.0) == row as f64);
        let label = if child_type.max_charges > 1 {
            format!("{} #{}", child_type.name, row + 1)
        } else {
            child_type.name.clone()
        };
        let row_id = ElementId::from(SharedString::from(format!(
            "child-slot-{}-{}-{row}",
            parent.id, child_type.id
        )));
        let li = div()
            .flex()
            .items_center()
            .gap(theme::rem(0.4))
            .text_size(theme::rem(0.78))
            .line_height(theme::line_height(0.0, 0.78));
        let state = state.clone();
        rows.push(match inst {
            Some(inst) => {
                let active_end = inst.effect_time + child_type.duration_seconds;
                let inst_id = inst.id.clone();
                let (rest, hover) = square_skins(
                    gpui::transparent_black(),
                    theme::rgba_hex(0xe444442e),
                    rgb_hex(theme::DANGER_DENSE),
                    rgb_hex(theme::TEXT_REMOVE_HOVER),
                );
                li.text_color(rgb_hex(theme::TEXT_TOGGLE))
                    .child(div().child(label))
                    .child(
                        div()
                            .text_color(rgb_hex(theme::TEXT_CAPTION))
                            .text_size(theme::rem(0.72))
                            .line_height(theme::line_height(0.0, 0.72))
                            .child(format!("@ {}", seconds_to_timecode(inst.effect_time))),
                    )
                    .when(child_type.duration_seconds > 0.0, |d| {
                        d.child(
                            div()
                                .text_color(rgb_hex(theme::TEXT_MUTED))
                                .text_size(theme::rem(0.7))
                                .line_height(theme::line_height(0.0, 0.7))
                                .italic()
                                .child(format!(
                                    "({}–{})",
                                    seconds_to_timecode(inst.effect_time),
                                    seconds_to_timecode(active_end)
                                )),
                        )
                    })
                    .child(div().ml_auto().child(SquareButton::new(
                        row_id,
                        20.0,
                        "×",
                        0.85,
                        rest,
                        hover,
                        "Remove this child",
                        move |_, _, cx| {
                            state.update(cx, |s, cx| {
                                s.edit(cx, |store, _| store.remove_mitigation_instance(&inst_id));
                            });
                        },
                    )))
                    .into_any_element()
            }
            None => {
                let input = MitInstanceInput {
                    type_id: child_type.id.clone(),
                    player_slot_id: parent.player_slot_id.clone(),
                    effect_time: pick_re_add_position(row),
                    target_slot_ids: Vec::new(),
                    parent_instance_id: Some(parent.id.clone()),
                    charge_row: Some(row as u32),
                    held_duration_seconds: None,
                };
                let (rest, hover) = square_skins(
                    gpui::transparent_black(),
                    theme::rgba_hex(0x66ccff2e),
                    rgb_hex(theme::SELECTION),
                    rgb_hex(theme::TEXT_ADD_HOVER),
                );
                li.text_color(rgb_hex(theme::TEXT_EMPTY))
                    .italic()
                    .child(div().child(label))
                    .child(
                        div().ml_auto().child(
                            SquareButton::new(
                                row_id,
                                20.0,
                                "+",
                                0.85,
                                rest,
                                hover,
                                "Re-add at default position",
                                move |_, _, cx| {
                                    let input = input.clone();
                                    state.update(cx, |s, cx| {
                                        let _ = s.edit(cx, |store, _| {
                                            store.add_mitigation_instance(input)
                                        });
                                    });
                                },
                            )
                            .italic(true),
                        ),
                    )
                    .into_any_element()
            }
        });
    }
    div().flex().flex_col().gap(theme::rem(0.2)).children(rows)
}

// ─── Hold duration ───────────────────────────────────────────────────────────

/// What [`HeldDurationField`] derives from the document for one held mit.
struct HeldInfo {
    floor: f64,
    max_hold: f64,
    stored_active: f64,
    /// The truncation-aware hold the bar shows.
    effective_hold: f64,
}

fn held_info(app: &AppState, mit_id: &str) -> Option<HeldInfo> {
    let timeline = app.timeline()?;
    let mit = timeline
        .mitigation_instances
        .iter()
        .find(|m| m.id == mit_id)?;
    let ty = get_mit_by_id(&mit.type_id)?;
    let floor = ty.min_duration_seconds.unwrap_or(0.0);
    let ceiling = ty.duration_seconds;
    let stored_active = instance_active_duration_seconds(ty, Some(mit));
    // When truncated, the visible active window = min(stored,
    // dispelled_at − effect_time). Clamp at the floor so an extreme truncation never
    // reports a negative hold.
    let dispelled_at = app
        .evaluation()
        .per_instance
        .get(mit_id)
        .and_then(|s| s.dispelled_at);
    let effective_active = match dispelled_at {
        Some(d) => floor.max(stored_active.min(d - mit.effect_time)),
        None => stored_active,
    };
    Some(HeldInfo {
        floor,
        max_hold: ceiling - floor,
        stored_active,
        effective_hold: effective_active - floor,
    })
}

/// Numeric editor for held-ability hold time: the seconds the player keeps the ability
/// channeled before releasing. The stored `held_duration_seconds` is the TOTAL active window
/// length; the field translates to/from hold time at the edges (hold = active − min duration).
/// Like a number input, every parseable change commits at once and the
/// shown value re-syncs from the document after each render (a value above the truncation
/// point snaps back; an unparseable draft reverts).
struct HeldDurationField {
    state: Entity<AppState>,
    mit_id: String,
    input: Entity<InputState>,
    /// Guards `set_value` calls made by the field itself.
    syncing: bool,
    /// The pointer is over the field (the spin buttons show then).
    hovered: bool,
    _subs: Vec<Subscription>,
}

impl HeldDurationField {
    fn new(mit_id: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (state, state_sub) = observe_state(cx);
        let input = cx.new(|cx| InputState::new(window, cx));
        let input_sub = cx.subscribe_in(&input, window, Self::on_input_event);
        Self {
            state,
            mit_id,
            input,
            syncing: false,
            hovered: false,
            _subs: vec![state_sub, input_sub],
        }
    }

    fn on_input_event(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.syncing || !matches!(event, InputEvent::Change) {
            return;
        }
        let draft = input.read(cx).value();
        if let Some(parsed) = js_parse_int(&draft) {
            self.commit(parsed, cx);
        }
        cx.notify();
    }

    /// Clamps the hold to `0..=max_hold`, translates to the active window and stores it if it
    /// differs from the stored one.
    fn commit(&mut self, parsed: f64, cx: &mut Context<Self>) {
        let Some(info) = held_info(self.state.read(cx), &self.mit_id) else {
            return;
        };
        let clamped_hold = parsed.min(info.max_hold).max(0.0);
        let new_active = clamped_hold + info.floor;
        if new_active != info.stored_active {
            let id = self.mit_id.clone();
            self.state.update(cx, |s, cx| {
                s.edit(cx, |store, _| {
                    store.update_mitigation_instance(
                        &id,
                        MitInstancePatch {
                            held_duration_seconds: Some(new_active),
                            ..Default::default()
                        },
                    )
                });
            });
        }
    }

    /// ArrowUp / ArrowDown change the hold by `delta` (1 per step).
    fn step(&mut self, delta: f64, cx: &mut Context<Self>) {
        let Some(info) = held_info(self.state.read(cx), &self.mit_id) else {
            return;
        };
        let current = js_parse_int(&self.input.read(cx).value()).unwrap_or(info.effective_hold);
        self.commit(current + delta, cx);
        cx.notify();
    }
}

/// Spin buttons of the number field: a 15x20 `#2c2c2c` block at the right of the content box
/// with a `#9f9f9f` up and down triangle, shown while the input is hovered or focused. The
/// upper half steps up, the lower half down.
fn spin_buttons(
    id: &'static str,
    on_step: impl Fn(f64, &mut Window, &mut App) + Clone + 'static,
) -> impl IntoElement {
    let half = |suffix: &'static str, delta: f64, top: bool| {
        let on_step = on_step.clone();
        div()
            .id((ElementId::from(id), suffix))
            .absolute()
            .left_0()
            .right_0()
            .h(px(10.))
            .when(top, |d| d.top_0())
            .when(!top, |d| d.bottom_0())
            .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                window.prevent_default()
            })
            .on_click(move |_, window, cx| on_step(delta, window, cx))
    };
    div()
        .absolute()
        .top(theme::rem(0.1))
        .right(theme::rem(0.3))
        .w(px(15.))
        .h(px(20.))
        .bg(rgb_hex(theme::SPIN_BUTTON_BG))
        .child(
            canvas(
                |_, _, _| (),
                |bounds, _, window, _| {
                    let colour = rgb_hex(theme::SPIN_BUTTON_ARROW);
                    let (left, top) = (bounds.left(), bounds.top());
                    let triangle = |apex_y: f32, base_y: f32| {
                        let mut path = PathBuilder::fill();
                        path.move_to(point(left + px(7.5), top + px(apex_y)));
                        path.line_to(point(left + px(12.0), top + px(base_y)));
                        path.line_to(point(left + px(3.0), top + px(base_y)));
                        path.close();
                        path.build()
                    };
                    for path in [triangle(1.0, 7.0), triangle(19.0, 13.0)]
                        .into_iter()
                        .flatten()
                    {
                        window.paint_path(path, colour);
                    }
                },
            )
            .absolute()
            .size_full(),
        )
        .child(half("up", 1.0, true))
        .child(half("down", -1.0, false))
}

impl Render for HeldDurationField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(info) = held_info(self.state.read(cx), &self.mit_id) else {
            return div().into_any_element();
        };
        // Controlled input: re-sync the text with the document after every change.
        let draft = self.input.read(cx).value();
        if js_parse_int(&draft) != Some(info.effective_hold) {
            self.syncing = true;
            let text = js_number_to_string(info.effective_hold);
            self.input.update(cx, |s, cx| s.set_value(text, window, cx));
            self.syncing = false;
        }

        let input_handle = gpui::Focusable::focus_handle(self.input.read(cx), cx);
        let focused = input_handle.is_focused(window);
        let spin = {
            let this = cx.weak_entity();
            let handle = input_handle.clone();
            spin_buttons("mit-inspector-held-spin", move |delta, window, cx| {
                window.focus(&handle, cx);
                this.update(cx, |this, cx| this.step(delta, cx)).ok();
            })
        };
        let field = div()
            .id("mit-inspector-held-input")
            .relative()
            .flex()
            .items_center()
            .w(theme::rem(4.0))
            .rounded(px(theme::RADIUS_SM))
            .border_1()
            .border_color(rgb_hex(theme::BORDER))
            .bg(rgb_hex(theme::BG_APP))
            .pl(theme::rem(0.3) + px(1.))
            .pr(theme::rem(0.3))
            .py(theme::rem(0.1))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if this.hovered != *hovered {
                    this.hovered = *hovered;
                    cx.notify();
                }
            }))
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                match ev.keystroke.key.as_str() {
                    "up" => this.step(1.0, cx),
                    "down" => this.step(-1.0, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(
                Input::new(&self.input)
                    .appearance(false)
                    .text_color(rgb_hex(theme::TEXT))
                    .text_size(theme::rem(1.0))
                    .line_height(theme::line_height(0.0, 1.0))
                    .p_0()
                    .h_auto(),
            )
            .when(self.hovered || focused, |d| d.child(spin))
            .when(focused, |d| d.child(focus::chromium_ring(theme::RADIUS_SM)));

        div()
            .flex()
            .items_center()
            .gap(theme::rem(0.4))
            .border_t_1()
            .border_color(rgb_hex(theme::INSPECTOR_RULE))
            .pt(theme::rem(0.5))
            .child(
                div()
                    .id("mit-inspector-held-label")
                    .child(caption(
                        window,
                        "Hold duration",
                        0.04,
                        0.72,
                        FontWeight::NORMAL,
                        theme::TEXT_CAPTION,
                    ))
                    .on_click(move |_, window, cx| window.focus(&input_handle, cx)),
            )
            .child(field)
            .child(
                div()
                    .text_color(rgb_hex(theme::TEXT_MUTED))
                    .text_size(theme::rem(0.72))
                    .line_height(theme::line_height(0.0, 0.72))
                    .child(format!("0–{}s", js_number_to_string(info.max_hold))),
            )
            .into_any_element()
    }
}
