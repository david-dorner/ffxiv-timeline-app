//! The pinned label of a mit sub-lane: the icon and the name.
//!
//! Every single-charge sub-lane is exactly one sub-lane high whatever its name. A name
//! that does not fit the name column on one line is broken into two lines of compact
//! type (they fit the track from Timeline icon size 24 up); below that size, and for a
//! name that needs more than two lines, it stays on one line with an ellipsis (the
//! label's tooltip has the full name). A multi-charge lane is whole sub-lanes high and
//! keeps the normal type.

use std::collections::HashMap;

use gpui::{div, prelude::*, px, App, SharedString, Window};

use ffxiv_timeline_core::domain::types::MitigationType;

use super::palette::{CanvasPalette, LABEL_WIDTH};
use crate::ui::{shared::MitIcon, theme};

/// The name column's content width: `140 - 2 * 0.5rem padding - 1px border - 23px icon - 0.4rem gap`.
const NAME_WIDTH: f32 = LABEL_WIDTH - 16.0 - 1.0 - 23.0 - 6.4;
/// Compact type for a two-line name: a line is 13px, the two are 26px.
const COMPACT_FONT_PX: f32 = 12.0;
const COMPACT_LINE_PX: f32 = 13.0;
/// The smallest Timeline icon size whose track holds two compact lines.
const COMPACT_FROM_ICON_SIZE: f32 = 24.0;

/// A name as the label shows it.
#[derive(Clone)]
struct LabelName {
    text: SharedString,
    /// Two lines of compact type.
    compact: bool,
    /// One line that is cut with an ellipsis when it is too long.
    ellipsis: bool,
}

/// The name broken into lines at word boundaries to fit the name column width. gpui's own
/// wrapper sums unshaped glyph advances, which cannot tell "Bloodwhetting" (fits) from
/// "Divine Benison" (wraps) in a 93.6px column, so the lines are decided from the shaped width.
fn wrapped_name(window: &Window, name: &str, font_size: gpui::Pixels) -> (SharedString, usize) {
    let width = |text: &str| -> f32 {
        let mut style = window.text_style();
        style.font_size = font_size.into();
        let run = style.to_run(text.len());
        f32::from(
            window
                .text_system()
                .layout_line(text, font_size, &[run], None)
                .width,
        )
    };
    if width(name) <= NAME_WIDTH {
        return (name.to_string().into(), 1);
    }
    let mut lines: Vec<String> = Vec::new();
    for word in name.split(' ') {
        match lines.last_mut() {
            Some(line) if width(&format!("{line} {word}")) <= NAME_WIDTH => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    let count = lines.len();
    (lines.join("\n").into(), count)
}

/// Line breaks of a mit's name never change, so each name is shaped once per way of
/// setting it.
#[derive(Default)]
struct LabelNames(HashMap<(String, bool, bool), LabelName>);
impl gpui::Global for LabelNames {}

fn label_name(
    window: &Window,
    cx: &mut App,
    ty: &MitigationType,
    icon_size: f32,
    single_charge: bool,
) -> LabelName {
    let compact_allowed = single_charge && icon_size >= COMPACT_FROM_ICON_SIZE;
    let key = (ty.id.clone(), single_charge, compact_allowed);
    if let Some(name) = cx.default_global::<LabelNames>().0.get(&key) {
        return name.clone();
    }
    let name = shape_name(window, &ty.name, single_charge, compact_allowed);
    cx.default_global::<LabelNames>()
        .0
        .insert(key, name.clone());
    name
}

/// How `text` is set in the name column.
fn shape_name(
    window: &Window,
    text: &str,
    single_charge: bool,
    compact_allowed: bool,
) -> LabelName {
    let (lined, lines) = wrapped_name(window, text, theme::rem(0.9));
    if lines == 1 || !single_charge {
        return LabelName {
            text: lined,
            compact: false,
            ellipsis: false,
        };
    }
    let compact = if compact_allowed {
        let (lined, lines) = wrapped_name(window, text, px(COMPACT_FONT_PX));
        (lines <= 2).then_some(lined)
    } else {
        None
    };
    match compact {
        Some(lined) => LabelName {
            text: lined,
            compact: true,
            ellipsis: false,
        },
        None => LabelName {
            text: text.to_string().into(),
            compact: false,
            ellipsis: true,
        },
    }
}

/// The name column of a label: centred in the space the icon leaves.
fn name_column(name: LabelName) -> gpui::Div {
    let name_box = div().flex_1().min_w_0().text_center();
    let name_box = if name.compact {
        name_box
            .text_size(px(COMPACT_FONT_PX))
            .line_height(px(COMPACT_LINE_PX))
    } else if name.ellipsis {
        name_box
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .line_height(px(16.0))
    } else {
        // A line is 16.5625px for 14.4px text (a two-line name is 33.125px and its lane
        // 34.125px). gpui rounds a line to whole pixels (16.56 would
        // become 17 and grow the lane by a pixel), so the lines are 16px and the odd
        // 1.125px of a two-line name is bottom padding.
        name_box.line_height(px(16.0)).pb(px(1.125))
    };
    name_box.child(name.text)
}

/// The name of a single-charge row that is not a mit (a gauge), set like the name of a
/// mit sub-lane: centred, on two compact lines when it does not fit one.
pub(super) fn plain_name_column(window: &Window, text: &str, icon_size: f32) -> gpui::Div {
    name_column(shape_name(
        window,
        text,
        true,
        icon_size >= COMPACT_FROM_ICON_SIZE,
    ))
}

/// The sub-lane label content: the icon and the name.
pub(super) fn label_box(
    window: &Window,
    cx: &mut App,
    p: &CanvasPalette,
    ty: &'static MitigationType,
    key: &str,
    icon_size: f32,
) -> gpui::Div {
    let name = label_name(window, cx, ty, icon_size, ty.max_charges <= 1);
    let icon = div().flex_none().child(
        MitIcon::new(
            SharedString::from(format!("sub-lane-icon-{key}")),
            ty.name.clone(),
        )
        .size(px(23.0))
        .title(ty.name.clone()),
    );
    div()
        .w(px(LABEL_WIDTH))
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .justify_start()
        .gap(theme::rem(0.4))
        .px(theme::rem(0.5))
        .bg(p.label_bg)
        .border_r_1()
        .border_color(p.label_border)
        .text_size(theme::rem(0.9))
        .text_color(p.label_text)
        .child(icon)
        .child(name_column(name))
}
