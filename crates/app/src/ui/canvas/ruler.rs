//! The two pinned time axes of the canvas ("Phase Time" when 2+ Phases exist,
//! then "Total Time").
//!
//! The rows stay pinned at the top of the scroll viewport: an in-flow spacer reserves their
//! height and the rows are a [`sticky_layer`] pinned at the top. Their label (and, in the
//! Top / Bottom chip layouts, the empty "phantom" gutter) are a second layer pinned on both
//! axes, like the lane labels.
//!
//! Entry: `Ruler::new()` (RenderOnce); reads the [`CanvasFrame`] and the Phases.

use gpui::{
    div, prelude::*, px, AnyElement, App, FontWeight, IntoElement, ParentElement, RenderOnce,
    SharedString, Window,
};

use ffxiv_timeline_core::logic::ruler::{
    phase_relative_segments, show_phase_relative_row, Tick, ABSOLUTE_ROW_LABEL, PHASE_ROW_LABEL,
};

use super::{
    frame::{sticky_layer, CanvasFrame, Sticky},
    palette::{z, CanvasPalette, GUTTER_WIDTH, LABEL_WIDTH, RULER_ROW_HEIGHT},
};
use crate::{
    app::state::AppState,
    ui::theme::{self},
};

#[derive(IntoElement)]
pub struct Ruler {
    _private: (),
}

impl Ruler {
    pub fn new() -> Self {
        Self { _private: () }
    }
}

impl Default for Ruler {
    fn default() -> Self {
        Self::new()
    }
}

/// Height of the ruler block for a Phase count (what the boss lane's y offset adds up).
pub fn ruler_height(phase_count: usize) -> f32 {
    let rows = if show_phase_relative_row(phase_count) {
        2.0
    } else {
        1.0
    };
    rows * RULER_ROW_HEIGHT
}

impl RenderOnce for Ruler {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let _perf = crate::ui::perf::scope("Ruler");
        let frame = CanvasFrame::get(cx);
        let phases = AppState::get(cx)
            .read(cx)
            .timeline()
            .map(|t| t.phases.clone())
            .unwrap_or_default();
        let phase_row = show_phase_relative_row(phases.len());
        let total = ruler_height(phases.len());
        let p = frame.palette;

        // The rows (backgrounds + tracks) scroll sideways with the content and stay pinned at
        // the top; the labels (and phantom gutters) are pinned on both axes.
        let mut rows = div()
            .absolute()
            .left_0()
            .top_0()
            .w(px(frame.content_width))
            .h(px(total))
            .flex()
            .flex_col();
        let mut labels = div().absolute().left_0().top_0().w_full().h(px(total));
        let mut top = 0.0;
        if phase_row {
            let segments = phase_relative_segments(
                &phases,
                frame.lane_duration_sec,
                frame.start_sec,
                frame.px_per_sec,
            );
            let vis = frame.visible();
            let mut track = div()
                .absolute()
                .left(px(frame.label_region_px))
                .top_0()
                .w(px(frame.width()))
                .h_full()
                .overflow_hidden()
                .bg(p.ruler_track_bg)
                .border_b_1()
                .border_color(p.ruler_track_border);
            for seg in segments {
                let left = seg.left_px as f32;
                let right = left + seg.width_px as f32;
                if right < vis.start || left > vis.end {
                    continue;
                }
                let mut s = div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(left))
                    .w(px(seg.width_px as f32));
                for t in seg.ticks {
                    if !frame.is_visible(left + t.left_px as f32, 0.0) {
                        continue;
                    }
                    s = s.child(tick(&t, &p));
                }
                track = track.child(s);
            }
            // The phase row: opaque fill, dashed bottom border (the light appearance also
            // shows a pointer cursor on it).
            let row = ruler_row(&frame, "ruler-phase-row", track)
                .bg(p.ruler_label_bg)
                .border_dashed()
                .when(p.light, |d| d.cursor_pointer());
            rows = rows.child(row);
            labels = labels.child(row_labels(&frame, PHASE_ROW_LABEL, top));
            top += RULER_ROW_HEIGHT;
        }
        let mut track = div()
            .absolute()
            .left(px(frame.label_region_px))
            .top_0()
            .w(px(frame.width()))
            .h_full()
            .bg(p.ruler_track_bg)
            .border_b_1()
            .border_color(p.ruler_track_border);
        for t in absolute_ticks_visible(&frame) {
            track = track.child(tick(&t, &p));
        }
        rows = rows.child(ruler_row(&frame, "ruler-total-row", track));
        labels = labels.child(row_labels(&frame, ABSOLUTE_ROW_LABEL, top));

        // In-flow spacer + the pinned layers (labels paint above the rows).
        div()
            .relative()
            .flex_none()
            .w_full()
            .h(px(total))
            .child(sticky_layer(z::GUTTER_RULER, Sticky::Y, rows))
            .child(sticky_layer(z::GUTTER_RULER, Sticky::XY, labels))
    }
}

