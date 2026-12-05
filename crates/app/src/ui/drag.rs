//! Drag with pointer capture: the pattern for dragging mitigation bars, phase
//! handles and the like.
//!
//! The press starts the drag on the element; while it lasts, a `canvas` painted
//! inside the element registers *window-level* mouse move / up listeners, so the
//! drag keeps tracking (and finishes) even when the pointer leaves the element.
//! The listeners are re-registered every frame (GPUI drops them after painting),
//! and only while dragging.

use std::{cell::Cell, rc::Rc};

use gpui::{
    canvas, div, prelude::*, px, Bounds, Context, DispatchPhase, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Render, Window,
};

use super::theme::{self, rgb_hex};

const TRACK_W: f32 = 600.0;
const BAR_W: f32 = 80.0;

pub struct DragBar {
    /// Left edge of the bar inside the track, in pixels.
    left: f32,
    /// Pointer offset inside the bar while dragging.
    grab: Option<f32>,
    /// Track bounds of the last paint (window coordinates).
    track: Rc<Cell<Bounds<Pixels>>>,
}

impl DragBar {
    pub fn new() -> Self {
        Self {
            left: 40.0,
            grab: None,
            track: Rc::new(Cell::new(Bounds::default())),
        }
    }

    fn drag_to(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let Some(grab) = self.grab else { return };
        let origin = self.track.get().origin.x;
        // Snap to whole 10px steps like the canvas snaps to whole seconds.
        let raw = f32::from(x - origin) - grab;
        self.left = ((raw / 10.0).round() * 10.0).clamp(0.0, TRACK_W - BAR_W);
        cx.notify();
    }
}

impl Render for DragBar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dragging = self.grab.is_some();
        let track = self.track.clone();
        let view = cx.entity();
        div()
            .relative()
            .w(px(TRACK_W))
            .h(px(36.))
            .rounded(px(4.))
            .border_1()
            .border_color(rgb_hex(theme::BORDER))
            .bg(rgb_hex(theme::BG_SURFACE))
            .child(
                // Paint-time hook: measures the track and, while dragging, installs the
                // window-level listeners. It must be a child of the track so it knows its bounds.
                canvas(
                    {
                        let track = track.clone();
                        move |bounds, _, _| track.set(bounds)
                    },
                    {
                        let view = view.clone();
                        move |_, _, window, _| {
                            if !dragging {
                                return;
                            }
                            window.on_mouse_event({
                                let view = view.clone();
                                move |ev: &MouseMoveEvent, phase, _, cx| {
                                    if phase == DispatchPhase::Capture {
                                        view.update(cx, |this, cx| this.drag_to(ev.position.x, cx));
                                    }
                                }
                            });
                            window.on_mouse_event({
                                let view = view.clone();
                                move |_: &MouseUpEvent, phase, _, cx| {
                                    if phase == DispatchPhase::Capture {
                                        view.update(cx, |this, cx| {
                                            this.grab = None;
                                            cx.notify();
                                        });
                                    }
                                }
                            });
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .id("drag-bar")
                    .absolute()
                    .top(px(3.))
                    .left(px(self.left))
                    .w(px(BAR_W))
                    .h(px(28.))
                    .rounded(px(3.))
                    .bg(if dragging {
                        rgb_hex(theme::ACCENT_BG_HOVER)
                    } else {
                        rgb_hex(theme::ACCENT_BG)
                    })
                    .border_1()
                    .border_color(rgb_hex(theme::ACCENT))
                    .cursor_grab()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(theme::fs_sm())
                    .child(format!("{}", self.left as i32))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                            let origin = this.track.get().origin.x;
                            this.grab = Some(f32::from(ev.position.x - origin) - this.left);
                            cx.notify();
                        }),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .right(px(6.))
                    .top(px(8.))
                    .text_size(theme::fs_xs())
                    .text_color(rgb_hex(theme::TEXT_MUTED))
                    .child(format!("x = {} px", self.left as i32)),
            )
    }
}
