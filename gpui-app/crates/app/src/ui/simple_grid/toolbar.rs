//! The Simple grid's toolbar controls: a slider and its readout.
//!
//! The slider is 120x24 with a rounded outline track and a 14px round thumb. Drag or click the
//! track, arrows step by 1, PageUp/PageDown by 10, Home/End jump to the ends. (The canvas
//! toolbar has the same control bound to its own size.)

use std::{cell::Cell, rc::Rc};

use gpui::{
    canvas, div, prelude::*, px, Bounds, Context, DispatchPhase, Entity, FocusHandle, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Render, SharedString, Subscription,
    Window,
};

use crate::{
    app::state::{AppState, ViewSettings},
    ui::{
        focus,
        shared::observe_state,
        theme::{self, rem, rgb_hex},
    },
};

const WIDTH: f32 = 120.0;
const HEIGHT: f32 = 24.0;
const THUMB: f32 = 14.0;
const TRACK: f32 = 8.0;

/// One slider bound to a field of the view state.
pub struct GridSlider {
    state: Entity<AppState>,
    id: &'static str,
    min: f64,
    max: f64,
    read: fn(&ViewSettings) -> f64,
    write: fn(&mut ViewSettings, f64),
    /// Tooltip prefix: "Column width" gives "Column width: 90px (48–240)".
    title: &'static str,
    focus: FocusHandle,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    dragging: bool,
    _sub: Subscription,
}

impl GridSlider {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: &'static str,
        title: &'static str,
        min: f64,
        max: f64,
        read: fn(&ViewSettings) -> f64,
        write: fn(&mut ViewSettings, f64),
        cx: &mut Context<Self>,
    ) -> Self {
        let (state, sub) = observe_state(cx);
        Self {
            state,
            id,
            min,
            max,
            read,
            write,
            title,
            focus: cx.focus_handle(),
            bounds: Rc::new(Cell::new(Bounds::default())),
            dragging: false,
            _sub: sub,
        }
    }

    fn set(&mut self, value: f64, cx: &mut Context<Self>) {
        let write = self.write;
        self.state
            .update(cx, |s, cx| s.update_view(cx, |v| write(v, value)));
    }

    fn set_from_x(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let b = self.bounds.get();
        let travel = (f32::from(b.size.width) - THUMB).max(1.0);
        let frac = ((f32::from(x - b.origin.x) - THUMB / 2.0) / travel).clamp(0.0, 1.0);
        self.set(self.min + f64::from(frac) * (self.max - self.min), cx);
    }
}

impl Render for GridSlider {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let value = (self.read)(self.state.read(cx).view());
        let frac = ((value - self.min) / (self.max - self.min)).clamp(0.0, 1.0) as f32;
        let thumb_left = frac * (WIDTH - THUMB);
        let focused = self.focus.is_focused(window) && window.last_input_was_keyboard();
        let dragging = self.dragging;
        let bounds = self.bounds.clone();
        let view = cx.entity();
        let tooltip: SharedString = format!(
            "{}: {}px ({}\u{2013}{})",
            self.title, value as i64, self.min as i64, self.max as i64
        )
        .into();
        let (min, max) = (self.min, self.max);
        let track_top = px((HEIGHT - TRACK) / 2.0);
        div()
            .id(self.id)
            .track_focus(&self.focus.clone().tab_stop(true))
            .relative()
            .flex_none()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .cursor_pointer()
            .child(
                canvas(
                    {
                        let bounds = bounds.clone();
                        move |b, _, _| bounds.set(b)
                    },
                    move |_, _, window, _| {
                        if !dragging {
                            return;
                        }
                        window.on_mouse_event({
                            let view = view.clone();
                            move |ev: &MouseMoveEvent, phase, _, cx| {
                                if phase == DispatchPhase::Capture {
                                    view.update(cx, |this, cx| this.set_from_x(ev.position.x, cx));
                                }
                            }
                        });
                        window.on_mouse_event({
                            let view = view.clone();
                            move |_: &MouseUpEvent, phase, _, cx| {
                                if phase == DispatchPhase::Capture {
                                    view.update(cx, |this, cx| {
                                        this.dragging = false;
                                        cx.notify();
                                    });
                                }
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            // Track: a 1px outline pill, unfilled part dark.
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(track_top)
                    .w_full()
                    .h(px(TRACK))
                    .rounded(px(TRACK / 2.0))
                    .border_1()
                    .border_color(rgb_hex(theme::SLIDER_TRACK_BORDER))
                    .bg(rgb_hex(theme::SLIDER_TRACK)),
            )
            // Filled part up to the thumb centre.
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(track_top)
                    .w(px(thumb_left + THUMB / 2.0))
                    .h(px(TRACK))
                    .rounded_l(px(TRACK / 2.0))
                    .bg(rgb_hex(theme::SLIDER_ACCENT)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(thumb_left))
                    .top(px((HEIGHT - THUMB) / 2.0))
                    .size(px(THUMB))
                    .rounded_full()
                    .bg(rgb_hex(theme::SLIDER_ACCENT)),
            )
            .when(focused, |d| d.child(focus::chromium_ring(4.0)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus.clone(), cx);
                    this.dragging = true;
                    this.set_from_x(ev.position.x, cx);
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(move |this, ev: &gpui::KeyDownEvent, _, cx| {
                let v = (this.read)(this.state.read(cx).view());
                let next = match ev.keystroke.key.as_str() {
                    "left" | "down" => Some(v - 1.0),
                    "right" | "up" => Some(v + 1.0),
                    "pagedown" => Some(v - 10.0),
                    "pageup" => Some(v + 10.0),
                    "home" => Some(min),
                    "end" => Some(max),
                    _ => None,
                };
                if let Some(n) = next {
                    this.set(n, cx);
                    cx.stop_propagation();
                }
            }))
            .tooltip(move |window, cx| {
                gpui_component::tooltip::Tooltip::new(tooltip.clone()).build(window, cx)
            })
    }
}

/// The slider's value readout: `0.72rem`, at least 3rem wide, centred.
pub fn readout(text: String) -> impl IntoElement {
    div()
        .flex_none()
        .min_w(rem(3.0))
        .text_center()
        .text_size(theme::fs_xs())
        .line_height(theme::line_height(0.0, 0.72))
        .text_color(rgb_hex(theme::TEXT_CAPTION))
        .child(text)
}
