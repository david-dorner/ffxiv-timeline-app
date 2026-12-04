//! The plain controlled text input of the settings modals.
//!
//! `AddPhaseModal`, `JobDefaultsModal` and `AbilityColorsModal` keep the typed text in their
//! own state and mark invalid input live: the text stays as typed, nothing is committed or
//! reverted on blur. That is the opposite of [`crate::ui::fields::DraftField`], so this
//! module only draws the frame (fill, border, focus ring) around the kit [`InputState`] and
//! leaves the state to the modal.

use gpui::{
    div, prelude::*, px, App, ElementId, Entity, Focusable as _, Hsla, SharedString, Stateful,
    Window,
};
use gpui_component::input::{Input, InputState};

use crate::ui::{
    focus,
    theme::{self, rgb_hex},
};

/// Padding and font of one input class, in rem.
#[derive(Clone, Copy, Debug)]
pub struct InputLook {
    pub pad_x: f32,
    pub pad_y: f32,
    pub font: f32,
}

/// The Add Phase modal's inputs: padding `0.4rem 0.55rem`, font 0.9rem.
pub const ADD_PHASE_INPUT: InputLook = InputLook {
    pad_x: 0.55,
    pad_y: 0.4,
    font: 0.9,
};

/// The Job Defaults modal's inputs: padding `0.3rem 0.45rem`, font 0.85rem.
pub const JOB_DEFAULTS_INPUT: InputLook = InputLook {
    pad_x: 0.45,
    pad_y: 0.3,
    font: 0.85,
};

/// The framed input. The returned element is a block that stretches in its flex parent;
/// callers add width rules and key handlers (Escape is not handled here).
pub fn plain_input(
    id: impl Into<ElementId>,
    state: &Entity<InputState>,
    look: InputLook,
    invalid: bool,
    window: &Window,
    cx: &App,
) -> Stateful<gpui::Div> {
    let focused = state.focus_handle(cx).is_focused(window);
    let (border, text): (Hsla, Hsla) = if invalid {
        (rgb_hex(theme::DANGER_BORDER), rgb_hex(theme::DANGER_TEXT))
    } else {
        (rgb_hex(theme::BORDER_FIELD), rgb_hex(theme::TEXT))
    };
    div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .rounded(px(theme::RADIUS_SM))
        .border_1()
        .border_color(if focused {
            rgb_hex(focus::CHROMIUM_RING_INNER)
        } else {
            border
        })
        .bg(rgb_hex(theme::BG_APP))
        .px(theme::rem(look.pad_x))
        .py(theme::rem(look.pad_y))
        .h(px(2.0
            + 2.0 * f32::from(theme::rem(look.pad_y))
            + f32::from(theme::line_normal(look.font * theme::REM))))
        .child(
            Input::new(state)
                .appearance(false)
                .text_color(text)
                .text_size(theme::rem(look.font))
                .line_height(theme::line_height(0.0, look.font))
                .p_0()
                .h_auto(),
        )
        .when(focused, |d| {
            d.child(focus::chromium_input_ring(theme::RADIUS_SM))
        })
}

/// Builds the kit state with its placeholder and initial text.
pub fn input_state(
    value: impl Into<SharedString>,
    placeholder: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<InputState> {
    let value = value.into();
    let placeholder = placeholder.into();
    cx.new(|cx| {
        InputState::new(window, cx)
            .default_value(value)
            .placeholder(placeholder)
    })
}
