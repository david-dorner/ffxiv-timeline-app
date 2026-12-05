//! One placement of the expanded type with its
//! timecode field, the caution icon, the Re-target popover and the delete button.

use std::{cell::Cell, rc::Rc};

use gpui::{
    div, prelude::*, px, Context, Entity, FontWeight, IntoElement, MouseButton, Render,
    SharedString, Subscription, Window,
};

use ffxiv_timeline_core::{
    domain::{tank_buster::picker_excluded_slot_ids, targeting::targeting_for_boss},
    logic::boss_panel::{instance_time_for_update, instance_time_valid},
    state::timeline_store::BossInstancePatch,
};

use super::scroll::SidebarScroll;
use crate::{
    app::state::AppState,
    ui::{
        buttons::ButtonKind,
        controls::{AppButton, ButtonLook},
        fields::{DraftEvent, FieldLook, TimecodeField},
        icons::{icon_inherit, IconName},
        panels::target_picker::{
            track_bounds, PressBounds, TargetPicker, TargetPickerProps, POPOVER_PRIORITY,
        },
        popover_fit::fit_popover,
        shared::observe_state,
        text::letter_spaced,
        theme::{self, rgb_hex},
    },
};

pub struct InstanceRow {
    state: Entity<AppState>,
    instance_id: String,
    /// `Some(n)` inside the phase-grouped list: the `P{n}` pill.
    phase_ordinal: Option<usize>,
    time: Entity<TimecodeField>,
    /// The live fight length for the field's `validate` (the closure outlives renders).
    fight: Rc<Cell<f64>>,
    /// The Re-target popover, while it is open.
    picker: Option<Entity<TargetPicker>>,
    retarget_bounds: PressBounds,
    scroll: Rc<SidebarScroll>,
    _subs: Vec<Subscription>,
}

impl InstanceRow {
    pub fn new(
        instance_id: String,
        scroll: Rc<SidebarScroll>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (state, state_sub) = observe_state(cx);
        let (effect_time, fight_sec) = state
            .read(cx)
            .timeline()
            .map(|t| {
                let time = t
                    .boss_ability_instances
                    .iter()
                    .find(|i| i.id == instance_id)
                    .map_or(0.0, |i| i.effect_time);
                (time, t.metadata.fight_duration_sec)
            })
            .unwrap_or((0.0, 0.0));
        let fight = Rc::new(Cell::new(fight_sec));
        let time = cx.new(|cx| {
            let fight = fight.clone();
            TimecodeField::new_timecode(effect_time, FieldLook::InstanceTimecode, window, cx)
                .validate(move |n| instance_time_valid(*n, fight.get()))
        });
        let time_sub = cx.subscribe_in(&time, window, |this, _, ev: &DraftEvent<f64>, _, cx| {
            if let DraftEvent::Commit(n) = ev {
                this.commit_time(*n, cx);
            }
        });
        Self {
            state,
            instance_id,
            phase_ordinal: None,
            time,
            fight,
            picker: None,
            retarget_bounds: Rc::new(Cell::new(Default::default())),
            scroll,
            _subs: vec![state_sub, time_sub],
        }
    }

    pub fn set_phase_ordinal(&mut self, ordinal: Option<usize>, cx: &mut Context<Self>) {
        if self.phase_ordinal != ordinal {
            self.phase_ordinal = ordinal;
            cx.notify();
        }
    }

    /// Sets the effect time to `n`, clamped to `0..=fight`.
    fn commit_time(&mut self, n: f64, cx: &mut Context<Self>) {
        let id = self.instance_id.clone();
        let time = instance_time_for_update(n, self.fight.get());
        self.state.update(cx, |s, cx| {
            s.edit(cx, |store, _| {
                store.update_boss_ability_instance(
                    &id,
                    BossInstancePatch {
                        effect_time: Some(time),
                        ..Default::default()
                    },
                )
            });
        });
    }

    fn select(&self, cx: &mut Context<Self>) {
        let id = self.instance_id.clone();
        self.state
            .update(cx, |s, cx| s.select_boss_instance(&id, cx));
    }

    fn remove(&self, cx: &mut Context<Self>) {
        let id = self.instance_id.clone();
        self.state.update(cx, |s, cx| {
            s.edit(cx, |store, _| store.remove_boss_ability_instance(&id));
        });
    }
}

