//! A form-validation bubble (dark scheme), as shown for an empty required
//! input: a small grey box with an orange "!" badge and the message, centred under the
//! field with an arrow at its left end: `#3b3b3b` fill, 1px `#848484` border, 4px radius, 8px padding, 23px badge `#ed5d00`,
//! 14px white text, 8px gap to the field.

use gpui::{
    canvas, div, point, prelude::*, px, relative, App, BoxShadow, IntoElement, PathBuilder,
    SharedString,
};

use super::theme::{self, rgb_hex};

const FILL: theme::Token = theme::BUBBLE_BG;
const BORDER: theme::Token = theme::BUBBLE_BORDER;
const BADGE: theme::Token = theme::BUBBLE_BADGE;
const BADGE_MARK: theme::Token = theme::TEXT_ON_SOLID;
const ARROW_W: f32 = 16.0;
const ARROW_H: f32 = 8.0;
/// Distance of the arrow's centre from the bubble's left edge.
const ARROW_X: f32 = 17.0;

/// The bubble, placed under the field it belongs to: put it as a child of a `relative`
/// container that wraps only the field. It overlays what follows the field and takes no
/// layout space.
pub fn validation_bubble(message: impl Into<SharedString>) -> impl IntoElement {
    div()
        .absolute()
        .top(relative(1.0))
        .left_0()
        .w_full()
        .flex()
        .justify_center()
        .pt(px(ARROW_H))
        .child(
            div()
                .relative()
                .flex()
                .flex_none()
                .items_start()
                .gap(px(8.0))
                .p(px(8.0))
                .border_1()
                .border_color(rgb_hex(BORDER))
                .rounded(px(4.0))
                .bg(rgb_hex(FILL))
                .shadow(vec![BoxShadow {
                    color: theme::shadow_a(0.35),
                    offset: point(px(0.0), px(2.0)),
                    blur_radius: px(6.0),
                    spread_radius: px(0.0),
                    inset: false,
                }])
                .text_size(px(14.0))
                .line_height(theme::line_height(0.0, 14.0 / theme::REM))
                .text_color(rgb_hex(theme::TEXT_STRONG))
                .whitespace_nowrap()
                .child(arrow())
                .child(badge())
                .child(
                    div()
                        .h(px(26.0))
                        .flex()
                        .items_center()
                        .child(message.into()),
                ),
        )
}

/// The orange square with the white exclamation mark.
fn badge() -> impl IntoElement {
    div()
        .relative()
        .flex_none()
        .size(px(23.0))
        .rounded(px(2.0))
        .bg(rgb_hex(BADGE))
        .child(
            div()
                .absolute()
                .top(px(4.5))
                .left(px(9.0))
                .w(px(3.5))
                .h(px(8.0))
                .bg(rgb_hex(BADGE_MARK)),
        )
        .child(
            div()
                .absolute()
                .top(px(14.5))
                .left(px(9.0))
                .w(px(3.5))
                .h(px(3.0))
                .bg(rgb_hex(BADGE_MARK)),
        )
}

/// The upward triangle above the bubble's top edge (border colour, then the fill inset by 1px).
fn arrow() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |bounds, _, window, _: &mut App| {
            let cx = bounds.left() + px(ARROW_X - 1.0);
            let base = bounds.top() - px(1.0);
            let tip = base - px(ARROW_H);
            let mut draw = |inset: f32, colour: gpui::Hsla| {
                let mut path = PathBuilder::fill();
                let half = ARROW_W / 2.0 + 1.0 - inset;
                path.move_to(point(cx - px(half), base + px(1.0)));
                path.line_to(point(cx, tip + px(inset * 1.4)));
                path.line_to(point(cx + px(half), base + px(1.0)));
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, colour);
                }
            };
            draw(0.0, rgb_hex(BORDER));
            draw(1.0, rgb_hex(FILL));
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .size(px(0.0))
}
