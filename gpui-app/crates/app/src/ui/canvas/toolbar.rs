//! The canvas toolbar: zoom, icon size, appearance, chip and boss line controls and the
//! Clear Timeline button.
//!
//! The row is a flex container whose captions shrink and wrap when the main column is
//! narrow: [`SpacedText`] is a measured element (wrap at word boundaries, 0.06em letter
//! spacing on every character) so taffy's flex-shrink and min-content rules decide the
//! widths.

use std::{cell::Cell, rc::Rc};

use gpui::{
    canvas, div, point, prelude::*, px, size, App, AvailableSpace, Bounds, Context, DispatchPhase,
    Element, ElementId, Entity, Font, FontFeatures, FontStyle, FontWeight, GlobalElementId, Hsla,
    InspectorElementId, IntoElement, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Render, SharedString, Style, Subscription, TextAlign, TextRun, Window,
};

use ffxiv_timeline_core::logic::{
    canvas::{
        clear_button_title, has_clearable_content, zoom_readout, BOSS_LINE_OPTIONS,
        CHIP_POSITION_OPTIONS, THEME_OPTIONS, ZOOM_IN_TITLE, ZOOM_OUT_TITLE, ZOOM_RESET_TITLE,
    },
    view_state::{ICON_SIZE_MAX, ICON_SIZE_MIN},
};

use crate::{
    app::state::{AppState, ModalKind},
    ui::{
        buttons::ButtonClass,
        controls::{ButtonLook, CssButton},
        focus,
        shared::observe_state,
        text::shaped_width,
        theme::{self, rgb_hex},
        toggle::ToolbarToggle,
    },
};

// ─── SpacedText ──────────────────────────────────────────────────────────────

/// Uppercase caption with letter spacing, wrapped at spaces to the width it is given.
/// Min-content = widest word, max-content = the whole text on one line.
pub struct SpacedText {
    text: SharedString,
    spacing: f32,
    font_rem: f32,
    weight: FontWeight,
    color: Hsla,
}

impl SpacedText {
    pub fn new(text: &str, em: f32, font_rem: f32, weight: FontWeight, color: Hsla) -> Self {
        Self {
            text: text.to_uppercase().into(),
            spacing: em * font_rem * theme::REM,
            font_rem,
            weight,
            color,
        }
    }

    fn font(weight: FontWeight) -> Font {
        Font {
            family: theme::FONT_FAMILY.into(),
            features: FontFeatures::default(),
            fallbacks: None,
            weight,
            style: FontStyle::Normal,
        }
    }

    fn run(&self, len: usize) -> TextRun {
        TextRun {
            len,
            font: Self::font(self.weight),
            color: self.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        }
    }
}

/// Words of a caption with their advance widths (letter-spacing included).
#[derive(Clone)]
pub struct Words {
    words: Vec<(String, f32)>,
    space: f32,
}

fn shape_width(window: &Window, text: &str, font_px: Pixels, weight: FontWeight) -> f32 {
    shaped_width(window, text, theme::FONT_FAMILY, weight, font_px)
}

fn measure_words(
    window: &Window,
    text: &str,
    spacing: f32,
    font_px: Pixels,
    weight: FontWeight,
) -> Words {
    let advance =
        |s: &str| shape_width(window, s, font_px, weight) + spacing * s.chars().count() as f32;
    Words {
        words: text
            .split(' ')
            .filter(|w| !w.is_empty())
            .map(|w| (w.to_string(), advance(w)))
            .collect(),
        space: advance(" "),
    }
}

/// Greedy line breaking: each line holds as many words as fit `width`; a word wider than
/// the width sits alone on its line.
fn wrap(words: &Words, width: f32) -> Vec<Vec<usize>> {
    let mut lines: Vec<Vec<usize>> = Vec::new();
    let mut line_w = 0.0_f32;
    for (i, (_, w)) in words.words.iter().enumerate() {
        match lines.last_mut() {
            Some(line) if line_w + words.space + w <= width + 0.001 => {
                line.push(i);
                line_w += words.space + w;
            }
            _ => {
                lines.push(vec![i]);
                line_w = *w;
            }
        }
    }
    lines
}

fn natural_width(words: &Words) -> f32 {
    let n = words.words.len();
    words.words.iter().map(|(_, w)| *w).sum::<f32>() + words.space * n.saturating_sub(1) as f32
}

fn min_width(words: &Words) -> f32 {
    words.words.iter().map(|(_, w)| *w).fold(0.0, f32::max)
}

