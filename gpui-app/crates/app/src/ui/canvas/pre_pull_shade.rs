//! The tinted Pre-pull section `[Start, 0)` and the pull line at t = 0,
//! painted early inside a lane track (bars and markers paint on top; the pointer falls
//! through). Renders nothing without a Pre-pull section.
//!
//! Entry: `PrePullShade::new()`; a child of a `relative` track (it covers the track with
//! `.absolute().inset_0()` and draws nothing that takes the pointer).

use gpui::{div, prelude::*, px, App, IntoElement, ParentElement, RenderOnce, Window};

use ffxiv_timeline_core::logic::ruler::pre_pull_shade;

use super::frame::CanvasFrame;

#[derive(IntoElement)]
pub struct PrePullShade {
    _private: (),
}

impl PrePullShade {
    pub fn new() -> Self {
        Self { _private: () }
    }
}

impl Default for PrePullShade {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for PrePullShade {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let frame = CanvasFrame::get(cx);
        let p = frame.palette;
        let Some(shade) = pre_pull_shade(frame.start_sec, frame.px_per_sec) else {
            return div().absolute().size_0().into_any_element();
        };
        let width = shade.width_px as f32;
        div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(px(width))
                    .bg(p.pre_pull_shade),
            )
            .child(
                // A 2px line centred on x = width.
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(width - 1.0))
                    .w(px(2.0))
                    .bg(p.pull_line),
            )
            .into_any_element()
    }
}
