//! Focus rings: the default ring style and plain outlines.
//!
//! Both are painted as an absolutely positioned, mouse-transparent overlay child, so
//! the parent must be `.relative()`. They sit on top of the parent's content.

use gpui::{div, point, prelude::*, px, BoxShadow, Div, Hsla, StyleRefinement};

use super::theme::{self, rgb_hex, Token};

/// The default keyboard focus ring on a dark-theme control: a 1px `#101010` line just
/// outside the border box plus a 2px `#eeeeee` band inside it (covering the 1px
/// border and 1px of padding). This is the outer colour, [`FOCUS_RING_INNER`] the
/// inner one.
pub const FOCUS_RING_OUTER: Token = theme::FOCUS_RING_OUTER;

/// The inner 2px band of the default focus ring (`rgb(238, 238, 238)`).
pub const FOCUS_RING_INNER: Token = theme::FOCUS_RING_INNER;

/// The same ring as box shadows, for elements that style keyboard focus through
/// `.focus_visible(|s| s.shadow(..))` (buttons): 1px dark outside + 2px light inside
/// (inset). Append them to the element's own shadows.
pub fn focus_ring_shadows() -> Vec<BoxShadow> {
    vec![
        BoxShadow {
            color: rgb_hex(FOCUS_RING_OUTER),
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(1.),
            inset: false,
        },
        BoxShadow {
            color: rgb_hex(FOCUS_RING_INNER),
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(2.),
            inset: true,
        },
    ]
}

/// Keyboard-focus style of an element with a border: the ring's light band covers the
/// border, so the border takes the band colour (a shadow is painted under the border),
/// and `shadows` supply the outer dark line and the band inside the border.
pub fn focus_ring_style(style: StyleRefinement, shadows: Vec<BoxShadow>) -> StyleRefinement {
    style
        .border_color(rgb_hex(FOCUS_RING_INNER))
        .shadow(shadows)
}

/// Overlay for the default focus ring of an element with the given border radius in
/// px (inputs and checkboxes; the ring sits directly on the border box).
pub fn focus_ring(radius: f32) -> Div {
    outline_inner(-1.0, 1.0, rgb_hex(FOCUS_RING_OUTER), radius + 1.0).child(outline_inner(
        0.0,
        2.0,
        rgb_hex(FOCUS_RING_INNER),
        radius,
    ))
}

/// Overlay for the default focus ring of a checkbox or radio button with the given border
/// radius in px (the parent has a 1px border): the ring sits off the box (1px offset), a
/// 2px `#eeeeee` band with a 1px `#101010` line around it.
pub fn control_focus_ring(radius: f32) -> Div {
    // The parent's 1px border: absolute children are placed from its padding box.
    div()
        .absolute()
        .top(px(-1.0))
        .left(px(-1.0))
        .right(px(-1.0))
        .bottom(px(-1.0))
        .child(offset_outline(2.0, rgb_hex(FOCUS_RING_INNER), 1.0, radius))
        .child(offset_outline(1.0, rgb_hex(FOCUS_RING_OUTER), 3.0, radius))
}

/// Overlay for the default focus ring of a text input whose parent has a 1px border:
/// a 1px `#101010` line just outside the border box and a 2px `#eeeeee` band that covers
/// the border and the first pixel inside it.
///
/// A div's own border is painted over its children, so the parent must also paint its
/// 1px border in [`FOCUS_RING_INNER`] while focused; this overlay supplies the other
/// light pixel and the dark line.
pub fn input_focus_ring(radius: f32) -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom_0()
        .rounded(px((radius - 1.0).max(0.0)))
        .border(px(1.0))
        .border_color(rgb_hex(FOCUS_RING_INNER))
        .child(
            div()
                .absolute()
                .top(px(-3.0))
                .left(px(-3.0))
                .right(px(-3.0))
                .bottom(px(-3.0))
                .rounded(px(radius + 1.0))
                .border(px(1.0))
                .border_color(rgb_hex(FOCUS_RING_OUTER)),
        )
}

/// A solid outline of `width` px in `color`, `offset` px away from an element with
/// border radius `radius` px. Negative offsets draw inside the border box
/// (an inner 1px outline is `offset_outline(1., color, -1., r)`).
pub fn offset_outline(width: f32, color: Hsla, offset: f32, radius: f32) -> Div {
    outline_inner(
        -(offset + width),
        width,
        color,
        (radius + offset + width).max(0.0),
    )
}

fn outline_inner(inset: f32, width: f32, color: Hsla, radius: f32) -> Div {
    div()
        .absolute()
        .top(px(inset))
        .left(px(inset))
        .right(px(inset))
        .bottom(px(inset))
        .rounded(px(radius))
        .border(px(width))
        .border_color(color)
}
