//! The app's buttons: [`CssButton`] renders every button style (see
//! [`super::buttons`] for the plain classes) including the timed hover transitions
//! of the toolbar, surface, export and add-tile buttons.
//!
//! The kit `Button` cannot change its border or text colour on hover independently
//! of its variant and uses kit paddings/sizes, so screens must use `CssButton` for
//! every button with one of these styles; the kit `Button` is only for buttons
//! outside them.

use std::rc::Rc;

use gpui::{
    div, linear_color_stop, linear_gradient, point, prelude::*, px, radians, svg, AnyElement, App,
    BoxShadow, ClickEvent, Div, ElementId, Fill, FocusHandle, Hsla, IntoElement, MouseButton,
    ParentElement, RenderOnce, SharedString, Stateful, Transformation, Window,
};
use gpui_base::motion::{transition, Interpolate, Transition};
use gpui_component::tooltip::Tooltip;

use super::{
    buttons::{ButtonClass, ClassStyle, Skin},
    focus::chromium_ring,
    icons::IconName,
    text::{letter_spaced_upper, nudge, text_shadow},
    theme,
};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Which style a [`CssButton`] has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonLook {
    /// Toolbar button (120ms ease).
    Toolbar,
    /// Toolbar button with a danger tint on hover.
    ToolbarDanger,
    /// Export toolbar button (gold gradient, chevron flips when `expanded`).
    Export,
    /// Wizard open button (150ms ease).
    Surface,
    /// Wizard add button (scale + glow, 120ms / 180ms ease).
    AddTile,
    /// Any plain class of [`ButtonClass`] (no transitions).
    Class(ButtonClass),
}

/// Every animated property of a button state.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Chrome {
    top: Hsla,
    bottom: Hsla,
    border: Hsla,
    fg: Hsla,
    /// Alpha of the white inset highlight (export).
    inset_a: f32,
    ring: Hsla,
    ring_spread: f32,
    drop: Hsla,
    drop_y: f32,
    drop_blur: f32,
    scale: f32,
}

