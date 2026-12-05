//! The "+ Add placement" toggle and its inline
//! mini-form (timecode, optional targets, Save / cancel).

use std::rc::Rc;

use gpui::{div, prelude::*, px, Context, Entity, IntoElement, Render, Subscription, Window};

use ffxiv_timeline_core::{
    domain::{
        tank_buster::{picker_excluded_slot_ids, targeting_counts_for_type},
        types::PlayerSlot,
    },
    logic::boss_panel::{check_placement_time, targets_button_label},
    state::timeline_store::BossInstanceInput,
};

use super::{
    form_error,
    plain::{PlainEvent, PlainInput, PlainLook},
};
use crate::{
    app::state::AppState,
    ui::{
        buttons::ButtonKind,
        controls::{AppButton, ButtonLook},
        panels::target_picker::{TargetPicker, TargetPickerProps, POPOVER_PRIORITY},
        popover_fit::fit_popover,
        shared::observe_state,
        theme::{self, rgb_hex},
    },
};

pub struct AddPlacementForm {
    state: Entity<AppState>,
    type_id: String,
    /// The form fields exist only while it is open, so closing resets them.
    form: Option<Form>,
    _state_sub: Subscription,
}

struct Form {
    timecode: Entity<PlainInput>,
    target_ids: Vec<String>,
    picker: Option<Entity<TargetPicker>>,
    error: Option<String>,
    _sub: Subscription,
}

impl AddPlacementForm {
    pub fn new(type_id: String, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (state, sub) = observe_state(cx);
        Self {
            state,
            type_id,
            form: None,
            _state_sub: sub,
        }
    }

    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let timecode =
            cx.new(|cx| PlainInput::new(PlainLook::PlacementTimecode, "0:00", window, cx));
        let sub = cx.subscribe(&timecode, |this, _, ev: &PlainEvent, cx| {
            match ev {
                // Typing clears the error.
                PlainEvent::Changed => {
                    if let Some(form) = this.form.as_mut() {
                        if form.error.take().is_some() {
                            cx.notify();
                        }
                    }
                }
                PlainEvent::Enter => this.save(cx),
                PlainEvent::Escape => this.close(cx),
            }
        });
        // Focus the timecode field once the form is on screen.
        let handle = timecode.read(cx).focus_handle(cx);
        window.defer(cx, move |window, cx| window.focus(&handle, cx));
        self.form = Some(Form {
            timecode,
            target_ids: Vec::new(),
            picker: None,
            error: None,
            _sub: sub,
        });
        cx.notify();
    }

    /// Discards the form fields and closes the form.
    fn close(&mut self, cx: &mut Context<Self>) {
        if self.form.take().is_some() {
            cx.notify();
        }
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        let Some(timeline) = self.state.read(cx).timeline() else {
            return;
        };
        let text = form.timecode.read(cx).text(cx);
        let fight = timeline.metadata.fight_duration_sec;
        let time = match check_placement_time(&text, fight) {
            Ok(time) => time,
            Err(message) => {
                form.error = Some(message);
                cx.notify();
                return;
            }
        };
        let input = BossInstanceInput {
            type_id: self.type_id.clone(),
            effect_time: time,
            target_slot_ids: form.target_ids.clone(),
        };
        let result = self.state.update(cx, |s, cx| {
            s.edit(cx, |store, _| store.add_boss_ability_instance(input))
        });
        match result {
            Ok(_) => self.close(cx),
            Err(err) => {
                if let Some(form) = self.form.as_mut() {
                    form.error = Some(err.to_string());
                }
                cx.notify();
            }
        }
    }

    fn picker_props(
        &self,
        roster: Vec<PlayerSlot>,
        cx: &mut Context<Self>,
    ) -> Option<TargetPickerProps> {
        let form = self.form.as_ref()?;
        let timeline = self.state.read(cx).timeline()?;
        let ty = timeline
            .boss_ability_types
            .iter()
            .find(|t| t.id == self.type_id)?;
        let counts = targeting_counts_for_type(ty);
        let excluded = picker_excluded_slot_ids(ty, &roster);
        let this = cx.weak_entity();
        Some(TargetPickerProps {
            roster,
            selected_ids: form.target_ids.clone(),
            max_selections: counts.max_count,
            min_selections: Some(counts.min_count),
            excluded_slot_ids: excluded,
            on_change: {
                let this = this.clone();
                Rc::new(move |ids, _, cx| {
                    this.update(cx, |f, cx| {
                        if let Some(form) = f.form.as_mut() {
                            form.target_ids = ids;
                            cx.notify();
                        }
                    })
                    .ok();
                })
            },
            on_close: Rc::new(move |_, cx| {
                this.update(cx, |f, cx| {
                    if let Some(form) = f.form.as_mut() {
                        if form.picker.take().is_some() {
                            cx.notify();
                        }
                    }
                })
                .ok();
            }),
            dismiss_on_outside_click: true,
        })
    }

    /// Opens the target picker, or closes it when already open.
    fn toggle_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(timeline) = self.state.read(cx).timeline() else {
            return;
        };
        let already_open = self.form.as_ref().is_some_and(|f| f.picker.is_some());
        if already_open {
            if let Some(form) = self.form.as_mut() {
                form.picker = None;
            }
            cx.notify();
            return;
        }
        let Some(props) = self.picker_props(timeline.roster.to_vec(), cx) else {
            return;
        };
        let picker = cx.new(|cx| TargetPicker::new(props, window, cx));
        if let Some(form) = self.form.as_mut() {
            form.picker = Some(picker);
        }
        cx.notify();
    }
}