impl Element for SpacedText {
    type RequestLayoutState = Words;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Words) {
        let font_px = theme::rem(self.font_rem);
        let words = measure_words(window, &self.text, self.spacing, font_px, self.weight);
        let line_height = f32::from(theme::line_normal(f32::from(font_px)));
        let measured = words.clone();
        let id = window.request_measured_layout(Style::default(), move |known, available, _, _| {
            let width = known
                .width
                .map(f32::from)
                .unwrap_or_else(|| match available.width {
                    AvailableSpace::MinContent => min_width(&measured),
                    AvailableSpace::Definite(w) => natural_width(&measured).min(f32::from(w)),
                    AvailableSpace::MaxContent => natural_width(&measured),
                });
            let lines = wrap(&measured, width).len().max(1);
            size(px(width), px(line_height * lines as f32))
        });
        let _ = cx;
        (id, words)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _words: &mut Words,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        words: &mut Words,
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let font_px = theme::rem(self.font_rem);
        let line_height = theme::line_normal(f32::from(font_px));
        let lines = wrap(words, f32::from(bounds.size.width));
        for (row, line) in lines.iter().enumerate() {
            let y = bounds.origin.y + line_height * row as f32;
            let mut x = 0.0_f32;
            for (n, &wi) in line.iter().enumerate() {
                if n > 0 {
                    x += words.space;
                }
                let word = &words.words[wi].0;
                // Shape the whole word (kerning), then place each character.
                let shaped = window.text_system().shape_line(
                    SharedString::from(word.clone()),
                    font_px,
                    &[self.run(word.len())],
                    None,
                );
                for (i, (byte, ch)) in word.char_indices().enumerate() {
                    let cx_px = x + f32::from(shaped.x_for_index(byte)) + self.spacing * i as f32;
                    let s = ch.to_string();
                    let glyph = window.text_system().shape_line(
                        SharedString::from(s.clone()),
                        font_px,
                        &[self.run(s.len())],
                        None,
                    );
                    glyph
                        .paint(
                            point(bounds.origin.x + px(cx_px), y),
                            line_height,
                            TextAlign::Left,
                            None,
                            window,
                            cx,
                        )
                        .ok();
                }
                x += words.words[wi].1;
            }
        }
    }
}

// ─── Row size slider ─────────────────────────────────────────────────────────

type ToggleItem = (String, bool, fn(&mut crate::app::state::ViewSettings));

const SLIDER_WIDTH: f32 = 120.0;
const SLIDER_HEIGHT: f32 = 24.0;
const THUMB: f32 = 16.0;
const TRACK_HEIGHT: f32 = 8.0;

/// A range slider (16 to 50, step 1): drag or click the track,
/// arrow keys step by 1, Home / End jump to the ends. The value is the Mit icon size.
pub struct RowSizeSlider {
    state: Entity<AppState>,
    focus: gpui::FocusHandle,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    dragging: bool,
    _sub: Subscription,
}

impl RowSizeSlider {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let (state, sub) = observe_state(cx);
        Self {
            state,
            focus: cx.focus_handle(),
            bounds: Rc::new(Cell::new(Bounds::default())),
            dragging: false,
            _sub: sub,
        }
    }

    fn set_from_x(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let b = self.bounds.get();
        let travel = (f32::from(b.size.width) - THUMB).max(1.0);
        let frac = ((f32::from(x - b.origin.x) - THUMB / 2.0) / travel).clamp(0.0, 1.0);
        let value = f64::from(ICON_SIZE_MIN as f32 + frac * (ICON_SIZE_MAX - ICON_SIZE_MIN) as f32);
        self.set(value, cx);
    }

    fn set(&mut self, value: f64, cx: &mut Context<Self>) {
        self.state.update(cx, |s, cx| {
            s.update_view(cx, |v| v.row_size.set_icon_size(value))
        });
    }
}

