//! The data of every plain button class.
//!
//! `ButtonClass` names a button style (or the family of buttons that share one rule
//! set) and [`ButtonClass::style`] returns its values: colours of the rest / hover /
//! active / disabled states, padding and font size in rem, weight, radius, border,
//! size, uppercase and letter-spacing. [`super::controls::CssButton`] renders them
//! with `ButtonLook::Class(..)`.
//!
//! Colours are `0xRRGGBBAA` (translucent colours keep their alpha; opaque colours end
//! in `ff`). None of these classes has a transition, so states switch instantly.

/// One visual state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Skin {
    pub bg: u32,
    pub border: u32,
    pub fg: u32,
}

const fn skin(bg: u32, border: u32, fg: u32) -> Skin {
    Skin { bg, border, fg }
}

/// Opaque `0xRRGGBB` as `0xRRGGBBAA`.
const fn o(rgb: u32) -> u32 {
    (rgb << 8) | 0xff
}

const CLEAR: u32 = 0;

/// Every value of a button class.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClassStyle {
    /// Short description of where the button is used.
    pub css: &'static str,
    pub rest: Skin,
    pub hover: Skin,
    pub active: Skin,
    pub disabled: Skin,
    /// Opacity while disabled (1.0 = the class styles disabled with colours).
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
    pub ring: Option<(u32, f32)>,
}

