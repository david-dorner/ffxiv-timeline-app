//! The Keyboard Shortcuts and About modals.
//!
//! Entry: `cx.new(|cx| HelpModal::new(page, window, cx))`; the host passes
//! [`HelpPage::Shortcuts`] for `ModalKind::HelpShortcuts` and [`HelpPage::About`] for
//! `ModalKind::HelpAbout`. Close with `AppState::close_modal`.
//!
//! Only a press on the backdrop and the Close button dismiss: these two modals have no
//! Escape handler.

use ffxiv_timeline_core::domain::types::TIMELINE_SCHEMA_VERSION;
use gpui::{div, prelude::*, relative, Context, IntoElement, Render, SharedString, Window};

use crate::{
    app::state::AppState,
    ui::{
        buttons::ButtonKind,
        controls::{AppButton, ButtonLook},
        modal::{form_actions, Modal},
        theme::{self, rgb_hex},
    },
};

/// The page a help modal shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpPage {
    Shortcuts,
    About,
}

pub struct HelpModal {
    page: HelpPage,
}

impl HelpModal {
    pub fn new(page: HelpPage, _window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self { page }
    }
}

fn close(cx: &mut gpui::App) {
    AppState::get(cx).update(cx, |s, cx| s.close_modal(cx));
}

/// One shortcut row: a key cap and its description.
fn shortcut_row(key: &'static str, description: &'static str) -> impl IntoElement {
    div()
        .flex()
        .gap(theme::rem(1.0))
        .child(
            div()
                .flex_none()
                .self_start()
                .whitespace_nowrap()
                .font_family(theme::FONT_MONO)
                .text_size(theme::rem(0.8))
                .line_height(theme::line_height(theme::LINE_MONO, 0.8))
                .text_color(rgb_hex(theme::TEXT_MENU_HOVER))
                .bg(rgb_hex(theme::BG_APP))
                .border_1()
                .border_color(rgb_hex(theme::BORDER))
                .rounded(gpui::px(theme::RADIUS_SM))
                .px(theme::rem(0.4))
                .py(theme::rem(0.1))
                .child(key),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .self_center()
                .text_size(theme::rem(0.85))
                .line_height(theme::line_height(0.0, 0.85))
                .text_color(rgb_hex(theme::TEXT_LABEL))
                .child(description),
        )
}

/// The About body: 0.85rem, line height 1.5, paragraphs 0.5rem apart.
fn about_body() -> impl IntoElement {
    let paragraph = |text: SharedString| div().child(text);
    div()
        .flex()
        .flex_col()
        .gap(theme::rem(0.5))
        .text_size(theme::rem(0.85))
        .line_height(relative(1.5))
        .text_color(rgb_hex(theme::TEXT_LABEL))
        .child(paragraph(
            "A raid timeline planner for Final Fantasy XIV.".into(),
        ))
        .child(paragraph(
            format!("Schema version v{TIMELINE_SCHEMA_VERSION}.").into(),
        ))
}

impl Render for HelpModal {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let (title, body) = match self.page {
            HelpPage::Shortcuts => (
                "Keyboard Shortcuts",
                shortcut_row(
                    "Ctrl / Alt + wheel",
                    "Zoom the timeline in and out, centered on the cursor.",
                )
                .into_any_element(),
            ),
            HelpPage::About => ("FFXIV Timeline Reborn", about_body().into_any_element()),
        };
        Modal::new("help", 520.0)
            .title_plain(title, 1.1)
            .escape_closes(false)
            .on_close(|_, cx| close(cx))
            .child(body)
            .child(form_actions(
                0.5,
                [
                    AppButton::new("help-close", ButtonLook::Kind(ButtonKind::HelpPrimary))
                        .label("Close")
                        .on_click(|_, _, cx| close(cx))
                        .into_any_element(),
                ],
            ))
    }
}
