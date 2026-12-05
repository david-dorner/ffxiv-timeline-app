//! The data of every plain button kind.
//!
//! `ButtonKind` names a button style (or the family of buttons that share one rule
//! set) and [`ButtonKind::style`] returns its values: colours of the rest / hover /
//! active / disabled states, padding and font size in rem, weight, radius, border,
//! size, uppercase and letter-spacing. [`super::controls::AppButton`] renders them
//! with `ButtonLook::Kind(..)`.
//!
//! Colours are theme tokens. None of these kinds has a transition, so states switch
//! instantly.

use super::theme::*;

/// One visual state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Skin {
    pub bg: Token,
    pub border: Token,
    pub fg: Token,
}

const fn skin(bg: Token, border: Token, fg: Token) -> Skin {
    Skin { bg, border, fg }
}

/// Every value of a button kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KindStyle {
    /// Short description of where the button is used.
    pub description: &'static str,
    pub rest: Skin,
    pub hover: Skin,
    pub active: Skin,
    pub disabled: Skin,
    /// Opacity while disabled (1.0 = the kind styles disabled with colours).
    pub disabled_opacity: f32,
    /// Whether hover colours still apply while disabled.
    pub hover_when_disabled: bool,
    /// Not-allowed cursor while disabled (else the pointer cursor).
    pub not_allowed_when_disabled: bool,
    /// Padding in rem.
    pub pad_x: f32,
    pub pad_y: f32,
    /// Font size in rem.
    pub font: f32,
    pub weight: u16,
    /// Unitless line height; 0.0 is the font's normal height (see `theme::line_normal`).
    pub line_height: f32,
    /// Corner radius in px.
    pub radius: f32,
    /// Border width in px (0 for none).
    pub border_w: f32,
    pub dashed: bool,
    pub underline: bool,
    /// Uppercase text with this letter spacing (em).
    pub upper_tracking: Option<f32>,
    /// Fixed width / height / min-width in px; `full_width` fills the parent's width.
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub min_width: Option<f32>,
    pub full_width: bool,
    /// Static spread shadow (no offset or blur): colour and spread.
    pub ring: Option<(Token, f32)>,
}

const BASE: KindStyle = KindStyle {
    description: "",
    rest: skin(CLEAR, CLEAR, TEXT),
    hover: skin(CLEAR, CLEAR, TEXT),
    active: skin(CLEAR, CLEAR, TEXT),
    disabled: skin(CLEAR, CLEAR, TEXT),
    disabled_opacity: 1.0,
    hover_when_disabled: false,
    not_allowed_when_disabled: true,
    pad_x: 0.0,
    pad_y: 0.0,
    font: 1.0,
    weight: 400,
    line_height: 0.0,
    radius: 0.0,
    border_w: 0.0,
    dashed: false,
    underline: false,
    upper_tracking: None,
    width: None,
    height: None,
    min_width: None,
    full_width: false,
    ring: None,
};

/// The green submit button of the modals.
const FORM_PRIMARY: KindStyle = KindStyle {
    description: "Modal submit button",
    rest: skin(ACCENT, CLEAR, TEXT_ON_ACCENT),
    hover: skin(ACCENT, CLEAR, TEXT_ON_ACCENT),
    active: skin(ACCENT, CLEAR, TEXT_ON_ACCENT),
    disabled: skin(BG_DISABLED, CLEAR, TEXT_ON_DISABLED),
    pad_x: 0.75,
    pad_y: 0.35,
    weight: 600,
    radius: 3.0,
    ..BASE
};

const DANGER_KIND: KindStyle = KindStyle {
    description: "Clear-timeline confirm button",
    rest: skin(DANGER_FILL, DANGER_FILL_BORDER, DANGER_FILL_TEXT),
    hover: skin(DANGER_FILL_HOVER, DANGER_FILL_BORDER, DANGER_FILL_TEXT),
    active: skin(DANGER_FILL_HOVER, DANGER_FILL_BORDER, DANGER_FILL_TEXT),
    disabled: skin(DANGER_FILL, DANGER_FILL_BORDER, DANGER_FILL_TEXT),
    border_w: 1.0,
    ..FORM_PRIMARY
};

