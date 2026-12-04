//! A 1px vertical line at every Phase boundary after the first
//! (2+ Phases), painted early inside a lane track so bars and markers cover it; the
//! pointer falls through.
//!
//! Entry: `PhaseDividers::new()`; a child of a `relative` track (it covers the track with
//! `.absolute().inset_0()` and takes no pointer events).

use gpui::{div, prelude::*, px, App, IntoElement, ParentElement, RenderOnce, Window};

use ffxiv_timeline_core::logic::ruler::phase_divider_xs;

use super::frame::CanvasFrame;
use crate::app::state::AppState;

#[derive(IntoElement)]
pub struct PhaseDividers {
    _private: (),
}

impl PhaseDividers {
    pub fn new() -> Self {
        Self { _private: () }
    }
}

impl Default for PhaseDividers {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for PhaseDividers {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let frame = CanvasFrame::get(cx);
        let phases = AppState::get(cx)
            .read(cx)
            .timeline()
            .map(|t| t.phases.clone())
            .unwrap_or_default();
        let colour = frame.palette.phase_divider;
        let mut root = div().absolute().inset_0();
        for (_, x) in phase_divider_xs(&phases, frame.start_sec, frame.px_per_sec) {
            let x = x as f32;
            if !frame.is_visible(x, 1.0) {
                continue;
            }
            root = root.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(x))
                    .w(px(1.0))
                    .bg(colour),
            );
        }
        root
    }
}
