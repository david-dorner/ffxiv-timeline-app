//! Icon helpers: SVG line icons, job icons and mitigation icons.

use gpui::{
    div, img, pattern_slash, prelude::*, px, svg, Hsla, IntoElement, ObjectFit, Pixels, Styled,
    StyledImage, Svg,
};

use ffxiv_timeline_core::data::mit_library::mit_library;

use super::theme;
use crate::assets;

/// Every embedded SVG. File: `crates/app/assets/icons/<snake_case>.svg`, served as `app/<snake_case>.svg`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconName {
    Open,
    Save,
    Export,
    Trash,
    /// Down-pointing chevron (stroke).
    Chevron,
    FileText,
    Table,
    Image,
    Eye,
    EyeOff,
    /// The 13px checkbox tick (stroke 1.9).
    Checkmark,
    /// Settings cog (filled).
    Gear,
    /// Warning triangle (filled).
    Caution,
    /// GitHub mark (filled).
    Octocat,
    /// Bold right arrow (filled), the wizard "Add" arrow.
    ArrowRight,
    /// House outline (stroke), the Home button.
    Home,
    /// Hourglass (filled), an effect that waits for its trigger.
    Hourglass,
}

impl IconName {
    /// Asset path, e.g. `app/gear.svg`.
    pub fn path(self) -> &'static str {
        match self {
            IconName::Open => "app/open.svg",
            IconName::Save => "app/save.svg",
            IconName::Export => "app/export.svg",
            IconName::Trash => "app/trash.svg",
            IconName::Chevron => "app/chevron.svg",
            IconName::FileText => "app/file_text.svg",
            IconName::Table => "app/table.svg",
            IconName::Image => "app/image.svg",
            IconName::Eye => "app/eye.svg",
            IconName::EyeOff => "app/eye_off.svg",
            IconName::Checkmark => "app/checkmark.svg",
            IconName::Gear => "app/gear.svg",
            IconName::Caution => "app/caution.svg",
            IconName::Octocat => "app/octocat.svg",
            IconName::ArrowRight => "app/arrow_right.svg",
            IconName::Home => "app/home.svg",
            IconName::Hourglass => "app/hourglass.svg",
        }
    }
}

/// A square SVG icon tinted with `color`. The result is a `Svg` element, so any
/// `Styled` method (margins, `flex_none`, ...) still applies.
pub fn icon(name: IconName, size: Pixels, color: impl Into<Hsla>) -> Svg {
    icon_inherit(name, size).text_color(color)
}

/// Like [`icon`] but without a colour: the caller MUST add `.text_color(..)` (gpui SVGs
/// paint with their own text colour only; they do NOT inherit it from a parent, so an
/// `icon_inherit` that is never coloured is invisible).
pub fn icon_inherit(name: IconName, size: Pixels) -> Svg {
    svg().path(name.path()).size(size).flex_none()
}

/// Job icon (24px in most places). `job_code` is the lowercase or uppercase
/// job code (`"war"`, `"WHM"`). Fallbacks:
/// - `"unset"`: striped placeholder with a dashed border,
/// - unknown code: grey square showing the code as text.
pub fn job_icon(job_code: &str, size: Pixels) -> impl IntoElement {
    if job_code == "unset" {
        return div()
            .size(size)
            .flex_none()
            .rounded(px(4.))
            .border_1()
            .border_dashed()
            .border_color(theme::rgb_hex(theme::BORDER_STRONG))
            .bg(pattern_slash(theme::rgb_hex(theme::UNSET_STRIPE), 4., 4.))
            .into_any_element();
    }
    let path = format!("jobs/{}.png", job_code.to_ascii_lowercase());
    if assets::exists(&path) {
        img(path)
            .size(size)
            .flex_none()
            .rounded(px(4.))
            .object_fit(ObjectFit::Contain)
            .into_any_element()
    } else {
        div()
            .size(size)
            .flex_none()
            .rounded(px(4.))
            .bg(theme::rgb_hex(theme::BG_DISABLED))
            .text_color(theme::rgb_hex(theme::TEXT_MUTED))
            .text_size(theme::fs_tiny())
            .flex()
            .items_center()
            .justify_center()
            .child(job_code.to_string())
            .into_any_element()
    }
}

/// Normalises a mitigation name or id to its icon key: lowercase, whitespace
/// runs to `_`, and any `job.` prefix of a library id (`"war.rampart"`) removed. A display
/// name that belongs to a library entry resolves through that entry's id, so names whose
/// icon file is named differently ("Tank LB1", "Nature's Minne") still find it.
fn mit_key(mit: &str) -> String {
    let name = mit_library()
        .iter()
        .find(|m| m.name == mit)
        .map_or(mit, |m| m.id.as_str());
    let name = name.rsplit('.').next().unwrap_or(name);
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join("_")
        .to_lowercase()
}

/// Mitigation icon (20px by default). `mit_id` may be the display
/// name (`"Shadowed Vigil"`) or the library id (`"pld.shadowed_vigil"`);
/// both resolve to `mits/shadowed_vigil.png`. A missing icon renders as a grey
/// dashed placeholder box.
pub fn mit_icon(mit_id: &str, size: Pixels) -> impl IntoElement {
    let path = format!("mits/{}.png", mit_key(mit_id));
    if assets::exists(&path) {
        img(path)
            .size(size)
            .flex_none()
            .rounded(px(3.))
            .object_fit(ObjectFit::Contain)
            .into_any_element()
    } else {
        div()
            .size(size)
            .flex_none()
            .rounded(px(3.))
            .bg(theme::rgb_hex(theme::BG_DISABLED))
            .border_1()
            .border_dashed()
            .border_color(theme::rgb_hex(theme::BORDER_STRONG))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mit_keys() {
        assert_eq!(mit_key("Shadowed Vigil"), "shadowed_vigil");
        assert_eq!(mit_key("pld.shadowed_vigil"), "shadowed_vigil");
        assert_eq!(mit_key("rampart"), "rampart");
        assert_eq!(mit_key("Tank LB1"), "limit_break_1");
        assert_eq!(mit_key("Nature's Minne"), "natures_minne");
    }

    #[test]
    fn every_icon_name_is_embedded() {
        use IconName::*;
        for n in [
            Open, Save, Export, Trash, Chevron, FileText, Table, Image, Eye, EyeOff, Checkmark,
            Gear, Caution, Octocat, ArrowRight, Home, Hourglass,
        ] {
            assert!(assets::exists(n.path()), "{:?}", n);
        }
    }
}