const GLYPH: KindStyle = KindStyle {
    rest: skin(CLEAR, CLEAR, TEXT_MUTED),
    hover: skin(CLEAR, CLEAR, TEXT),
    active: skin(CLEAR, CLEAR, TEXT),
    disabled: skin(CLEAR, CLEAR, TEXT_MUTED),
    pad_x: 0.25,
    pad_y: 0.0,
    font: 1.3,
    line_height: 1.0,
    ..BASE
};

/// Shared rules of the boss panel and roster panel header link buttons (the
/// per-panel rules override padding and font size).
const HEADER_LINK: KindStyle = KindStyle {
    description: "",
    rest: skin(BG_BUTTON, BORDER_BUTTON, TEXT_LINK),
    hover: skin(BG_BUTTON_HOVER, BORDER_BUTTON_HOVER, TEXT_MENU_HOVER),
    active: skin(BG_BUTTON_ACTIVE, BORDER_BUTTON_HOVER, TEXT_MENU_HOVER),
    disabled: skin(BG_BUTTON, BORDER_BUTTON, TEXT_LINK),
    pad_x: 0.6,
    pad_y: 0.22,
    font: 0.75,
    line_height: 1.1,
    radius: 4.0,
    border_w: 1.0,
    ..BASE
};

const TOGGLE_TEXT: KindStyle = KindStyle {
    rest: skin(CLEAR, SELECTION_BORDER_STRONG, TEXT_LINK),
    hover: skin(BG_SELECTED, SELECTION_BORDER_STRONG, TEXT_LINK),
    active: skin(BG_SELECTED, SELECTION_BORDER_STRONG, TEXT_LINK),
    disabled: skin(CLEAR, SELECTION_BORDER_STRONG, TEXT_LINK),
    font: 0.8,
    radius: 4.0,
    border_w: 1.0,
    full_width: true,
    ..BASE
};

/// A button kind (see the module docs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// Submit button of the add-phase / job-defaults / ability-colours /
    /// mit-lane / update-notice / image-export modals.
    FormPrimary,
    /// Help modal button (radius 4, padding `0.4rem 0.9rem`).
    HelpPrimary,
    /// Share modal footer button (padding `0.35rem 0.9rem`).
    SharePrimary,
    /// OK button of the add-placement form.
    AddPlacementOk,
    /// The wizard's Create button (220px).
    WizardCreate,
    /// Confirm button of the clear-timeline modal.
    DangerConfirm,
    /// Cancel button of the image-export modal.
    ImageExportCancel,
    /// Link-style button (underlined text; font size inherits, see `AppButton::size_rem`).
    LinkButton,
    /// Roster panel header link (0.72rem, padding `0.18rem 0.5rem`).
    RosterHeaderLink,
    /// Boss panel header link (0.72rem, padding `0.2rem 0.45rem`).
    BossHeaderLink,
    /// Add-placement toggle (dashed, full width).
    AddPlacementToggle,
    /// New-ability toggle (solid, full width).
    NewAbilityToggle,
    /// Add-phase toggle (dashed, full width).
    AddPhaseToggle,
    /// Zoom button (24x24 square).
    ZoomButton,
    /// Zoom readout.
    ZoomReadout,
    /// Clear-timeline button (uppercase, tracked).
    ClearTimelineButton,
    /// Mitigation lane row button (1.6rem square icon button).
    MitLaneRowBtn,
    /// Close button of the share, job-defaults, ability-colors, mit-lane and
    /// image-export modals (1.3rem x glyph; the image-export one dims when disabled).
    CloseGlyph,
    /// Close button of the job picker popover and the boss and mit inspectors (1.1rem).
    CloseGlyphSmall,
    /// Close button of the target picker and the boss placement picker (1rem).
    CloseGlyphTiny,
    /// Boss type remove and boss instance delete buttons (red tint on hover).
    RemoveGlyph,
    /// The expand / collapse arrow of a boss ability type.
    BossTypeChevron,
    /// Phase row delete button.
    PhaseRowDelete,
    /// Slot visibility toggle.
    SlotVisibility,
    /// Ability-colors clear button (1.1rem x glyph, dim `#444` and default cursor when disabled).
    AbilityColorsClear,
}

