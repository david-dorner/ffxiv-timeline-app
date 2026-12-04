//! The Add Phase modal (start time + name).
//!
//! Entry: `cx.new(|cx| AddPhaseModal::new(window, cx))`. The modal host (`app/root.rs`)
//! creates the view when the modal opens and drops it when `AppState::close_modal` runs,
//! so the drafts start fresh on every open.
//!
//! Escape closes only while one of the two inputs has focus, so the shell's own Escape
//! handling is switched off.

use ffxiv_timeline_core::{
    domain::types::MAX_NAME_LEN,
    logic::timeline_constants::{parse_timecode, seconds_to_timecode},
    state::timeline_store::PhaseInput,
    util::js_trim,
};
use gpui::{
    div, prelude::*, Context, Entity, Focusable as _, IntoElement, KeyDownEvent, Render,
    Subscription, Window,
};
use gpui_component::input::{InputEvent, InputState};

use super::form_input::{input_state, plain_input, ADD_PHASE_INPUT};
use crate::{
    app::state::AppState,
    ui::{
        buttons::ButtonClass,
        controls::{ButtonLook, CssButton},
        fields::limit_length,
        modal::{form_actions, modal_field, Modal},
        theme::{self, rgb_hex},
    },
};

pub struct AddPhaseModal {
    start: Entity<InputState>,
    name: Entity<InputState>,
    default_name: String,
    error: Option<String>,
    focused_start: bool,
    _subs: Vec<Subscription>,
}

/// Validates the start draft: the start time in seconds, or the message the modal shows.
fn check_start(draft: &str, fight_duration_sec: f64) -> Result<f64, String> {
    let Some(start) = parse_timecode(draft) else {
        return Err("Enter a time like 1:30 or 90.".to_string());
    };
    if start <= 0.0 || start >= fight_duration_sec {
        return Err(format!(
            "Start time must be between 0:01 and {}.",
            seconds_to_timecode(fight_duration_sec - 1.0)
        ));
    }
    Ok(start)
}

/// The default name, `Phase {max(count + 1, 2)}`: the first add creates two phases (implicit
/// P1 + the user's), so the default starts at "Phase 2".
fn default_phase_name(phase_count: usize) -> String {
    format!("Phase {}", (phase_count + 1).max(2))
}

fn close(cx: &mut gpui::App) {
    AppState::get(cx).update(cx, |s, cx| s.close_modal(cx));
}

impl AddPhaseModal {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let phase_count = AppState::get(cx)
            .read(cx)
            .timeline()
            .map_or(0, |t| t.phases.len());
        let default_name = default_phase_name(phase_count);
        let start = input_state("", "1:30", window, cx);
        let name = input_state(default_name.clone(), "", window, cx);
        limit_length(&name, MAX_NAME_LEN, cx);
        let subs = vec![
            cx.subscribe_in(&start, window, |this, _, event, window, cx| match event {
                InputEvent::Change => {
                    if this.error.take().is_some() {
                        cx.notify();
                    }
                }
                InputEvent::PressEnter { .. } => this.confirm_if_valid(window, cx),
                _ => {}
            }),
            cx.subscribe_in(&name, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.confirm_if_valid(window, cx);
                }
            }),
        ];
        Self {
            start,
            name,
            default_name,
            error: None,
            focused_start: false,
            _subs: subs,
        }
    }

    fn fight_duration(cx: &gpui::App) -> f64 {
        AppState::get(cx)
            .read(cx)
            .timeline()
            .map_or(0.0, |t| t.metadata.fight_duration_sec)
    }

    fn is_valid_start(&self, cx: &gpui::App) -> bool {
        check_start(&self.start.read(cx).value(), Self::fight_duration(cx)).is_ok()
    }

    fn confirm_if_valid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_valid_start(cx) {
            self.confirm(window, cx);
        }
    }

    fn confirm(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let start = match check_start(&self.start.read(cx).value(), Self::fight_duration(cx)) {
            Ok(start) => start,
            Err(message) => {
                self.error = Some(message);
                cx.notify();
                return;
            }
        };
        let name_draft = self.name.read(cx).value();
        let trimmed = js_trim(&name_draft);
        let name = if trimmed.is_empty() {
            self.default_name.clone()
        } else {
            trimmed.to_string()
        };
        let result = AppState::get(cx).update(cx, |s, cx| {
            s.edit(cx, |store, _| {
                store.add_phase(PhaseInput {
                    start_time: start,
                    name,
                })
            })
        });
        match result {
            Ok(()) => close(cx),
            Err(err) => {
                self.error = Some(err.to_string());
                cx.notify();
            }
        }
    }
}

impl Render for AddPhaseModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.focused_start {
            self.focused_start = true;
            let handle = self.start.focus_handle(cx);
            window.defer(cx, move |window, cx| window.focus(&handle, cx));
        }

        let valid = self.is_valid_start(cx);
        let start_draft = self.start.read(cx).value();
        let start_invalid = !start_draft.is_empty() && !valid;

        let escape = |_: &mut Self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>| {
            if ev.keystroke.key == "escape" {
                close(cx);
                cx.stop_propagation();
            }
        };

        let start_input = plain_input(
            "add-phase-start",
            &self.start,
            ADD_PHASE_INPUT,
            start_invalid,
            window,
            cx,
        )
        .on_key_down(cx.listener(escape));
        let name_input = plain_input(
            "add-phase-name",
            &self.name,
            ADD_PHASE_INPUT,
            false,
            window,
            cx,
        )
        .on_key_down(cx.listener(escape));

        Modal::new("add-phase", 400.0)
            .title("Add Phase")
            .escape_closes(false)
            .on_close(|_, cx| close(cx))
            .child(modal_field("Start time", start_input))
            .child(modal_field("Name", name_input))
            .children(self.error.clone().map(|message| {
                div()
                    .flex_none()
                    .text_size(theme::rem(0.75))
                    .line_height(theme::line_height(0.0, 0.75))
                    .text_color(rgb_hex(theme::DANGER_TEXT))
                    .child(message)
            }))
            .child(form_actions(
                0.75,
                [
                    CssButton::new(
                        "add-phase-cancel",
                        ButtonLook::Class(ButtonClass::LinkButton),
                    )
                    .label("Cancel")
                    .on_click(|_, _, cx| close(cx))
                    .into_any_element(),
                    CssButton::new(
                        "add-phase-confirm",
                        ButtonLook::Class(ButtonClass::FormPrimary),
                    )
                    .label("Add Phase")
                    .disabled(!valid)
                    .on_click(cx.listener(|this, _, window, cx| this.confirm(window, cx)))
                    .into_any_element(),
                ],
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_must_parse_and_sit_strictly_inside_the_fight() {
        assert_eq!(check_start("1:30", 600.0), Ok(90.0));
        assert_eq!(check_start("90", 600.0), Ok(90.0));
        assert_eq!(
            check_start("abc", 600.0),
            Err("Enter a time like 1:30 or 90.".to_string())
        );
        let range = Err("Start time must be between 0:01 and 9:59.".to_string());
        assert_eq!(check_start("0", 600.0), range);
        assert_eq!(check_start("10:00", 600.0), range);
        assert!(check_start("", 600.0).is_err());
    }

    #[test]
    fn default_name_starts_at_phase_two() {
        assert_eq!(default_phase_name(0), "Phase 2");
        assert_eq!(default_phase_name(1), "Phase 2");
        assert_eq!(default_phase_name(2), "Phase 3");
        assert_eq!(default_phase_name(5), "Phase 6");
    }
}