/// The `P{ordinal}` pill of a placement row.
fn phase_pill(window: &Window, ordinal: usize) -> impl IntoElement {
    div()
        .flex_none()
        .mr(theme::rem(0.35))
        .px(theme::rem(0.3))
        .py(theme::rem(0.05))
        .rounded(px(theme::RADIUS_SM))
        .border_1()
        .border_color(rgb_hex(theme::SELECTION_BORDER))
        .bg(rgb_hex(theme::BG_SELECTED))
        .text_color(rgb_hex(theme::TEXT_LINK))
        .text_size(theme::rem(0.65))
        .line_height(theme::line_height(0.0, 0.65))
        .font_weight(FontWeight::BOLD)
        .child(letter_spaced(
            window,
            format!("P{ordinal}"),
            0.04,
            0.65,
            FontWeight::BOLD,
        ))
}

impl Render for InstanceRow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(timeline) = self.state.read(cx).timeline() else {
            return div().into_any_element();
        };
        let Some(instance) = timeline
            .boss_ability_instances
            .iter()
            .find(|i| i.id == self.instance_id)
        else {
            return div().into_any_element();
        };
        let Some(ty) = timeline
            .boss_ability_types
            .iter()
            .find(|t| t.id == instance.type_id)
        else {
            return div().into_any_element();
        };
        let targeting = targeting_for_boss(instance, ty);
        let selected = self
            .state
            .read(cx)
            .selected_instance()
            .is_some_and(|s| s.id == self.instance_id);
        self.fight.set(timeline.metadata.fight_duration_sec);
        if *self.time.read(cx).value() != instance.effect_time {
            let value = instance.effect_time;
            self.time.update(cx, |f, cx| f.set_value(value, window, cx));
        }

        // The picker keeps following the document while it is open.
        if let Some(picker) = &self.picker {
            if targeting.max_count == 0 {
                self.picker = None;
            } else {
                let props = self.picker_props(
                    timeline.roster.to_vec(),
                    targeting.selection.clone(),
                    targeting.min_count,
                    targeting.max_count,
                    picker_excluded_slot_ids(ty, &timeline.roster),
                    cx,
                );
                picker.update(cx, |p, cx| p.set_props(props, cx));
            }
        }

        let this = cx.weak_entity();
        let has_caution = targeting.max_count > 0 && !targeting.is_complete;
        let wrap_retarget = self.retarget_wraps(has_caution);
        let retarget = (targeting.max_count > 0).then(|| {
            let this = this.clone();
            div()
                .relative()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(track_bounds(self.retarget_bounds.clone()))
                .child(
                    AppButton::new(
                        "boss-instance-retarget",
                        ButtonLook::Kind(ButtonKind::LinkButton),
                    )
                    .size_rem(1.0)
                    .when_else(
                        wrap_retarget,
                        |b| {
                            // The label breaks at its hyphen once the row is short of room;
                            // the box keeps its flex size and the lines are centred.
                            b.width(if has_caution { 43.1 } else { 63.5 }).child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .child("Re-")
                                    .child("target"),
                            )
                        },
                        |b| b.label("Re-target"),
                    )
                    .on_click(move |_, window, cx| {
                        this.update(cx, |row, cx| row.toggle_retarget(window, cx))
                            .ok();
                    }),
                )
        });
        let caution = (targeting.max_count > 0 && !targeting.is_complete).then(|| {
            div()
                .id("boss-instance-caution")
                .flex_none()
                .tooltip(|window, cx| {
                    gpui_component::tooltip::Tooltip::new("Targets not set").build(window, cx)
                })
                .child(icon_inherit(IconName::Caution, px(14.)).text_color(rgb_hex(theme::WARNING)))
        });
        let delete = {
            let this = this.clone();
            div()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    AppButton::new(
                        "boss-instance-delete",
                        ButtonLook::Kind(ButtonKind::RemoveGlyph),
                    )
                    .label("×")
                    .tooltip("Delete this placement")
                    .on_click(move |_, _, cx| {
                        this.update(cx, |row, cx| row.remove(cx)).ok();
                    }),
                )
        };

        let body = div()
            .id("boss-instance-row-body")
            .flex()
            .items_center()
            .gap(theme::rem(0.4))
            .px(theme::rem(0.4))
            .py(theme::rem(0.3))
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| this.select(cx)))
            .when_some(self.phase_ordinal, |d, ordinal| {
                d.child(phase_pill(window, ordinal))
            })
            .child(
                div()
                    .flex_none()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(self.time.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::rem(0.4))
                    .ml_auto()
                    .children(caution)
                    .children(retarget)
                    .child(delete),
            );

        let ring = gpui::BoxShadow {
            color: rgb_hex(theme::SELECTION).opacity(0.4),
            offset: gpui::point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(1.),
            inset: false,
        };
        let popover = self.picker.clone().map(|picker| {
            fit_popover(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top_full()
                    .mt(px(4.))
                    .flex()
                    .justify_end()
                    .child(picker),
                POPOVER_PRIORITY,
            )
        });
        div()
            .id(SharedString::from(format!(
                "boss-instance-row-{}",
                self.instance_id
            )))
            .relative()
            .rounded(px(theme::RADIUS_SM))
            .border_1()
            .border_color(gpui::transparent_black())
            .bg(rgb_hex(theme::BG_POPOVER))
            // The selected border wins over the hover border.
            .when(!selected, |d| {
                d.hover(|s| s.border_color(rgb_hex(theme::BORDER_FIELD)))
            })
            .when(selected, |d| {
                d.border_color(rgb_hex(theme::SELECTION)).shadow(vec![ring])
            })
            .child(self.scroll.row_probe(self.instance_id.clone()))
            .child(body)
            .children(popover)
            .into_any_element()
    }
}

