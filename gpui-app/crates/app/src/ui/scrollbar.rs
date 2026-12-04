//! Classic (non-overlay) dark scrollbars: a 15px `#2c2c2c` track along the right / bottom
//! edge, a 15px arrow button at each end (a `#9f9f9f` triangle, 9px wide and 7px tall), a
//! rounded thumb between the buttons, and a plain 15px corner where both bars show.
//!
//! The thumb, its dragging and the track clicks are the kit's [`Scrollbar`], laid over the
//! stretch between the two arrow buttons. The kit sizes the thumb from that stretch, so the
//! content height it is given is reduced by the buttons to keep the thumb's travel exact:
//! the thumb reaches the end exactly at the maximum offset. Its length is within 3% of
//! the exact proportion (`viewport / content` of the full box rather than of the stretch).
//!
//! The arrow buttons scroll by one 40px step per press (holding does not repeat) and
//! have no hover tint.
//!
//! The caller reserves the 15px gutters itself (the scroll viewport is smaller than the
//! box by one bar per visible axis) and puts this overlay over the whole scroll box.

use gpui::{
    canvas, div, point, prelude::*, px, size, App, Hsla, IntoElement, MouseButton, PathBuilder,
    Pixels, ScrollHandle,
};
use gpui_component::scroll::{Scrollbar, ScrollbarAxis};

use super::theme::{rgb_hex, SCROLLBAR_THUMB, SCROLLBAR_TRACK, SCROLLBAR_WIDTH};

/// Distance one arrow press scrolls.
const STEP: f32 = 40.0;
/// Triangle base and height, and where the base / apex sit inside the 15px button.
const BASE: f32 = 9.0;
const NEAR: f32 = 4.0;
const FAR: f32 = 11.0;

#[derive(Clone, Copy)]
enum Arrow {
    Up,
    Down,
    Left,
    Right,
}

/// The overlay for a scroll box: `vertical` / `horizontal` say which bars show (the caller
/// has already reserved their gutters). `id` must be unique per scroll box.
pub fn classic_scrollbars(
    id: &'static str,
    handle: &ScrollHandle,
    vertical: bool,
    horizontal: bool,
) -> impl IntoElement {
    let bar = SCROLLBAR_WIDTH;
    let viewport = handle.bounds().size;
    let max = handle.max_offset();
    // The kit's viewport is the stretch between the arrows; the content grows by the same
    // overflow the real viewport has.
    let content = size(
        px((f32::from(viewport.width) - 2.0 * bar).max(0.0) + f32::from(max.x)),
        px((f32::from(viewport.height) - 2.0 * bar).max(0.0) + f32::from(max.y)),
    );
    div()
        .absolute()
        .inset_0()
        .when(vertical, |d| {
            d.child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .bottom(px(if horizontal { bar } else { 0.0 }))
                    .w(px(bar))
                    .flex()
                    .flex_col()
                    .bg(rgb_hex(SCROLLBAR_TRACK))
                    .child(arrow_button(id, Arrow::Up, handle))
                    .child(
                        div().relative().flex_1().min_h_0().child(
                            div().absolute().inset_0().child(
                                Scrollbar::vertical(handle)
                                    .id(id)
                                    .axis(ScrollbarAxis::Vertical)
                                    .scroll_size(content)
                                    .viewport_from_layout(),
                            ),
                        ),
                    )
                    .child(arrow_button(id, Arrow::Down, handle)),
            )
        })
        .when(horizontal, |d| {
            d.child(
                div()
                    .absolute()
                    .left_0()
                    .bottom_0()
                    .right(px(if vertical { bar } else { 0.0 }))
                    .h(px(bar))
                    .flex()
                    .bg(rgb_hex(SCROLLBAR_TRACK))
                    .child(arrow_button(id, Arrow::Left, handle))
                    .child(
                        div().relative().flex_1().min_w_0().child(
                            div().absolute().inset_0().child(
                                Scrollbar::horizontal(handle)
                                    .id(gpui::SharedString::from(format!("{id}-h")))
                                    .axis(ScrollbarAxis::Horizontal)
                                    .scroll_size(content)
                                    .viewport_from_layout(),
                            ),
                        ),
                    )
                    .child(arrow_button(id, Arrow::Right, handle)),
            )
        })
        .when(vertical && horizontal, |d| {
            d.child(
                div()
                    .absolute()
                    .right_0()
                    .bottom_0()
                    .size(px(bar))
                    .bg(rgb_hex(SCROLLBAR_TRACK))
                    .block_mouse_except_scroll(),
            )
        })
}

