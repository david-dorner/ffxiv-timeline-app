//! The anchored popover that picks a boss ability type to place.
//!
//! The parent (the boss lane) positions it; the picker owns its content and its dismissal:
//! a mouse press anywhere outside it calls `on_close` (Escape is handled by the lane). The
//! listener is a window-level capture-phase hook installed while the picker paints, so the
//! press still reaches whatever is underneath.

use std::rc::Rc;

use gpui::{
    canvas, div, point, prelude::*, px, App, BoxShadow, DispatchPhase, FontWeight, IntoElement,
    MouseDownEvent, RenderOnce, SharedString, Window,
};

use ffxiv_timeline_core::{domain::types::BossAbilityType, logic::number_format::to_locale_string};

use super::palette::picker;
use crate::ui::{
    buttons::ButtonKind,
    controls::{AppButton, ButtonLook},
    focus::{focus_ring_shadows, focus_ring_style},
    shared::{ValueCallback, WindowCallback},
    text::letter_spaced_upper,
    theme::{self, rgb_hex},
};

#[derive(IntoElement)]
pub struct BossPlacementPicker {
    pub types: Vec<BossAbilityType>,
    pub on_pick: ValueCallback<String>,
    pub on_close: WindowCallback,
}

impl BossPlacementPicker {
    pub fn new(
        types: Vec<BossAbilityType>,
        on_pick: impl Fn(String, &mut Window, &mut App) + 'static,
        on_close: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            types,
            on_pick: Rc::new(on_pick),
            on_close: Rc::new(on_close),
        }
    }
}

/// `"{base_damage} "` (only when positive) followed by `"{damage_type} · {target_pattern}"`
/// (also the marker title's second line).
fn meta(t: &BossAbilityType) -> String {
    let damage = if t.base_damage > 0.0 {
        format!("{} ", to_locale_string(t.base_damage))
    } else {
        String::new()
    };
    format!(
        "{damage}{} · {}{}",
        t.damage_type.as_str(),
        t.target_pattern.as_str(),
        if t.tank_buster.is_some() {
            " · tank buster"
        } else {
            ""
        }
    )
}

impl RenderOnce for BossPlacementPicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let on_close = self.on_close.clone();
        let header = div()
            .flex()
            .justify_between()
            .items_center()
            .text_size(theme::rem(0.72))
            .line_height(theme::line_height(0.0, 0.72))
            .text_color(rgb_hex(picker::HEADER_TEXT))
            .child(letter_spaced_upper(
                window,
                "Pick ability",
                0.04,
                0.72,
                FontWeight::NORMAL,
            ))
            .child(
                AppButton::new(
                    "boss-placement-picker-close",
                    ButtonLook::Kind(ButtonKind::CloseGlyphTiny),
                )
                .label("×")
                .on_click({
                    let on_close = self.on_close.clone();
                    move |_, window, cx| on_close(window, cx)
                }),
            );

        let body = if self.types.is_empty() {
            div()
                .py(theme::rem(0.5))
                .px(theme::rem(0.25))
                .text_size(theme::rem(0.75))
                .line_height(theme::line_height(0.0, 0.75))
                .italic()
                .text_color(rgb_hex(picker::MUTED_TEXT))
                .child("No abilities defined. Add one in the Boss Abilities panel.")
                .into_any_element()
        } else {
            let mut list = div()
                .id("boss-placement-picker-list")
                .flex()
                .flex_col()
                .gap(theme::rem(0.2))
                .max_h(px(280.0))
                .overflow_y_scroll();
            for t in &self.types {
                list = list.child(item(t, &self.on_pick, window, cx));
            }
            list.into_any_element()
        };

        // The picker's own box; the canvas child measures it and installs the dismiss hooks.
        div()
            .id("boss-placement-picker")
            .relative()
            .flex_none()
            .flex()
            .flex_col()
            .gap(theme::rem(0.4))
            .min_w(px(240.0))
            .max_w(px(320.0))
            .p(theme::rem(0.5))
            .rounded(px(theme::RADIUS_LG))
            .border_1()
            .border_color(rgb_hex(picker::BORDER))
            .bg(rgb_hex(picker::BG))
            .shadow(vec![BoxShadow {
                color: theme::shadow_a(0.55),
                offset: point(px(0.0), px(4.0)),
                blur_radius: px(16.0),
                spread_radius: px(0.0),
                inset: false,
            }])
            .text_color(rgb_hex(theme::TEXT))
            // The track's pointer area must not see presses meant for the picker.
            .block_mouse_except_scroll()
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let on_close_mouse = on_close.clone();
                        window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture && !bounds.contains(&ev.position) {
                                on_close_mouse(window, cx);
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(header)
            .child(body)
    }
}

/// A picker item: name over meta, a full-width button.
fn item(
    t: &BossAbilityType,
    on_pick: &ValueCallback<String>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let focus = window
        .use_keyed_state(
            SharedString::from(format!("boss-placement-picker-item-focus-{}", t.id)),
            cx,
            |_, cx| cx.focus_handle(),
        )
        .read(cx)
        .clone();
    let pick = {
        let on_pick = on_pick.clone();
        let id = t.id.clone();
        move |window: &mut Window, cx: &mut App| on_pick(id.clone(), window, cx)
    };
    let pick_key = pick.clone();
    div()
        .id(SharedString::from(format!(
            "boss-placement-picker-item-{}",
            t.id
        )))
        .track_focus(&focus.tab_stop(true))
        .w_full()
        .flex_none()
        .flex()
        .flex_col()
        .gap(theme::rem(0.1))
        .px(theme::rem(0.5))
        .py(theme::rem(0.35))
        .rounded(px(theme::RADIUS_SM))
        .border_1()
        .border_color(rgb_hex(picker::ITEM_BORDER))
        .bg(rgb_hex(picker::ITEM_BG))
        .text_color(rgb_hex(picker::ITEM_TEXT))
        .cursor_pointer()
        .hover(|s| {
            s.bg(rgb_hex(picker::ITEM_HOVER_BG))
                .border_color(rgb_hex(picker::ITEM_HOVER_BORDER))
        })
        .focus_visible(|s| focus_ring_style(s, focus_ring_shadows()))
        .on_click(move |_, window, cx| pick(window, cx))
        .on_key_down(move |ev, window, cx| {
            if matches!(ev.keystroke.key.as_str(), "enter" | "space") {
                pick_key(window, cx);
            }
        })
        .child(
            div()
                .text_size(theme::rem(0.8))
                .line_height(theme::line_height(0.0, 0.8))
                .font_weight(FontWeight::SEMIBOLD)
                .child(SharedString::from(t.name.clone())),
        )
        .child(
            div()
                .text_size(theme::rem(0.7))
                .line_height(theme::line_height(0.0, 0.7))
                .text_color(rgb_hex(picker::MUTED_TEXT))
                .child(SharedString::from(meta(t))),
        )
}