fn absolute_ticks_visible(frame: &CanvasFrame) -> Vec<Tick> {
    ffxiv_timeline_core::logic::ruler::absolute_ticks(
        frame.px_per_sec,
        frame.lane_duration_sec,
        frame.start_sec,
    )
    .into_iter()
    .filter(|t| frame.is_visible(t.left_px as f32, 0.0))
    .collect()
}

/// A ruler row: 28px high including a 1px bottom border; the track is
/// passed in (the labels live in their own pinned layer, see [`row_labels`]).
fn ruler_row(frame: &CanvasFrame, id: &'static str, track: gpui::Div) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .relative()
        .flex_none()
        .w_full()
        .h(px(RULER_ROW_HEIGHT))
        .border_b_1()
        .border_color(frame.palette.row_border)
        .child(track)
}

/// The sticky left part of a ruler row: the empty phantom job gutter (Top / Bottom chip
/// layouts, transparent right border) and the 140px label with centred text, at the row's
/// `top`.
fn row_labels(frame: &CanvasFrame, text: &'static str, top: f32) -> AnyElement {
    let p = frame.palette;
    // The label is the row's content box: 27px, above the row's 1px bottom border.
    let height = RULER_ROW_HEIGHT - 1.0;
    div()
        .absolute()
        .top(px(top))
        .left_0()
        .h(px(height))
        .w(px(frame.label_region_px))
        .flex()
        .when(frame.separated, |d| {
            d.child(
                div()
                    .flex_none()
                    .w(px(GUTTER_WIDTH))
                    .h_full()
                    .bg(p.phantom_ruler_bg),
            )
        })
        .child(
            div()
                .flex_none()
                .w(px(LABEL_WIDTH))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .px(theme::rem(0.5))
                .bg(p.ruler_label_bg)
                .border_r_1()
                .border_color(p.label_border)
                .text_color(p.label_text)
                .text_size(theme::rem(0.78))
                .line_height(theme::line_height(0.0, 0.78))
                .whitespace_nowrap()
                .child(SharedString::from(text)),
        )
        .into_any_element()
}

/// A tick line, with its label when it has one.
fn tick(t: &Tick, p: &CanvasPalette) -> gpui::Div {
    let mut el = div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(t.left_px as f32))
        .w(px(1.0))
        .bg(if t.labeled { p.tick_labeled } else { p.tick });
    if let Some(label) = &t.label {
        let mut text = div()
            .absolute()
            .bottom(px(4.0))
            .whitespace_nowrap()
            .text_size(theme::rem(0.7))
            .line_height(theme::line_height(0.0, 0.7))
            .font_weight(FontWeight::BOLD)
            .text_color(p.tick_label)
            .child(SharedString::from(label.clone()));
        // The end tick's label hangs to the left of the tick, 4px away.
        text = if t.at_end {
            text.right(px(4.0))
        } else {
            text.left(px(4.0))
        };
        el = el.child(text);
    }
    el
}