impl Render for RowSizeSlider {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let value = self.state.read(cx).view().row_size.icon_size;
        let (min, max) = (ICON_SIZE_MIN, ICON_SIZE_MAX);
        let frac = ((value - min) / (max - min)).clamp(0.0, 1.0) as f32;
        let thumb_left = frac * (SLIDER_WIDTH - THUMB);
        let focused = self.focus.is_focused(window) && window.last_input_was_keyboard();
        let dragging = self.dragging;
        let bounds = self.bounds.clone();
        let view = cx.entity();
        let tooltip = format!(
            "Icon size: {}px ({}–{})",
            value as i64, min as i64, max as i64
        );
        div()
            .id("row-size-slider")
            .track_focus(&self.focus.clone().tab_stop(true))
            .relative()
            .flex_none()
            .w(px(SLIDER_WIDTH))
            .h(px(SLIDER_HEIGHT))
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
            // Track: a 1px outlined pill, unfilled part #3b3b3b.
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px((SLIDER_HEIGHT - TRACK_HEIGHT) / 2.0))
                    .w_full()
                    .h(px(TRACK_HEIGHT))
                    .rounded(px(TRACK_HEIGHT / 2.0))
                    .border_1()
                    .border_color(rgb_hex(theme::SLIDER_TRACK_BORDER))
                    .bg(rgb_hex(theme::SLIDER_TRACK)),
            )
            // Filled part up to the thumb centre.
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px((SLIDER_HEIGHT - TRACK_HEIGHT) / 2.0))
                    .w(px(thumb_left + THUMB / 2.0))
                    .h(px(TRACK_HEIGHT))
                    .rounded_l(px(TRACK_HEIGHT / 2.0))
                    .bg(rgb_hex(theme::SLIDER_ACCENT)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(thumb_left))
                    .top(px((SLIDER_HEIGHT - THUMB) / 2.0))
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
            .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, _, cx| {
                let v = this.state.read(cx).view().row_size.icon_size;
                let next = match ev.keystroke.key.as_str() {
                    "left" | "down" => Some(v - 1.0),
                    "right" | "up" => Some(v + 1.0),
                    "pagedown" => Some(v - 10.0),
                    "pageup" => Some(v + 10.0),
                    "home" => Some(ICON_SIZE_MIN),
                    "end" => Some(ICON_SIZE_MAX),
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

// ─── The toolbar ─────────────────────────────────────────────────────────────

/// The canvas toolbar.
pub struct ZoomToolbar {
    state: Entity<AppState>,
    slider: Entity<RowSizeSlider>,
    _sub: Subscription,
}

impl ZoomToolbar {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let (state, sub) = observe_state(cx);
        Self {
            state,
            slider: cx.new(RowSizeSlider::new),
            _sub: sub,
        }
    }
}

fn title(text: &str) -> SpacedText {
    SpacedText::new(
        text,
        0.06,
        0.75,
        FontWeight::SEMIBOLD,
        rgb_hex(theme::TEXT_LABEL),
    )
}

/// A control group: a flex row, gap .25rem.
fn group() -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(theme::rem(0.25))
}