impl InstanceRow {
    /// Whether the `Re-target` label wraps at its hyphen at the sidebar's width: the actions
    /// block is `[caution] Re-target ×`; when it does not fit beside the pill and the timecode
    /// field the label wraps (an exact fit wraps too: the flex base size is rounded up).
    fn retarget_wraps(&self, has_caution: bool) -> bool {
        const PANEL: f32 = 247.0;
        const SCROLLBAR: f32 = 15.0;
        // entry border + padding, row border, body padding.
        const CHROME: f32 = 2.0 + 16.0 + 2.0 + 12.8;
        const GAP: f32 = 6.4;
        const TIMECODE: f32 = 64.0;
        const LABEL: f32 = 63.5;
        const DELETE: f32 = 22.1;
        const CAUTION: f32 = 14.0;
        let panel = PANEL
            - if self.scroll.overflows() {
                SCROLLBAR
            } else {
                0.0
            };
        let pill = self.phase_ordinal.map_or(0.0, |n| {
            let digits = n.to_string().len() as f32;
            24.8 + 6.0 * (digits - 1.0) + 5.6 + GAP
        });
        let available = panel - CHROME - pill - TIMECODE - GAP;
        let natural = if has_caution { CAUTION + GAP } else { 0.0 } + LABEL + GAP + DELETE;
        natural >= available - 0.1
    }

    fn picker_props(
        &self,
        roster: Vec<ffxiv_timeline_core::domain::types::PlayerSlot>,
        selection: Vec<String>,
        min: usize,
        max: usize,
        excluded: Vec<String>,
        cx: &mut Context<Self>,
    ) -> TargetPickerProps {
        let this = cx.weak_entity();
        TargetPickerProps {
            roster,
            selected_ids: selection,
            max_selections: max,
            min_selections: Some(min),
            excluded_slot_ids: excluded,
            on_change: {
                let this = this.clone();
                Rc::new(move |ids, _, cx| {
                    this.update(cx, |row, cx| row.set_targets(ids, cx)).ok();
                })
            },
            on_close: Rc::new(move |_, cx| {
                this.update(cx, |row, cx| {
                    if row.picker.take().is_some() {
                        cx.notify();
                    }
                })
                .ok();
            }),
            dismiss_on_outside_click: true,
        }
    }

    /// Sets the instance's target slots.
    fn set_targets(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        let id = self.instance_id.clone();
        self.state.update(cx, |s, cx| {
            s.edit(cx, |store, _| {
                store.update_boss_ability_instance(
                    &id,
                    BossInstancePatch {
                        target_slot_ids: Some(ids),
                        ..Default::default()
                    },
                )
            });
        });
    }

    /// The Re-target click: select the row and toggle the popover.
    fn toggle_retarget(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.select(cx);
        if self.picker.take().is_some() {
            cx.notify();
            return;
        }
        let Some(timeline) = self.state.read(cx).timeline() else {
            return;
        };
        let Some(instance) = timeline
            .boss_ability_instances
            .iter()
            .find(|i| i.id == self.instance_id)
        else {
            return;
        };
        let Some(ty) = timeline
            .boss_ability_types
            .iter()
            .find(|t| t.id == instance.type_id)
        else {
            return;
        };
        let targeting = targeting_for_boss(instance, ty);
        if targeting.max_count == 0 {
            return;
        }
        let props = self.picker_props(
            timeline.roster.to_vec(),
            targeting.selection,
            targeting.min_count,
            targeting.max_count,
            picker_excluded_slot_ids(ty, &timeline.roster),
            cx,
        );
        let exclude = self.retarget_bounds.clone();
        self.picker =
            Some(cx.new(|cx| TargetPicker::new(props, window, cx).exclude_press(exclude)));
        cx.notify();
    }
}
