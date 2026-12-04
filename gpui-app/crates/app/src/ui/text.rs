//! Text effects GPUI 0.3.15 has no style property for.
//!
//! `TextStyle` (gpui-pre 0.3.15 `style.rs`) carries colour, font, size, line height,
//! weight, slant, background, underline, strikethrough, white-space, overflow,
//! alignment and line clamp. There is no letter-spacing / tracking field and no
//! text-shadow field anywhere in the text system (`text_system/*`, `elements/text.rs`,
//! the platform shapers), so both effects are emulated with layout:
//!
//! * [`letter_spaced`]: the line is shaped once with the real font (kerning kept), then
//!   every character is placed at its shaped x position plus `index * spacing`.
//!   Single line only (no wrapping); use it for the short uppercase captions
//!   (`0.04em` spacing).
//! * [`text_shadow`]: the same text painted again underneath, offset; a blur radius
//!   is approximated with four faint offset copies.

use gpui::{
    div, prelude::*, px, Div, Font, FontFeatures, FontStyle, FontWeight, Hsla, Pixels,
    SharedString, TextRun, Window,
};

use super::theme;

/// Segoe UI vertical metrics in em (hhea ascent / descent, line gap 0).
const ASCENT_EM: f32 = 2210.0 / 2048.0;
const DESCENT_EM: f32 = 514.0 / 2048.0;

/// The vertical shift (px, positive = down) that puts a single text line's baseline where
/// a layout with whole-pixel font metrics would put it.
///
/// Such a layout rounds the font ascent and descent to whole pixels and floors the half
/// leading, so with a fixed line height the glyphs sit slightly high in the line box
/// (`baseline = top + A + floor((L - A - D) / 2)`). GPUI centres the line with the
/// unrounded metrics (`baseline = top + (L - a - d) / 2 + a`) and also rounds `L`.
/// Both line boxes share their centre, so the shift is the difference of the baselines
/// measured from that centre. `line_height_px == 0.0` means the font's normal line height.
/// Apply it with [`nudge`]; it is `0` for the normal line height within a fraction of a
/// pixel.
pub fn baseline_nudge(font_px: f32, line_height_px: f32) -> f32 {
    let a = font_px * ASCENT_EM;
    let d = font_px * DESCENT_EM;
    let (ar, dr) = (a.round(), d.round());
    let line = if line_height_px == 0.0 {
        ar + dr
    } else {
        line_height_px
    };
    let chromium = ar + ((line - ar - dr) / 2.0).floor() - line / 2.0;
    let gpui = (a - d) / 2.0;
    chromium - gpui
}

/// Wraps a single text line in a box shifted by [`baseline_nudge`], so the glyphs land
/// where whole-pixel font metrics put them. `line_height` is the unitless multiple of the
/// font size (`0.0` = normal) and `font_rem` the element's font size, the same arguments
/// as [`theme::line_height`].
pub fn nudge(child: impl IntoElement, line_height: f32, font_rem: f32) -> Div {
    let font_px = font_rem * theme::REM;
    let line_px = if line_height == 0.0 {
        0.0
    } else {
        font_px * line_height
    };
    div()
        .relative()
        .flex_none()
        .top(px(baseline_nudge(font_px, line_px) - 0.5))
        .child(child)
}

/// Width of `text` shaped in `family` at `weight` and `font_size`.
pub fn shaped_width(
    window: &Window,
    text: &str,
    family: &'static str,
    weight: FontWeight,
    font_size: Pixels,
) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let run = TextRun {
        len: text.len(),
        font: Font {
            family: family.into(),
            features: FontFeatures::default(),
            fallbacks: None,
            weight,
            style: FontStyle::Normal,
        },
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(
        window
            .text_system()
            .shape_line(
                SharedString::from(text.to_string()),
                font_size,
                &[run],
                None,
            )
            .width(),
    )
}