fn lerp_f(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp_c(a: Hsla, b: Hsla, t: f32) -> Hsla {
    // Premultiplied-alpha RGB interpolation in sRGB.
    let (a, b) = (a.to_rgb(), b.to_rgb());
    let alpha = lerp_f(a.a, b.a, t);
    if alpha <= 0.0 {
        return gpui::hsla(0., 0., 0., 0.);
    }
    let mix = |x: f32, xa: f32, y: f32, ya: f32| (lerp_f(x * xa, y * ya, t)) / alpha;
    gpui::Rgba {
        r: mix(a.r, a.a, b.r, b.a),
        g: mix(a.g, a.a, b.g, b.a),
        b: mix(a.b, a.a, b.b, b.a),
        a: alpha,
    }
    .into()
}

impl Interpolate for Chrome {
    fn interpolate(&self, to: &Self, t: f32) -> Self {
        Chrome {
            top: lerp_c(self.top, to.top, t),
            bottom: lerp_c(self.bottom, to.bottom, t),
            border: lerp_c(self.border, to.border, t),
            fg: lerp_c(self.fg, to.fg, t),
            inset_a: lerp_f(self.inset_a, to.inset_a, t),
            ring: lerp_c(self.ring, to.ring, t),
            ring_spread: lerp_f(self.ring_spread, to.ring_spread, t),
            drop: lerp_c(self.drop, to.drop, t),
            drop_y: lerp_f(self.drop_y, to.drop_y, t),
            drop_blur: lerp_f(self.drop_blur, to.drop_blur, t),
            scale: lerp_f(self.scale, to.scale, t),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Rest,
    Hover,
    Active,
}

impl Chrome {
    fn flat(bg: u32, border: Hsla, fg: Hsla) -> Self {
        let bg = theme::rgb_hex(bg);
        Chrome {
            top: bg,
            bottom: bg,
            border,
            fg,
            inset_a: 0.0,
            ring: gpui::hsla(0., 0., 0., 0.),
            ring_spread: 0.0,
            drop: gpui::hsla(0., 0., 0., 0.),
            drop_y: 0.0,
            drop_blur: 0.0,
            scale: 1.0,
        }
    }

    fn from_skin(skin: Skin) -> Self {
        let bg = theme::rgba_hex(skin.bg);
        Chrome {
            top: bg,
            bottom: bg,
            border: theme::rgba_hex(skin.border),
            fg: theme::rgba_hex(skin.fg),
            inset_a: 0.0,
            ring: gpui::hsla(0., 0., 0., 0.),
            ring_spread: 0.0,
            drop: gpui::hsla(0., 0., 0., 0.),
            drop_y: 0.0,
            drop_blur: 0.0,
            scale: 1.0,
        }
    }

    fn of(look: ButtonLook, state: State) -> Self {
        use theme::*;
        let h = rgb_hex;
        match look {
            ButtonLook::Toolbar => match state {
                State::Rest => Self::flat(BG_BUTTON, h(BORDER_BUTTON), h(0xd7d7d7)),
                State::Hover => Self::flat(BG_BUTTON_HOVER, h(BORDER_BUTTON_HOVER), h(TEXT_HOVER)),
                State::Active => {
                    Self::flat(BG_BUTTON_ACTIVE, h(BORDER_BUTTON_HOVER), h(TEXT_HOVER))
                }
            },
            ButtonLook::ToolbarDanger => {
                let tint = |a: f32| rgba_f(200, 70, 70, a);
                let mut c = match state {
                    State::Rest => Self::flat(BG_BUTTON, h(BORDER_BUTTON), h(TEXT_QUIET)),
                    State::Hover => Self::flat(BG_BUTTON, tint(0.5), h(DANGER_HOVER_TEXT)),
                    State::Active => Self::flat(BG_BUTTON, tint(0.5), h(DANGER_HOVER_TEXT)),
                };
                // Transparent background at rest.
                let bg = match state {
                    State::Rest => gpui::hsla(0., 0., 0., 0.),
                    State::Hover => tint(0.12),
                    State::Active => tint(0.18),
                };
                c.top = bg;
                c.bottom = bg;
                c
            }
            ButtonLook::Export => {
                let (top, bottom, border) = match state {
                    State::Rest => (GOLD_TOP, GOLD_BOTTOM, 0xf4d488),
                    State::Hover => (0xf5cd72, 0xe7b34d, 0xffdc88),
                    State::Active => (0xe0b54e, 0xcc9c39, 0xffdc88),
                };
                let hovered = state != State::Rest;
                Chrome {
                    top: h(top),
                    bottom: h(bottom),
                    border: h(if state == State::Active {
                        0xf4d488
                    } else {
                        border
                    }),
                    fg: h(0x211603),
                    inset_a: if hovered { 0.35 } else { 0.3 },
                    ring: if hovered {
                        rgba_f(244, 212, 136, 0.35)
                    } else {
                        rgba_f(244, 212, 136, 0.0)
                    },
                    ring_spread: 1.0,
                    drop: if hovered {
                        rgba_f(224, 169, 59, 0.3)
                    } else {
                        rgba_f(0, 0, 0, 0.4)
                    },
                    drop_y: if hovered { 2.0 } else { 1.0 },
                    drop_blur: if hovered { 12.0 } else { 2.0 },
                    scale: 1.0,
                }
            }
            ButtonLook::Surface => match state {
                State::Rest => Self::flat(0x1e1e1e, h(BORDER_SURFACE), h(TEXT_SECONDARY)),
                _ => Self::flat(ACCENT_HOVER_BG, h(ACCENT), h(ACCENT_TEXT)),
            },
            ButtonLook::Class(class) => {
                let st = class.style();
                Self::from_skin(match state {
                    State::Rest => st.rest,
                    State::Hover => st.hover,
                    State::Active => st.active,
                })
            }
            ButtonLook::AddTile => {
                let mut c = match state {
                    State::Rest => Self::flat(ACCENT_BG, h(ACCENT), h(0xccffee)),
                    _ => Self::flat(0x366253, h(ACCENT), h(0xccffee)),
                };
                c.ring = rgba_f(74, 170, 136, if state == State::Rest { 0.14 } else { 0.22 });
                c.ring_spread = if state == State::Rest { 4.0 } else { 5.0 };
                c.scale = match state {
                    State::Rest => 1.0,
                    State::Hover => 1.06,
                    State::Active => 0.96,
                };
                c
            }
        }
    }

    fn shadows(&self) -> Vec<BoxShadow> {
        let mut out = Vec::new();
        if self.inset_a > 0.0 {
            out.push(BoxShadow {
                color: theme::white_a(self.inset_a),
                // Painted under the 1px border, so a 2px band leaves the 1px line inside it.
                offset: point(px(0.), px(2.)),
                blur_radius: px(0.),
                spread_radius: px(0.),
                inset: true,
            });
        }
        if self.ring.a > 0.0 {
            out.push(BoxShadow {
                color: self.ring,
                offset: point(px(0.), px(0.)),
                blur_radius: px(0.),
                spread_radius: px(self.ring_spread),
                inset: false,
            });
        }
        if self.drop.a > 0.0 {
            out.push(BoxShadow {
                color: self.drop,
                offset: point(px(0.), px(self.drop_y)),
                blur_radius: px(self.drop_blur),
                spread_radius: px(0.),
                inset: false,
            });
        }
        out
    }
}

fn rgba_f(r: u8, g: u8, b: u8, a: f32) -> Hsla {
    gpui::Rgba {
        r: r as f32 / 255.,
        g: g as f32 / 255.,
        b: b as f32 / 255.,
        a,
    }
    .into()
}

/// A tooltip text read when the tooltip is shown.
type LiveTooltip = Rc<dyn Fn(&App) -> SharedString>;

/// A button with hover/active transitions, optional icon, label, tooltip, disabled
/// state and focus-visible outline.
#[derive(IntoElement)]
pub struct CssButton {
    id: ElementId,
    look: ButtonLook,
    label: Option<SharedString>,
    icon: Option<IconName>,
    trailing_icon: Option<IconName>,
    expanded: bool,
    disabled: bool,
    tooltip: Option<SharedString>,
    tooltip_live: Option<LiveTooltip>,
    on_click: Option<ClickHandler>,
    child: Option<AnyElement>,
    size_rem: Option<f32>,
    width: Option<f32>,
    focus_handle: Option<FocusHandle>,
}

impl CssButton {
    pub fn new(id: impl Into<ElementId>, look: ButtonLook) -> Self {
        Self {
            id: id.into(),
            look,
            label: None,
            icon: None,
            trailing_icon: None,
            expanded: false,
            disabled: false,
            tooltip: None,
            tooltip_live: None,
            on_click: None,
            child: None,
            size_rem: None,
            width: None,
            focus_handle: None,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Leading icon (inherits the button's text colour, 14px like the toolbar SVGs).
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Trailing chevron that rotates 180deg while `expanded`.
    pub fn chevron(mut self, expanded: bool) -> Self {
        self.trailing_icon = Some(IconName::Chevron);
        self.expanded = expanded;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// A tooltip whose text is read each time it is drawn, so it follows state that changes
    /// while it is showing.
    pub fn tooltip_live(mut self, text: impl Fn(&App) -> SharedString + 'static) -> Self {
        self.tooltip_live = Some(Rc::new(text));
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }

    /// Font size in rem, for classes whose size is inherited (the link button).
    pub fn size_rem(mut self, rem: f32) -> Self {
        self.size_rem = Some(rem);
        self
    }

    /// Fixed width in px (the wizard open button matches the roster panel width).
    pub fn width(mut self, px: f32) -> Self {
        self.width = Some(px);
        self
    }

    /// Use this focus handle instead of the internal one, so the owner can focus the button
    /// (the Export menu returns focus to its trigger on Escape).
    pub fn focus_handle(mut self, handle: FocusHandle) -> Self {
        self.focus_handle = Some(handle);
        self
    }

    /// Custom content instead of label/icon (e.g. the big `+` of the add tile).
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.child = Some(child.into_any_element());
        self
    }
}

#[derive(Default, Clone, Copy)]
struct Pointer {
    hover: bool,
    pressed: bool,
}

/// Geometry of a button state-independent part.
struct Geometry {
    radius: f32,
    pad_x: f32,
    pad_y: f32,
    font: f32,
    weight: u16,
    gap: f32,
    line_height: f32,
    border_w: f32,
}

impl Geometry {
    fn of(look: ButtonLook, class: Option<&ClassStyle>) -> Self {
        let g = |radius, pad_x, pad_y, font, weight| Geometry {
            radius,
            pad_x,
            pad_y,
            font,
            weight,
            gap: 0.4,
            line_height: 1.1,
            border_w: 1.0,
        };
        match (look, class) {
            (_, Some(c)) => Geometry {
                radius: c.radius,
                pad_x: c.pad_x,
                pad_y: c.pad_y,
                font: c.font,
                weight: c.weight,
                gap: 0.4,
                line_height: c.line_height,
                border_w: c.border_w,
            },
            (ButtonLook::Toolbar | ButtonLook::ToolbarDanger, _) => g(5.0, 0.7, 0.3, 0.78, 400),
            (ButtonLook::Export, _) => g(5.0, 0.7, 0.3, 0.78, 700),
            (ButtonLook::Surface, _) => Geometry {
                line_height: 0.0,
                ..g(5.0, 0.85, 0.4, 0.85, 600)
            },
            _ => Geometry {
                gap: 0.0,
                line_height: 1.0,
                ..g(8.0, 0.0, 0.0, 2.0, 400)
            },
        }
    }
}

impl RenderOnce for CssButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = self.look;
        let class: Option<ClassStyle> = match look {
            ButtonLook::Class(c) => Some(c.style()),
            _ => None,
        };
        let pointer_state =
            window.use_keyed_state((self.id.clone(), "pointer"), cx, |_, _| Pointer::default());
        let focus = match self.focus_handle.clone() {
            Some(handle) => handle,
            None => window
                .use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| cx.focus_handle())
                .read(cx)
                .clone(),
        };
        let pointer = *pointer_state.read(cx);
        // Most classes still show their hover colours while disabled.
        let hover_when_disabled = match &class {
            Some(c) => c.hover_when_disabled,
            None => look != ButtonLook::AddTile,
        };
        let state = if self.disabled {
            if pointer.hover && hover_when_disabled {
                State::Hover
            } else {
                State::Rest
            }
        } else if pointer.pressed && pointer.hover {
            State::Active
        } else if pointer.hover {
            State::Hover
        } else {
            State::Rest
        };
        let target = match &class {
            Some(c) if self.disabled && !(pointer.hover && c.hover_when_disabled) => {
                Chrome::from_skin(c.disabled)
            }
            _ => Chrome::of(look, state),
        };
        // Colours follow the colour transition, `transform` its own (add tile).
        let colour_policy: Option<Transition> = match look {
            ButtonLook::Toolbar | ButtonLook::ToolbarDanger | ButtonLook::Export => {
                Some(theme::transition_toolbar_btn())
            }
            ButtonLook::Surface => Some(theme::transition_surface_btn()),
            ButtonLook::AddTile => Some(theme::transition_add_btn_color()),
            ButtonLook::Class(_) => None,
        };
        let mut now = match colour_policy {
            Some(policy) => transition((self.id.clone(), "colour"), target, policy, window, cx),
            None => target,
        };
        if look == ButtonLook::AddTile {
            let scale = transition(
                (self.id.clone(), "scale"),
                target.scale,
                theme::transition_add_btn_transform(),
                window,
                cx,
            );
            now.scale = scale;
        }

        let geo = Geometry::of(look, class.as_ref());
        let font = self.size_rem.unwrap_or(geo.font);

        let fill: Fill = if now.top == now.bottom {
            now.top.into()
        } else {
            // GPUI's gradient angle 0 points up, so 180deg runs from top to bottom.
            linear_gradient(
                180.,
                linear_color_stop(now.top, 0.),
                linear_color_stop(now.bottom, 1.),
            )
            .into()
        };

        let disabled = self.disabled;
        let on_click = self.on_click;
        let tooltip = self.tooltip;
        let tooltip_live = self.tooltip_live;
        let expanded = self.expanded;
        let trailing = self.trailing_icon;
        // Toolbar icons are 15px; the Export chevron is 13px.
        let icon_size = px(15.);
        let chevron_size = px(13.);

        let disabled_opacity = match &class {
            Some(c) => c.disabled_opacity,
            None if look == ButtonLook::AddTile => 0.4,
            None => 0.45,
        };
        let not_allowed = class.as_ref().is_none_or(|c| c.not_allowed_when_disabled);

        let mut shadows = now.shadows();
        if let Some((colour, spread)) = class.as_ref().and_then(|c| c.ring) {
            shadows.push(BoxShadow {
                color: theme::rgba_hex(colour),
                offset: point(px(0.), px(0.)),
                blur_radius: px(0.),
                spread_radius: px(spread),
                inset: false,
            });
        }
        // Keyboard focus: toolbar-family buttons get a 1px accent ring offset by 1px;
        // everything else gets the default focus ring.
        let toolbar_family = matches!(
            look,
            ButtonLook::Toolbar | ButtonLook::ToolbarDanger | ButtonLook::Export
        );
        let focus_shadows: Vec<BoxShadow> = if toolbar_family {
            vec![
                BoxShadow {
                    color: theme::rgb_hex(theme::ACCENT_FOCUS),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(2.),
                    inset: false,
                },
                BoxShadow {
                    color: theme::rgb_hex(theme::BG_APP),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(1.),
                    inset: false,
                },
            ]
        } else {
            shadows.clone()
        };
        // The default ring is an overlay (box shadows are not clipped under the
        // box in GPUI, so a ring made of shadows would fill transparent buttons).
        let chromium_ring_visible = !toolbar_family
            && !disabled
            && focus.is_focused(window)
            && window.last_input_was_keyboard();

        let mut button: Stateful<Div> = div()
            .id(self.id.clone())
            .track_focus(&focus.clone().tab_stop(!disabled))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(theme::rem(geo.gap))
            .px(theme::rem(geo.pad_x))
            .py(theme::rem(geo.pad_y))
            .rounded(px(geo.radius))
            .when(geo.border_w > 0.0, |d| {
                d.border(px(geo.border_w)).border_color(now.border)
            })
            .when(class.as_ref().is_some_and(|c| c.dashed), |d| {
                d.border_dashed()
            })
            .bg(fill)
            .text_color(now.fg)
            .text_size(theme::rem(font))
            .font_weight(gpui::FontWeight(geo.weight as f32))
            .line_height(theme::line_height(geo.line_height, font))
            .whitespace_nowrap()
            .shadow(shadows)
            .when(class.as_ref().is_some_and(|c| c.underline), |d| {
                d.underline()
            })
            .when_some(self.width, |d, w| d.w(px(w)))
            .when_some(class.as_ref().and_then(|c| c.width), |d, w| d.w(px(w)))
            .when_some(class.as_ref().and_then(|c| c.height), |d, h| d.h(px(h)))
            .when_some(class.as_ref().and_then(|c| c.min_width), |d, w| {
                d.min_w(px(w))
            })
            .when(class.as_ref().is_some_and(|c| c.full_width), |d| {
                d.w_full().flex_1()
            })
            // Divs cannot be scaled by a transform; the add tile resizes
            // inside a fixed 104x80 slot instead (layout is unaffected).
            .when(look == ButtonLook::AddTile, |d| {
                d.w(px(104. * now.scale)).h(px(80. * now.scale))
            })
            .when(disabled && disabled_opacity < 1.0, |d| {
                d.opacity(disabled_opacity)
            })
            .when(disabled && not_allowed, |d| d.cursor_not_allowed())
            .when(!disabled || !not_allowed, |d| d.cursor_pointer())
            .focus_visible(move |s| s.shadow(focus_shadows));

        {
            let ps = pointer_state.clone();
            button = button.on_hover(move |hovered, _, cx| {
                ps.update(cx, |p, cx| {
                    if p.hover != *hovered {
                        p.hover = *hovered;
                        cx.notify();
                    }
                });
            });
        }
        if !disabled {
            let ps_down = pointer_state.clone();
            let ps_up = pointer_state.clone();
            let ps_out = pointer_state;
            button = button
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    ps_down.update(cx, |p, cx| {
                        p.pressed = true;
                        cx.notify();
                    });
                    window.prevent_default();
                })
                .on_mouse_up(MouseButton::Left, move |_, _, cx| {
                    ps_up.update(cx, |p, cx| {
                        p.pressed = false;
                        cx.notify();
                    });
                })
                .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                    ps_out.update(cx, |p, cx| {
                        p.pressed = false;
                        cx.notify();
                    });
                });
            if let Some(f) = on_click {
                button = button.on_click(move |e, w, cx| f(e, w, cx));
            }
        }
        if let Some(text) = tooltip {
            button = button.tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx));
        }
        if let Some(text) = tooltip_live {
            button = button.tooltip(move |window, cx| {
                let text = text.clone();
                Tooltip::element(move |_, cx| text(cx)).build(window, cx)
            });
        }

        let chevron_angle = transition(
            (self.id.clone(), "chevron"),
            if expanded { std::f32::consts::PI } else { 0.0 },
            theme::transition_export_chevron(),
            window,
            cx,
        );

        let tracking = class.as_ref().and_then(|c| c.upper_tracking);
        let export = look == ButtonLook::Export;
        let content = button
            .when(chromium_ring_visible, |d| {
                d.child(chromium_ring(geo.radius))
            })
            .when_some(self.child, |d, c| d.child(c))
            .when_some(self.icon, |d, i| {
                d.child(
                    svg()
                        .path(i.path())
                        .size(icon_size)
                        .flex_none()
                        .text_color(now.fg),
                )
            })
            .when_some(self.label, |d, l| match tracking {
                Some(em) => d.child(nudge(
                    letter_spaced_upper(
                        window,
                        l.as_ref(),
                        em,
                        font,
                        gpui::FontWeight(geo.weight as f32),
                    ),
                    geo.line_height,
                    font,
                )),
                None if export => d.child(nudge(
                    text_shadow(l, 0.0, 1.0, 0.0, theme::white_a(0.25)),
                    geo.line_height,
                    font,
                )),
                None => d.child(nudge(l, geo.line_height, font)),
            })
            .when_some(trailing, |d, i| {
                d.child(
                    svg()
                        .path(i.path())
                        .size(chevron_size)
                        .flex_none()
                        .text_color(now.fg)
                        .with_transformation(Transformation::rotate(radians(chevron_angle))),
                )
            });
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .when(look == ButtonLook::AddTile, |d| d.w(px(104.)).h(px(80.)))
            .when_some(self.width, |d, w| d.w(px(w)))
            .when(class.as_ref().is_some_and(|c| c.full_width), |d| {
                d.w_full().flex_1()
            })
            .child(content)
    }
}