const BASE: ClassStyle = ClassStyle {
    css: "",
    rest: skin(CLEAR, CLEAR, o(0xe0e0e0)),
    hover: skin(CLEAR, CLEAR, o(0xe0e0e0)),
    active: skin(CLEAR, CLEAR, o(0xe0e0e0)),
    disabled: skin(CLEAR, CLEAR, o(0xe0e0e0)),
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
const FORM_PRIMARY: ClassStyle = ClassStyle {
    css: "Modal submit button",
    rest: skin(o(0x44aa88), CLEAR, o(0x111111)),
    hover: skin(o(0x44aa88), CLEAR, o(0x111111)),
    active: skin(o(0x44aa88), CLEAR, o(0x111111)),
    disabled: skin(o(0x333333), CLEAR, o(0x777777)),
    pad_x: 0.75,
    pad_y: 0.35,
    weight: 600,
    radius: 3.0,
    ..BASE
};

const DANGER: ClassStyle = ClassStyle {
    css: "Clear-timeline confirm button",
    rest: skin(o(0x5a2424), o(0x884444), o(0xffcccc)),
    hover: skin(o(0x6a2828), o(0x884444), o(0xffcccc)),
    active: skin(o(0x6a2828), o(0x884444), o(0xffcccc)),
    disabled: skin(o(0x5a2424), o(0x884444), o(0xffcccc)),
    border_w: 1.0,
    ..FORM_PRIMARY
};

const GLYPH: ClassStyle = ClassStyle {
    rest: skin(CLEAR, CLEAR, o(0x888888)),
    hover: skin(CLEAR, CLEAR, o(0xe0e0e0)),
    active: skin(CLEAR, CLEAR, o(0xe0e0e0)),
    disabled: skin(CLEAR, CLEAR, o(0x888888)),
    pad_x: 0.25,
    pad_y: 0.0,
    font: 1.3,
    line_height: 1.0,
    ..BASE
};

/// Shared rules of the boss panel and roster panel header link buttons (the
/// per-panel rules override padding and font size).
const HEADER_LINK: ClassStyle = ClassStyle {
    css: "",
    rest: skin(o(0x2a2a2a), o(0x454545), o(0x99ccff)),
    hover: skin(o(0x353535), o(0x5a5a5a), o(0xcfe6ff)),
    active: skin(o(0x232323), o(0x5a5a5a), o(0xcfe6ff)),
    disabled: skin(o(0x2a2a2a), o(0x454545), o(0x99ccff)),
    pad_x: 0.6,
    pad_y: 0.22,
    font: 0.75,
    line_height: 1.1,
    radius: 4.0,
    border_w: 1.0,
    ..BASE
};

const TOGGLE_TEXT: ClassStyle = ClassStyle {
    rest: skin(CLEAR, o(0x4a6a8a), o(0x99ccff)),
    hover: skin(o(0x1f2a35), o(0x4a6a8a), o(0x99ccff)),
    active: skin(o(0x1f2a35), o(0x4a6a8a), o(0x99ccff)),
    disabled: skin(CLEAR, o(0x4a6a8a), o(0x99ccff)),
    font: 0.8,
    radius: 4.0,
    border_w: 1.0,
    full_width: true,
    ..BASE
};

/// A button class (see the module docs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonClass {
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
    /// Link-style button (underlined text; font size inherits, see `CssButton::size_rem`).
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

impl ButtonClass {
    /// All classes, for galleries and tests.
    #[cfg(test)]
    pub const ALL: [ButtonClass; 25] = [
        ButtonClass::FormPrimary,
        ButtonClass::HelpPrimary,
        ButtonClass::SharePrimary,
        ButtonClass::AddPlacementOk,
        ButtonClass::WizardCreate,
        ButtonClass::DangerConfirm,
        ButtonClass::ImageExportCancel,
        ButtonClass::LinkButton,
        ButtonClass::RosterHeaderLink,
        ButtonClass::BossHeaderLink,
        ButtonClass::AddPlacementToggle,
        ButtonClass::NewAbilityToggle,
        ButtonClass::AddPhaseToggle,
        ButtonClass::ZoomButton,
        ButtonClass::ZoomReadout,
        ButtonClass::ClearTimelineButton,
        ButtonClass::MitLaneRowBtn,
        ButtonClass::CloseGlyph,
        ButtonClass::CloseGlyphSmall,
        ButtonClass::CloseGlyphTiny,
        ButtonClass::RemoveGlyph,
        ButtonClass::BossTypeChevron,
        ButtonClass::PhaseRowDelete,
        ButtonClass::SlotVisibility,
        ButtonClass::AbilityColorsClear,
    ];

    /// The values of the class.
    pub const fn style(self) -> ClassStyle {
        match self {
            ButtonClass::FormPrimary => FORM_PRIMARY,
            ButtonClass::HelpPrimary => ClassStyle {
                css: "Help modal button",
                pad_x: 0.9,
                pad_y: 0.4,
                radius: 4.0,
                disabled: FORM_PRIMARY.rest,
                not_allowed_when_disabled: false,
                ..FORM_PRIMARY
            },
            ButtonClass::SharePrimary => ClassStyle {
                css: "Share modal footer button",
                pad_x: 0.9,
                disabled: FORM_PRIMARY.rest,
                not_allowed_when_disabled: false,
                ..FORM_PRIMARY
            },
            ButtonClass::AddPlacementOk => ClassStyle {
                css: "Add-placement form OK button",
                pad_x: 0.6,
                pad_y: 0.25,
                font: 0.8,
                disabled: FORM_PRIMARY.rest,
                not_allowed_when_disabled: false,
                ..FORM_PRIMARY
            },
            ButtonClass::WizardCreate => ClassStyle {
                css: "Wizard Create button",
                // Hover brightens the colours by 8%.
                hover: skin(o(0x49b893), CLEAR, o(0x09120d)),
                active: skin(o(0x49b893), CLEAR, o(0x09120d)),
                rest: skin(o(0x44aa88), CLEAR, o(0x08110c)),
                disabled: skin(o(0x44aa88), CLEAR, o(0x08110c)),
                pad_x: 1.0,
                pad_y: 0.66,
                weight: 700,
                radius: 5.0,
                width: Some(220.0),
                ring: Some((0x44aa8824, 4.0)),
                not_allowed_when_disabled: false,
                ..FORM_PRIMARY
            },
            ButtonClass::DangerConfirm => DANGER,
            ButtonClass::ImageExportCancel => ClassStyle {
                css: "Image-export Cancel button",
                disabled: skin(o(0x333333), o(0x444444), o(0x777777)),
                ..DANGER
            },
            ButtonClass::LinkButton => ClassStyle {
                css: "Link-style button",
                rest: skin(CLEAR, CLEAR, o(0x99ccff)),
                hover: skin(CLEAR, CLEAR, o(0x99ccff)),
                active: skin(CLEAR, CLEAR, o(0x99ccff)),
                // Only the update-notice modal disables a link button.
                disabled: skin(CLEAR, CLEAR, o(0x666677)),
                underline: true,
                ..BASE
            },
            ButtonClass::RosterHeaderLink => ClassStyle {
                css: "Roster panel header link",
                pad_x: 0.5,
                pad_y: 0.18,
                font: 0.72,
                ..HEADER_LINK
            },
            ButtonClass::BossHeaderLink => ClassStyle {
                css: "Boss panel header link",
                pad_x: 0.45,
                pad_y: 0.2,
                font: 0.72,
                ..HEADER_LINK
            },
            ButtonClass::AddPlacementToggle => ClassStyle {
                css: "Add-placement toggle",
                rest: skin(CLEAR, o(0x3a5a7a), o(0x99ccff)),
                hover: skin(o(0x1f2a35), o(0x3a5a7a), o(0x99ccff)),
                active: skin(o(0x1f2a35), o(0x3a5a7a), o(0x99ccff)),
                disabled: skin(CLEAR, o(0x3a5a7a), o(0x99ccff)),
                pad_x: 0.25,
                pad_y: 0.25,
                font: 0.75,
                radius: 3.0,
                dashed: true,
                ..TOGGLE_TEXT
            },
            ButtonClass::NewAbilityToggle => ClassStyle {
                css: "New-ability toggle",
                pad_x: 0.55,
                pad_y: 0.4,
                ..TOGGLE_TEXT
            },
            ButtonClass::AddPhaseToggle => ClassStyle {
                css: "Add-phase toggle",
                pad_x: 0.55,
                pad_y: 0.35,
                dashed: true,
                ..TOGGLE_TEXT
            },
            ButtonClass::ZoomButton => ClassStyle {
                css: "Zoom button",
                rest: skin(o(0x2a2a2a), o(0x444444), o(0xdddddd)),
                hover: skin(o(0x353535), o(0x555555), o(0xdddddd)),
                active: skin(o(0x353535), o(0x555555), o(0xdddddd)),
                disabled: skin(o(0x2a2a2a), o(0x444444), o(0xdddddd)),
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
            ButtonClass::ZoomReadout => ClassStyle {
                css: "Zoom readout",
                rest: skin(CLEAR, CLEAR, o(0xaaaaaa)),
                hover: skin(o(0x2a2a2a), o(0x444444), o(0xdddddd)),
                active: skin(o(0x2a2a2a), o(0x444444), o(0xdddddd)),
                disabled: skin(CLEAR, CLEAR, o(0xaaaaaa)),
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
            ButtonClass::ClearTimelineButton => ClassStyle {
                css: "Clear-timeline button",
                rest: skin(o(0x2a2a2a), o(0x555555), o(0xdddddd)),
                hover: skin(o(0x3a1f1f), o(0xcc6666), o(0xff8888)),
                active: skin(o(0x3a1f1f), o(0xcc6666), o(0xff8888)),
                disabled: skin(o(0x1f1f1f), o(0x333333), o(0x555555)),
                pad_x: 0.7,
                font: 0.72,
                weight: 600,
                radius: 3.0,
                border_w: 1.0,
                height: Some(24.0),
                upper_tracking: Some(0.04),
                ..BASE
            },
            ButtonClass::MitLaneRowBtn => ClassStyle {
                css: "Mitigation lane row button",
                rest: skin(o(0x2a2a2a), o(0x444444), o(0xcccccc)),
                hover: skin(o(0x333333), o(0x444444), o(0xe0e0e0)),
                active: skin(o(0x333333), o(0x444444), o(0xe0e0e0)),
                disabled: skin(o(0x2a2a2a), o(0x444444), o(0x555555)),
                font: 0.9,
                line_height: 1.0,
                radius: 3.0,
                border_w: 1.0,
                width: Some(25.6),
                height: Some(25.6),
                ..BASE
            },
            ButtonClass::CloseGlyph => ClassStyle {
                css: "Modal close glyph",
                disabled_opacity: 0.45,
                ..GLYPH
            },
            ButtonClass::CloseGlyphSmall => ClassStyle {
                css: "Popover and inspector close glyph",
                hover: skin(CLEAR, CLEAR, o(0xffffff)),
                active: skin(CLEAR, CLEAR, o(0xffffff)),
                font: 1.1,
                ..GLYPH
            },
            ButtonClass::CloseGlyphTiny => ClassStyle {
                css: "Picker close glyph",
                hover: skin(CLEAR, CLEAR, o(0xffffff)),
                active: skin(CLEAR, CLEAR, o(0xffffff)),
                font: 1.0,
                ..GLYPH
            },
            ButtonClass::RemoveGlyph => ClassStyle {
                css: "Boss type remove / instance delete glyph",
                rest: skin(CLEAR, CLEAR, o(0x666666)),
                hover: skin(o(0x3a1f1f), CLEAR, o(0xff8888)),
                active: skin(o(0x3a1f1f), CLEAR, o(0xff8888)),
                disabled: skin(CLEAR, CLEAR, o(0x666666)),
                pad_x: 0.35,
                pad_y: 0.2,
                font: 1.0,
                line_height: 1.0,
                radius: 2.0,
                hover_when_disabled: true,
                not_allowed_when_disabled: false,
                ..BASE
            },
            ButtonClass::BossTypeChevron => ClassStyle {
                css: "Boss ability type chevron",
                rest: skin(o(0x1a1a1a), o(0x4a4a4a), o(0xcccccc)),
                hover: skin(o(0x2f2f2f), o(0x7a7a7a), o(0xffffff)),
                active: skin(o(0x2f2f2f), o(0x7a7a7a), o(0xffffff)),
                disabled: skin(o(0x1a1a1a), o(0x4a4a4a), o(0xcccccc)),
                pad_x: 0.4,
                pad_y: 0.2,
                font: 0.85,
                line_height: 1.0,
                radius: 3.0,
                border_w: 1.0,
                not_allowed_when_disabled: false,
                ..BASE
            },
            ButtonClass::PhaseRowDelete => ClassStyle {
                css: "Phase row delete glyph",
                rest: skin(CLEAR, CLEAR, o(0x888888)),
                hover: skin(CLEAR, CLEAR, o(0xff8888)),
                active: skin(CLEAR, CLEAR, o(0xff8888)),
                disabled: skin(CLEAR, CLEAR, o(0x444444)),
                font: 1.0,
                ..GLYPH
            },
            ButtonClass::AbilityColorsClear => ClassStyle {
                css: "Ability-colors clear glyph",
                disabled: skin(CLEAR, CLEAR, o(0x444444)),
                font: 1.1,
                not_allowed_when_disabled: false,
                ..GLYPH
            },
            ButtonClass::SlotVisibility => ClassStyle {
                css: "Slot visibility toggle",
                rest: skin(0x00000059, 0xffffff26, o(0xf0f0f0)),
                hover: skin(0x0000008c, 0xffffff26, o(0xf0f0f0)),
                active: skin(0x0000008c, 0xffffff26, o(0xf0f0f0)),
                disabled: skin(0x00000059, 0xffffff26, o(0xf0f0f0)),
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
    fn every_class_has_a_selector_and_sane_values() {
        for class in ButtonClass::ALL {
            let s = class.style();
            assert!(!s.css.is_empty(), "{class:?}");
            assert!(s.font > 0.0 && s.line_height >= 0.0, "{class:?}");
        }
        // Spot checks.
        let primary = ButtonClass::FormPrimary.style();
        assert_eq!(primary.rest.bg, 0x44aa88ff);
        assert_eq!(primary.disabled.bg, 0x333333ff);
        assert_eq!(ButtonClass::DangerConfirm.style().hover.border, 0x884444ff);
        assert_eq!(ButtonClass::ZoomButton.style().width, Some(24.0));
    }
}