/// One line of text with `em` ems of extra space after each character, in the page font
/// at `font_rem` rem and the given weight (it must match what the surrounding element
/// paints, so the shaped advances agree). Colour goes on the parent or on the returned `Div`.
///
/// Empty input yields an empty row; any Unicode scalar value is allowed (each `char`
/// is placed separately, so combining sequences are spaced individually; fine for the
/// ASCII captions this exists for).
pub fn letter_spaced(
    window: &Window,
    text: impl AsRef<str>,
    em: f32,
    font_rem: f32,
    weight: FontWeight,
) -> Div {
    let text = text.as_ref();
    let spacing = em * font_rem * theme::REM;
    let run = TextRun {
        len: text.len(),
        font: Font {
            family: theme::FONT_FAMILY.into(),
            features: FontFeatures::default(),
            fallbacks: None,
            weight,
            style: FontStyle::Normal,
        },
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = window.text_system().shape_line(
        SharedString::from(text.to_string()),
        theme::rem(font_rem),
        &[run],
        None,
    );
    let count = text.chars().count();
    let total = f32::from(shaped.width()) + spacing * count as f32;
    let mut root = div()
        .relative()
        .flex_none()
        .w(px(total))
        .whitespace_nowrap();
    for (i, (byte, ch)) in text.char_indices().enumerate() {
        let x = f32::from(shaped.x_for_index(byte)) + spacing * i as f32;
        root = root.child(
            div()
                .absolute()
                .top_0()
                .left(px(x))
                .child(SharedString::from(ch.to_string())),
        );
    }
    // An invisible in-flow copy gives the row its line height.
    root.child(
        div()
            .invisible()
            .whitespace_nowrap()
            .child(SharedString::from(text.to_string())),
    )
}

/// `letter_spaced` of the upper-cased text.
pub fn letter_spaced_upper(
    window: &Window,
    text: impl AsRef<str>,
    em: f32,
    font_rem: f32,
    weight: FontWeight,
) -> Div {
    letter_spaced(window, text.as_ref().to_uppercase(), em, font_rem, weight)
}

/// Single-line text with a shadow offset by `dx` / `dy` px, blurred by `blur` px, in `color`.
///
/// The returned element is as wide/high as the text alone (the shadow does not take
/// part in layout). `blur` 0 draws one copy; `blur` > 0 draws four copies
/// at +-blur/2 px with half the alpha each (a coarse approximation of a Gaussian
/// blur, good for 1-3px halos).
pub fn text_shadow(text: impl Into<SharedString>, dx: f32, dy: f32, blur: f32, color: Hsla) -> Div {
    let text: SharedString = text.into();
    let copy = |x: f32, y: f32, c: Hsla| {
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .whitespace_nowrap()
            .text_color(c)
            .child(text.clone())
    };
    let mut root = div().relative().flex_none().whitespace_nowrap();
    if blur > 0.0 {
        let r = blur / 2.0;
        let faint = color.opacity(color.a * 0.5);
        root = root
            .child(copy(dx + r, dy, faint))
            .child(copy(dx - r, dy, faint))
            .child(copy(dx, dy + r, faint))
            .child(copy(dx, dy - r, faint));
    } else {
        root = root.child(copy(dx, dy, color));
    }
    // The real text is in flow and paints on top.
    root.child(div().whitespace_nowrap().child(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nudge_table() {
        for (font, lh) in [
            (0.78, 1.1),
            (0.8, 1.2),
            (0.85, 1.0),
            (0.9, 1.0),
            (1.0, 1.0),
            (0.72, 0.0),
            (1.0, 0.0),
        ] {
            let px_font = font * theme::REM;
            println!(
                "{font}rem x{lh}: {:.3}",
                baseline_nudge(px_font, px_font * lh)
            );
        }
    }

    #[test]
    fn toolbar_label_sits_one_pixel_higher() {
        // 12.48px, line height 1.1: the whole-pixel-metrics baseline is about 1px above GPUI's.
        let n = baseline_nudge(12.48, 12.48 * 1.1);
        assert!((n + 1.03).abs() < 0.05, "{n}");
    }

    #[test]
    fn normal_line_height_is_a_no_op() {
        for font in [11.52, 12.48, 12.8, 14.4, 16.0] {
            assert!(baseline_nudge(font, 0.0).abs() < 0.3, "{font}");
        }
    }
}