impl Render for AddPlacementForm {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(timeline) = self.state.read(cx).timeline() else {
            return div().into_any_element();
        };
        let Some(ty) = timeline
            .boss_ability_types
            .iter()
            .find(|t| t.id == self.type_id)
        else {
            return div().into_any_element();
        };
        let counts = targeting_counts_for_type(ty);
        let roster = timeline.roster.to_vec();

        if self.form.is_none() {
            return AppButton::new(
                "add-placement-toggle",
                ButtonLook::Kind(ButtonKind::AddPlacementToggle),
            )
            .label("+ Add placement")
            .on_click(cx.listener(|this, _, window, cx| this.open(window, cx)))
            .into_any_element();
        }

        // The open picker follows the selection and the pattern's counts.
        let picker_open = self.form.as_ref().is_some_and(|f| f.picker.is_some());
        if picker_open && counts.max_count > 0 {
            if let Some(props) = self.picker_props(roster, cx) {
                if let Some(picker) = self.form.as_ref().and_then(|f| f.picker.clone()) {
                    picker.update(cx, |p, cx| p.set_props(props, cx));
                }
            }
        }
        let Some(form) = self.form.as_ref() else {
            return div().into_any_element();
        };

        let targets = (counts.max_count > 0).then(|| {
            AppButton::new(
                "add-placement-targets",
                ButtonLook::Kind(ButtonKind::LinkButton),
            )
            .size_rem(1.0)
            .label(targets_button_label(form.target_ids.len()))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_picker(window, cx)))
        });
        let row = div()
            .flex()
            .items_center()
            .gap(theme::rem(0.4))
            .child(div().flex_1().min_w_0().child(form.timecode.clone()))
            .children(targets);
        let error = form.error.clone().map(form_error);
        let actions = div()
            .flex()
            .justify_end()
            .items_center()
            .gap(theme::rem(0.75))
            .child(
                AppButton::new(
                    "add-placement-cancel",
                    ButtonLook::Kind(ButtonKind::LinkButton),
                )
                .size_rem(1.0)
                .label("cancel")
                .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
            )
            .child(
                AppButton::new(
                    "add-placement-save",
                    ButtonLook::Kind(ButtonKind::AddPlacementOk),
                )
                .label("Save")
                .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
            );
        let popover = (counts.max_count > 0)
            .then(|| form.picker.clone())
            .flatten()
            .map(|picker| {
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
            .relative()
            .flex()
            .flex_col()
            .gap(theme::rem(0.3))
            .p(theme::rem(0.4))
            .rounded(px(theme::RADIUS_SM))
            .border_1()
            .border_color(rgb_hex(theme::BORDER_SUBTLE))
            .bg(rgb_hex(theme::BG_APP))
            .child(row)
            .children(error)
            .child(actions)
            .children(popover)
            .into_any_element()
    }
}