impl Render for ZoomToolbar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _perf = crate::ui::perf::scope("ZoomToolbar");
        let app = self.state.read(cx);
        let view = app.view().clone();
        let has_content = has_clearable_content(app.timeline().as_deref());
        let px_per_sec = view.zoom.px_per_sec;
        let icon_size = view.row_size.icon_size;

        let click = |f: fn(&mut crate::app::state::ViewSettings)| {
            let state = self.state.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                state.update(cx, |s, cx| s.update_view(cx, f));
            }
        };

        let zoom_group = group()
            .child(
                CssButton::new("zoom-out", ButtonLook::Class(ButtonClass::ZoomButton))
                    .label("\u{2212}")
                    .tooltip(ZOOM_OUT_TITLE)
                    .on_click(click(|v| v.zoom.zoom_out())),
            )
            .child(
                CssButton::new("zoom-readout", ButtonLook::Class(ButtonClass::ZoomReadout))
                    .label(zoom_readout(px_per_sec))
                    .tooltip(ZOOM_RESET_TITLE)
                    .on_click(click(|v| v.zoom.reset())),
            )
            .child(
                CssButton::new("zoom-in", ButtonLook::Class(ButtonClass::ZoomButton))
                    .label("+")
                    .tooltip(ZOOM_IN_TITLE)
                    .on_click(click(|v| v.zoom.zoom_in())),
            );

        // Icon size readout: 0.72rem #aaa, min-width 3rem, centred.
        let size_group = group().child(self.slider.clone()).child(
            div()
                .flex_none()
                .min_w(theme::rem(3.0))
                .text_center()
                .text_size(theme::fs_xs())
                .line_height(theme::line_height(0.0, 0.72))
                .text_color(rgb_hex(theme::TEXT_CAPTION))
                .child(format!("{}px", icon_size as i64)),
        );

        let toggles = |ids: &'static str, items: Vec<ToggleItem>| {
            group().children(
                items
                    .into_iter()
                    .enumerate()
                    .map(|(i, (label, selected, f))| {
                        let state = self.state.clone();
                        ToolbarToggle::new((ids, i), label)
                            .selected(selected)
                            .on_click(move |_, _, cx| {
                                state.update(cx, |s, cx| s.update_view(cx, f));
                            })
                            .into_any_element()
                    }),
            )
        };

        let theme_group = toggles(
            "theme",
            THEME_OPTIONS
                .iter()
                .map(|(value, label)| {
                    let apply: fn(&mut crate::app::state::ViewSettings) = match value {
                        ffxiv_timeline_core::logic::view_state::AppearanceTheme::Light => |v| {
                            v.appearance.set_theme(
                                ffxiv_timeline_core::logic::view_state::AppearanceTheme::Light,
                            )
                        },
                        ffxiv_timeline_core::logic::view_state::AppearanceTheme::Dark => |v| {
                            v.appearance.set_theme(
                                ffxiv_timeline_core::logic::view_state::AppearanceTheme::Dark,
                            )
                        },
                    };
                    (label.to_string(), view.appearance.theme == *value, apply)
                })
                .collect(),
        );
        let chip_group = toggles(
            "chips",
            CHIP_POSITION_OPTIONS
                .iter()
                .map(|(value, label)| {
                    use ffxiv_timeline_core::logic::view_state::ChipPosition as P;
                    let apply: fn(&mut crate::app::state::ViewSettings) = match value {
                        P::Top => |v| v.chip_layout.set_position(P::Top),
                        P::Interleaved => |v| v.chip_layout.set_position(P::Interleaved),
                        P::Bottom => |v| v.chip_layout.set_position(P::Bottom),
                    };
                    (
                        label.to_string(),
                        view.chip_layout.position == *value,
                        apply,
                    )
                })
                .collect(),
        );
        let guide_group = toggles(
            "guides",
            BOSS_LINE_OPTIONS
                .iter()
                .map(|(value, label)| {
                    let apply: fn(&mut crate::app::state::ViewSettings) = if *value {
                        |v| v.boss_guides.set_visible(true)
                    } else {
                        |v| v.boss_guides.set_visible(false)
                    };
                    (label.to_string(), view.boss_guides.visible == *value, apply)
                })
                .collect(),
        );

        let state = self.state.clone();
        let clear = CssButton::new(
            "clear-timeline",
            ButtonLook::Class(ButtonClass::ClearTimelineButton),
        )
        .label("Clear Timeline")
        .disabled(!has_content)
        .tooltip(clear_button_title(has_content))
        .on_click(move |_, _, cx| {
            state.update(cx, |s, cx| s.open_modal(ModalKind::ClearTimeline, cx));
        });

        // The toolbar row: flex row, gap 1rem, padding .4rem .75rem, #1c1c1c, 1px #333 bottom border.
        div()
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .gap(theme::rem(1.0))
            .px(theme::rem(0.75))
            .py(theme::rem(0.4))
            .bg(rgb_hex(theme::BG_POPOVER))
            .border_b_1()
            .border_color(rgb_hex(theme::BORDER))
            .child(title("Timeline Zoom:"))
            .child(zoom_group)
            .child(title("Timeline Icon Size:"))
            .child(size_group)
            .child(title("Timeline Appearance:"))
            .child(theme_group)
            .child(title("Timeline Damage Chips:"))
            .child(chip_group)
            .child(title("Timeline Boss Lines:"))
            .child(guide_group)
            // Pushed to the right edge.
            .child(div().flex_none().ml_auto().child(clear))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(ws: &[(&str, f32)]) -> Words {
        Words {
            words: ws.iter().map(|(w, n)| (w.to_string(), *n)).collect(),
            space: 4.0,
        }
    }

    #[test]
    fn wraps_greedily_and_never_splits_a_word() {
        let w = words(&[("TIMELINE", 60.0), ("ICON", 30.0), ("SIZE:", 32.0)]);
        assert_eq!(wrap(&w, 200.0), vec![vec![0, 1, 2]]);
        assert_eq!(wrap(&w, 95.0), vec![vec![0, 1], vec![2]]);
        assert_eq!(wrap(&w, 10.0), vec![vec![0], vec![1], vec![2]]);
        assert_eq!(natural_width(&w), 60.0 + 30.0 + 32.0 + 8.0);
        assert_eq!(min_width(&w), 60.0);
    }

    #[test]
    fn slider_value_range_is_16_to_50() {
        assert_eq!((ICON_SIZE_MIN, ICON_SIZE_MAX), (16.0, 50.0));
    }
}
