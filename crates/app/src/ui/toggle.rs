//! The selectable text buttons of the editor (view switch, row-size presets...).
//!
//! 24px high, `0 0.55rem` padding, 0.72rem text, 3px radius, `#2a2a2a` fill,
//! `#444` border, `#ddd` text; hover `#353535` / `#555`; selected `#353535`
//! fill, `#888` border, `#fff` text and a 1px white inset ring (it wins over hover).
//! No transition. Focus is the default focus ring.

use std::rc::Rc;

use gpui::{
    div, point, prelude::*, px, AnyElement, App, BoxShadow, ClickEvent, ElementId, IntoElement,
    ParentElement, RenderOnce, SharedString, Window,
};
use gpui_component::tooltip::Tooltip;

use super::{
    focus::{focus_ring_shadows, focus_ring_style},
    theme::{self, rgb_hex},
};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// One toolbar toggle button.
#[derive(IntoElement)]
pub struct ToolbarToggle {
    id: ElementId,
    label: SharedString,
    selected: bool,
    tooltip: Option<SharedString>,
    on_click: Option<ClickHandler>,
}

impl ToolbarToggle {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            selected: false,
            tooltip: None,
            on_click: None,
        }
    }

    /// Whether the toggle is selected.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

fn selected_shadow() -> BoxShadow {
    // A 1px white inset ring.
    BoxShadow {
        color: rgb_hex(theme::TEXT_STRONG),
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        // Painted under the 1px border, so the visible ring is the 1px inside it.
        spread_radius: px(2.),
        inset: true,
    }
}

impl RenderOnce for ToolbarToggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = window
            .use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let selected = self.selected;
        let mut focus_shadows = focus_ring_shadows();
        if selected {
            focus_shadows.insert(0, selected_shadow());
        }
        let mut el = div()
            .id(self.id)
            .track_focus(&focus.clone().tab_stop(true))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(theme::TOGGLE_HEIGHT))
            .px(theme::rem(0.55))
            .rounded(px(theme::RADIUS_SM))
            .border_1()
            .text_size(theme::fs_xs())
            .line_height(theme::line_height(0.0, 0.72))
            .whitespace_nowrap()
            .cursor_pointer()
            .when(selected, |d| {
                d.bg(rgb_hex(theme::BG_BUTTON_HOVER))
                    .border_color(rgb_hex(theme::TOGGLE_SELECTED_BORDER))
                    .text_color(rgb_hex(theme::TEXT_STRONG))
                    .shadow(vec![selected_shadow()])
            })
            .when(!selected, |d| {
                d.bg(rgb_hex(theme::BG_BUTTON))
                    .border_color(rgb_hex(theme::BORDER_FIELD))
                    .text_color(rgb_hex(theme::TEXT_TOGGLE))
                    .hover(|s| {
                        s.bg(rgb_hex(theme::BG_BUTTON_HOVER))
                            .border_color(rgb_hex(theme::BORDER_STRONG))
                    })
            })
            .focus_visible(move |s| focus_ring_style(s, focus_shadows))
            .child(self.label);
        if let Some(f) = self.on_click {
            el = el.on_click(move |e, w, cx| f(e, w, cx));
        }
        if let Some(text) = self.tooltip {
            el = el.tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx));
        }
        el
    }
}

/// The editor view-toggle bar that holds the toggles (`0.4rem 0.75rem` padding,
/// `0.25rem` gap, `#1c1c1c` fill, 1px `#333` bottom border).
pub fn editor_view_toggle_bar(children: impl IntoIterator<Item = AnyElement>) -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(theme::rem(0.25))
        .px(theme::rem(0.75))
        .py(theme::rem(0.4))
        .bg(rgb_hex(theme::BG_POPOVER))
        .border_b_1()
        .border_color(rgb_hex(theme::BORDER))
        .children(children)
}
