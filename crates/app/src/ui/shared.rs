//! Small components and helpers used by more than one screen group.
//!
//! * [`job_color`](self::job_color): a job's role colour: the roster tile / lane /
//!   target-slot background of a job (tank blue, healer green, DPS red, unset grey).
//! * [`JobIcon`](self::JobIcon): the job PNG, the striped `unset` placeholder or the grey
//!   missing box, with its tooltip.
//! * [`MitIcon`](self::MitIcon): the mit PNG by name or library id, or the dashed missing
//!   box, with its tooltip (defaults to the name).
//! * [`observe_state`](self::observe_state): the first line of every screen view.

use gpui::{
    div, prelude::*, px, App, Context, Div, ElementId, Entity, FontWeight, Hsla, IntoElement,
    Pixels, RenderOnce, SharedString, Subscription, Window,
};
use gpui_component::tooltip::Tooltip;

use ffxiv_timeline_core::domain::types::{derive_role, JobOrUnset, Role};

use super::{
    icons::{job_icon, mit_icon},
    text::letter_spaced_upper,
    theme::{self, rgb_hex},
};
use crate::app::state::AppState;

pub use super::panels::boss_abilities::select::{SelectChanged, SelectField, SelectLook};

/// A callback that only needs the window and app (close handlers and the like).
pub type WindowCallback = std::rc::Rc<dyn Fn(&mut Window, &mut App)>;

/// A callback that receives a value (a picked id, a new selection) plus window and app.
pub type ValueCallback<T> = std::rc::Rc<dyn Fn(T, &mut Window, &mut App)>;

/// The role tint of a job (or the unset grey): the fill of its tiles and lane labels.
pub fn job_color(job: JobOrUnset) -> Hsla {
    rgb_hex(match derive_role(job) {
        Role::Tank => theme::ROLE_TANK,
        Role::Healer => theme::ROLE_HEALER,
        Role::Melee | Role::Ranged | Role::Caster => theme::ROLE_DPS,
        Role::Unset => theme::ROLE_UNSET,
    })
}

/// The role colour of a job as ink: mitigation bars and role-coloured borders, which
/// must stand out from the surface they are drawn on.
pub fn job_ink(job: JobOrUnset) -> Hsla {
    rgb_hex(match derive_role(job) {
        Role::Tank => theme::ROLE_INK_TANK,
        Role::Healer => theme::ROLE_INK_HEALER,
        Role::Melee | Role::Ranged | Role::Caster => theme::ROLE_INK_DPS,
        Role::Unset => theme::ROLE_INK_UNSET,
    })
}

/// Subscribes a view to the shared [`AppState`]: the view re-renders on every state
/// notification. Returns the state handle and the subscription (keep it in a field).
pub fn observe_state<V: 'static>(cx: &mut Context<V>) -> (Entity<AppState>, Subscription) {
    let state = AppState::get(cx);
    let sub = cx.observe(&state, |_, _, cx| cx.notify());
    (state, sub)
}

/// A job icon with a tooltip. `id` must be unique among siblings (it keys the tooltip).
#[derive(IntoElement)]
pub struct JobIcon {
    id: ElementId,
    job: JobOrUnset,
    size: Pixels,
    title: Option<SharedString>,
}

impl JobIcon {
    /// 24px by default.
    pub fn new(id: impl Into<ElementId>, job: JobOrUnset) -> Self {
        Self {
            id: id.into(),
            job,
            size: px(24.),
            title: None,
        }
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// The tooltip; defaults to the job code, or "Unset".
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }
}

impl RenderOnce for JobIcon {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let title = self.title.unwrap_or_else(|| match self.job {
            JobOrUnset::Unset => "Unset".into(),
            JobOrUnset::Job(j) => j.as_str().into(),
        });
        div()
            .id(self.id)
            .flex_none()
            .child(job_icon(self.job.as_str(), self.size))
            .tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx))
    }
}

/// A mitigation icon with a tooltip; `name` is the mit's display name or its library id.
#[derive(IntoElement)]
pub struct MitIcon {
    id: ElementId,
    name: SharedString,
    size: Pixels,
    title: Option<SharedString>,
}

impl MitIcon {
    /// 20px by default.
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            size: px(20.),
            title: None,
        }
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// The tooltip; defaults to the name.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }
}

impl RenderOnce for MitIcon {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let title = self.title.unwrap_or_else(|| self.name.clone());
        div()
            .id(self.id)
            .flex_none()
            .child(mit_icon(&self.name, self.size))
            .tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx))
    }
}

/// The uppercase letter-spaced bold caption that heads a section of the right-hand panels.
pub fn section_heading(window: &Window, text: &str, font_rem: f32) -> Div {
    div()
        .text_color(rgb_hex(theme::TEXT_CAPTION))
        .text_size(theme::rem(font_rem))
        .line_height(theme::line_height(0.0, font_rem))
        .font_weight(FontWeight::BOLD)
        .child(letter_spaced_upper(
            window,
            text,
            0.04,
            font_rem,
            FontWeight::BOLD,
        ))
}

/// Capitalizes the first letter of every word.
pub fn capitalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word_start = true;
    for c in text.chars() {
        if word_start && c.is_alphabetic() {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
        word_start = c.is_whitespace();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::capitalize;

    #[test]
    fn capitalize_each_word() {
        assert_eq!(
            capitalize("magical · raidwide · 150,000"),
            "Magical · Raidwide · 150,000"
        );
        assert_eq!(capitalize("magical"), "Magical");
        assert_eq!(capitalize(""), "");
    }
}