/// One 15px end button: the triangle, and a press that scrolls one step.
fn arrow_button(id: &'static str, arrow: Arrow, handle: &ScrollHandle) -> impl IntoElement {
    let handle = handle.clone();
    div()
        .id(gpui::SharedString::from(format!(
            "{id}-{}",
            match arrow {
                Arrow::Up => "up",
                Arrow::Down => "down",
                Arrow::Left => "left",
                Arrow::Right => "right",
            }
        )))
        .relative()
        .flex_none()
        .size(px(SCROLLBAR_WIDTH))
        .bg(rgb_hex(SCROLLBAR_TRACK))
        .block_mouse_except_scroll()
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            step(&handle, arrow);
            cx.stop_propagation();
        })
        .child(glyph(arrow))
}

/// Moves the scroll offset one step towards the arrow, within `[-max, 0]`.
fn step(handle: &ScrollHandle, arrow: Arrow) {
    let max = handle.max_offset();
    let at = handle.offset();
    let towards = |current: Pixels, max: Pixels, sign: f32| {
        px((f32::from(current) + sign * STEP).clamp(-f32::from(max).max(0.0), 0.0))
    };
    let next = match arrow {
        Arrow::Up => point(at.x, towards(at.y, max.y, 1.0)),
        Arrow::Down => point(at.x, towards(at.y, max.y, -1.0)),
        Arrow::Left => point(towards(at.x, max.x, 1.0), at.y),
        Arrow::Right => point(towards(at.x, max.x, -1.0), at.y),
    };
    handle.set_offset(next);
}

/// The triangle, filled with the thumb's colour.
fn glyph(arrow: Arrow) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _: &mut App| {
            let (cx, cy) = (
                f32::from(bounds.left()) + SCROLLBAR_WIDTH / 2.0,
                f32::from(bounds.top()) + SCROLLBAR_WIDTH / 2.0,
            );
            let (left, top) = (f32::from(bounds.left()), f32::from(bounds.top()));
            let half = BASE / 2.0;
            // (base corner 1, base corner 2, apex)
            let (a, b, tip) = match arrow {
                Arrow::Up => (
                    (cx - half, top + FAR + 1.0),
                    (cx + half, top + FAR + 1.0),
                    (cx, top + NEAR + 1.2),
                ),
                Arrow::Down => (
                    (cx - half, top + NEAR),
                    (cx + half, top + NEAR),
                    (cx, top + FAR),
                ),
                Arrow::Left => (
                    (left + FAR + 1.0, cy - half),
                    (left + FAR + 1.0, cy + half),
                    (left + NEAR + 1.2, cy),
                ),
                Arrow::Right => (
                    (left + NEAR, cy - half),
                    (left + NEAR, cy + half),
                    (left + FAR, cy),
                ),
            };
            let mut path = PathBuilder::fill();
            path.move_to(point(px(a.0), px(a.1)));
            path.line_to(point(px(b.0), px(b.1)));
            path.line_to(point(px(tip.0), px(tip.1)));
            path.close();
            if let Ok(path) = path.build() {
                let colour: Hsla = rgb_hex(SCROLLBAR_THUMB);
                window.paint_path(path, colour);
            }
        },
    )
    .absolute()
    .size_full()
}