impl ButtonKind {
    /// All kinds, for galleries and tests.
    #[cfg(test)]
    pub const ALL: [ButtonKind; 25] = [
        ButtonKind::FormPrimary,
        ButtonKind::HelpPrimary,
        ButtonKind::SharePrimary,
        ButtonKind::AddPlacementOk,
        ButtonKind::WizardCreate,
        ButtonKind::DangerConfirm,
        ButtonKind::ImageExportCancel,
        ButtonKind::LinkButton,
        ButtonKind::RosterHeaderLink,
        ButtonKind::BossHeaderLink,
        ButtonKind::AddPlacementToggle,
        ButtonKind::NewAbilityToggle,
        ButtonKind::AddPhaseToggle,
        ButtonKind::ZoomButton,
        ButtonKind::ZoomReadout,
        ButtonKind::ClearTimelineButton,
        ButtonKind::MitLaneRowBtn,
        ButtonKind::CloseGlyph,
        ButtonKind::CloseGlyphSmall,
        ButtonKind::CloseGlyphTiny,
        ButtonKind::RemoveGlyph,
        ButtonKind::BossTypeChevron,
        ButtonKind::PhaseRowDelete,
        ButtonKind::SlotVisibility,
        ButtonKind::AbilityColorsClear,
    ];

    /// The values of the kind.
    pub const fn style(self) -> KindStyle {
        match self {
            ButtonKind::FormPrimary => FORM_PRIMARY,
            ButtonKind::HelpPrimary => KindStyle {
                description: "Help modal button",
                pad_x: 0.9,
                pad_y: 0.4,
                radius: 4.0,
                disabled: FORM_PRIMARY.rest,
                not_allowed_when_disabled: false,
                ..FORM_PRIMARY
            },
            ButtonKind::SharePrimary => KindStyle {
                description: "Share modal footer button",
                pad_x: 0.9,
                disabled: FORM_PRIMARY.rest,
                not_allowed_when_disabled: false,
                ..FORM_PRIMARY
            },
            ButtonKind::AddPlacementOk => KindStyle {
                description: "Add-placement form OK button",
                pad_x: 0.6,
                pad_y: 0.25,
                font: 0.8,
                disabled: FORM_PRIMARY.rest,
                not_allowed_when_disabled: false,
                ..FORM_PRIMARY
            },
            ButtonKind::WizardCreate => KindStyle {
                description: "Wizard Create button",
                // Hover brightens the colours by 8%.
                hover: skin(ACCENT_BRIGHT, CLEAR, TEXT_ON_ACCENT_HOVER),
                active: skin(ACCENT_BRIGHT, CLEAR, TEXT_ON_ACCENT_HOVER),
                rest: skin(ACCENT, CLEAR, TEXT_ON_ACCENT_STRONG),
                disabled: skin(ACCENT, CLEAR, TEXT_ON_ACCENT_STRONG),
                pad_x: 1.0,
                pad_y: 0.66,
                weight: 700,
                radius: 5.0,
                width: Some(220.0),
                ring: Some((ACCENT_RING, 4.0)),
                not_allowed_when_disabled: false,
                ..FORM_PRIMARY
            },
            ButtonKind::DangerConfirm => DANGER_KIND,
            ButtonKind::ImageExportCancel => KindStyle {
                description: "Image-export Cancel button",
                disabled: skin(BG_DISABLED, BORDER_FIELD, TEXT_ON_DISABLED),
                ..DANGER_KIND
            },
            ButtonKind::LinkButton => KindStyle {
                description: "Link-style button",
                rest: skin(CLEAR, CLEAR, TEXT_LINK),
                hover: skin(CLEAR, CLEAR, TEXT_LINK),
                active: skin(CLEAR, CLEAR, TEXT_LINK),
                // Only the update-notice modal disables a link button.
                disabled: skin(CLEAR, CLEAR, TEXT_LINK_DISABLED),
                underline: true,
                ..BASE
            },
            ButtonKind::RosterHeaderLink => KindStyle {
                description: "Roster panel header link",
                pad_x: 0.5,
                pad_y: 0.18,
                font: 0.72,
                ..HEADER_LINK
            },
            ButtonKind::BossHeaderLink => KindStyle {
                description: "Boss panel header link",
                pad_x: 0.45,
                pad_y: 0.2,
                font: 0.72,
                ..HEADER_LINK
            },
            ButtonKind::AddPlacementToggle => KindStyle {
                description: "Add-placement toggle",
                rest: skin(CLEAR, SELECTION_BORDER, TEXT_LINK),
                hover: skin(BG_SELECTED, SELECTION_BORDER, TEXT_LINK),
                active: skin(BG_SELECTED, SELECTION_BORDER, TEXT_LINK),
                disabled: skin(CLEAR, SELECTION_BORDER, TEXT_LINK),
                pad_x: 0.25,
                pad_y: 0.25,
                font: 0.75,
                radius: 3.0,
                dashed: true,
                ..TOGGLE_TEXT
            },
            ButtonKind::NewAbilityToggle => KindStyle {
                description: "New-ability toggle",
                pad_x: 0.55,
                pad_y: 0.4,
                ..TOGGLE_TEXT
            },
            ButtonKind::AddPhaseToggle => KindStyle {
                description: "Add-phase toggle",
                pad_x: 0.55,
                pad_y: 0.35,
                dashed: true,
                ..TOGGLE_TEXT
            },
            ButtonKind::ZoomButton => KindStyle {
                description: "Zoom button",
                rest: skin(BG_BUTTON, BORDER_FIELD, TEXT_TOGGLE),
                hover: skin(BG_BUTTON_HOVER, BORDER_STRONG, TEXT_TOGGLE),
                active: skin(BG_BUTTON_HOVER, BORDER_STRONG, TEXT_TOGGLE),
                disabled: skin(BG_BUTTON, BORDER_FIELD, TEXT_TOGGLE),
                font: 0.9,
                line_height: 1.0,
                radius: 3.0,
                border_w: 1.0,
                width: Some(24.0),
                height: Some(24.0),
                hover_when_disabled: true,
                not_allowed_when_disabled: false,
                ..BASE
            },
            ButtonKind::ZoomReadout => KindStyle {
                description: "Zoom readout",
                rest: skin(CLEAR, CLEAR, TEXT_CAPTION),
                hover: skin(BG_BUTTON, BORDER_FIELD, TEXT_TOGGLE),
                active: skin(BG_BUTTON, BORDER_FIELD, TEXT_TOGGLE),
                disabled: skin(CLEAR, CLEAR, TEXT_CAPTION),
                pad_x: 0.5,
                font: 0.72,
                radius: 3.0,
                border_w: 1.0,
                height: Some(24.0),
                min_width: Some(72.0),
                hover_when_disabled: true,
                not_allowed_when_disabled: false,
                ..BASE
            },
            ButtonKind::ClearTimelineButton => KindStyle {
                description: "Clear-timeline button",
                rest: skin(BG_BUTTON, BORDER_STRONG, TEXT_TOGGLE),
                hover: skin(DANGER_BG, DANGER_BORDER, DANGER_TEXT),
                active: skin(DANGER_BG, DANGER_BORDER, DANGER_TEXT),
                disabled: skin(BG_BUTTON_DISABLED, BORDER, TEXT_DISABLED),
                pad_x: 0.7,
                font: 0.72,
                weight: 600,
                radius: 3.0,
                border_w: 1.0,
                height: Some(24.0),
                upper_tracking: Some(0.04),
                ..BASE
            },
            ButtonKind::MitLaneRowBtn => KindStyle {
                description: "Mitigation lane row button",
                rest: skin(BG_BUTTON, BORDER_FIELD, TEXT_LABEL),
                hover: skin(BG_DISABLED, BORDER_FIELD, TEXT),
                active: skin(BG_DISABLED, BORDER_FIELD, TEXT),
                disabled: skin(BG_BUTTON, BORDER_FIELD, TEXT_DISABLED),
                font: 0.9,
                line_height: 1.0,
                radius: 3.0,
                border_w: 1.0,
                width: Some(25.6),
                height: Some(25.6),
                ..BASE
            },
            ButtonKind::CloseGlyph => KindStyle {
                description: "Modal close glyph",
                disabled_opacity: 0.45,
                ..GLYPH
            },
            ButtonKind::CloseGlyphSmall => KindStyle {
                description: "Popover and inspector close glyph",
                hover: skin(CLEAR, CLEAR, TEXT_STRONG),
                active: skin(CLEAR, CLEAR, TEXT_STRONG),
                font: 1.1,
                ..GLYPH
            },
            ButtonKind::CloseGlyphTiny => KindStyle {
                description: "Picker close glyph",
                hover: skin(CLEAR, CLEAR, TEXT_STRONG),
                active: skin(CLEAR, CLEAR, TEXT_STRONG),
                font: 1.0,
                ..GLYPH
            },
            ButtonKind::RemoveGlyph => KindStyle {
                description: "Boss type remove / instance delete glyph",
                rest: skin(CLEAR, CLEAR, TEXT_FAINT),
                hover: skin(DANGER_BG, CLEAR, DANGER_TEXT),
                active: skin(DANGER_BG, CLEAR, DANGER_TEXT),
                disabled: skin(CLEAR, CLEAR, TEXT_FAINT),
                pad_x: 0.35,
                pad_y: 0.2,
                font: 1.0,
                line_height: 1.0,
                radius: 2.0,
                hover_when_disabled: true,
                not_allowed_when_disabled: false,
                ..BASE
            },
            ButtonKind::BossTypeChevron => KindStyle {
                description: "Boss ability type chevron",
                rest: skin(BG_FIELD, BORDER_CHEVRON, TEXT_LABEL),
                hover: skin(GRID_PICKER_ITEM_HOVER, BORDER_CHEVRON_HOVER, TEXT_STRONG),
                active: skin(GRID_PICKER_ITEM_HOVER, BORDER_CHEVRON_HOVER, TEXT_STRONG),
                disabled: skin(BG_FIELD, BORDER_CHEVRON, TEXT_LABEL),
                pad_x: 0.4,
                pad_y: 0.2,
                font: 0.85,
                line_height: 1.0,
                radius: 3.0,
                border_w: 1.0,
                not_allowed_when_disabled: false,
                ..BASE
            },
            ButtonKind::PhaseRowDelete => KindStyle {
                description: "Phase row delete glyph",
                rest: skin(CLEAR, CLEAR, TEXT_MUTED),
                hover: skin(CLEAR, CLEAR, DANGER_TEXT),
                active: skin(CLEAR, CLEAR, DANGER_TEXT),
                disabled: skin(CLEAR, CLEAR, GLYPH_DISABLED),
                font: 1.0,
                ..GLYPH
            },
            ButtonKind::AbilityColorsClear => KindStyle {
                description: "Ability-colors clear glyph",
                disabled: skin(CLEAR, CLEAR, GLYPH_DISABLED),
                font: 1.1,
                not_allowed_when_disabled: false,
                ..GLYPH
            },
            ButtonKind::SlotVisibility => KindStyle {
                description: "Slot visibility toggle",
                rest: skin(SLOT_TOGGLE_BG, SLOT_TOGGLE_BORDER, TEXT_ON_ROLE),
                hover: skin(SLOT_TOGGLE_BG_HOVER, SLOT_TOGGLE_BORDER, TEXT_ON_ROLE),
                active: skin(SLOT_TOGGLE_BG_HOVER, SLOT_TOGGLE_BORDER, TEXT_ON_ROLE),
                disabled: skin(SLOT_TOGGLE_BG, SLOT_TOGGLE_BORDER, TEXT_ON_ROLE),
                pad_x: 0.4,
                pad_y: 0.15,
                font: 0.65,
                weight: 600,
                radius: 3.0,
                border_w: 1.0,
                upper_tracking: Some(0.04),
                hover_when_disabled: true,
                ..BASE
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_description_and_sane_values() {
        for kind in ButtonKind::ALL {
            let s = kind.style();
            assert!(!s.description.is_empty(), "{kind:?}");
            assert!(s.font > 0.0 && s.line_height >= 0.0, "{kind:?}");
        }
        // Spot checks.
        let primary = ButtonKind::FormPrimary.style();
        assert_eq!(primary.rest.bg.dark(), 0x44aa88ff);
        assert_eq!(primary.disabled.bg.dark(), 0x333333ff);
        assert_eq!(
            ButtonKind::DangerConfirm.style().hover.border.dark(),
            0x884444ff
        );
        assert_eq!(ButtonKind::ZoomButton.style().width, Some(24.0));
    }
}
