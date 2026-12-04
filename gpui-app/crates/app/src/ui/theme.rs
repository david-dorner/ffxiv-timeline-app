//! Colour and size constants (dark theme only).
//!
//! Every recurring value has exactly one name here. Widgets and screens must use
//! these names instead of literal hex values. The light variant of the timeline
//! canvas is NOT modelled here.

use std::time::Duration;

use gpui::{hsla, px, App, Hsla, Pixels, Rgba};
use gpui_base::motion::{Easing, ReducedMotion, Transition};
use gpui_component::{scroll::ScrollbarMode, Theme, ThemeMode};

// ─── Colour helpers ──────────────────────────────────────────────────────────

/// `0xRRGGBB` to an opaque colour; `#4a8` is `rgb_hex(0x44aa88)`.
pub fn rgb_hex(hex: u32) -> Hsla {
    gpui::rgb(hex).into()
}

/// `0xRRGGBBAA` to a colour with alpha.
pub fn rgba_hex(hex: u32) -> Hsla {
    gpui::rgba(hex).into()
}

/// White (`0xffffff`) or black (`0x000000`) at the given alpha (the
/// `rgba(255,255,255,a)` / `rgba(0,0,0,a)` overlays).
pub fn white_a(alpha: f32) -> Hsla {
    hsla(0., 0., 1., alpha)
}

/// See [`white_a`].
pub fn black_a(alpha: f32) -> Hsla {
    hsla(0., 0., 0., alpha)
}

/// Parses a hex colour string: `#rgb`, `#rrggbb` or `#rrggbbaa` (leading `#`
/// optional, case-insensitive, surrounding whitespace ignored).
pub fn parse_hex_color(input: &str) -> Option<Hsla> {
    let s = input.trim().trim_start_matches('#');
    if !s.is_ascii() {
        return None;
    }
    let digit = |c: &str| u32::from_str_radix(c, 16).ok();
    let (r, g, b, a) = match s.len() {
        3 => {
            let d = |i: usize| digit(&s[i..=i]).map(|v| v * 17);
            (d(0)?, d(1)?, d(2)?, 255)
        }
        6 | 8 => {
            let d = |i: usize| digit(&s[i..i + 2]);
            let a = if s.len() == 8 { d(6)? } else { 255 };
            (d(0)?, d(2)?, d(4)?, a)
        }
        _ => return None,
    };
    let rgba = Rgba {
        r: r as f32 / 255.,
        g: g as f32 / 255.,
        b: b as f32 / 255.,
        a: a as f32 / 255.,
    };
    Some(rgba.into())
}

/// Formats a colour as lowercase `#rrggbb` (alpha is dropped).
pub fn to_hex_color(color: Hsla) -> String {
    let rgba: Rgba = color.into();
    let channel = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        channel(rgba.r),
        channel(rgba.g),
        channel(rgba.b)
    )
}

// ─── Typography ──────────────────────────────────────────────────────────────

/// The UI font family (the system UI font; Segoe UI on Windows). Set it once on the root view with
/// `.font_family(theme::FONT_FAMILY)`; every widget inherits it.
#[cfg(target_os = "windows")]
pub const FONT_FAMILY: &str = "Segoe UI";
#[cfg(target_os = "macos")]
pub const FONT_FAMILY: &str = ".SystemUIFont";
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub const FONT_FAMILY: &str = "Noto Sans";

/// Monospace family (Consolas), used for key caps in help.
pub const FONT_MONO: &str = "Consolas";

/// The normal line height of Segoe UI at 16px (21px) as a multiple of the font size.
/// GPUI's default line height is 1.618, so the root sets this (see `ui::app_root`).
pub const LINE_NORMAL: f32 = 21.0 / 16.0;

/// The normal line height of Segoe UI at `font_px`: ascent (2210/2048 em)
/// and descent (514/2048 em) are each rounded to whole pixels and added, e.g. 21px at
/// 16px, 17px at 12.8px, 20px at 14.4px.
pub fn line_normal(font_px: f32) -> Pixels {
    px((font_px * 2210.0 / 2048.0).round() + (font_px * 514.0 / 2048.0).round())
}

/// A line height: `multiple == 0.0` is the normal line height (see [`line_normal`]),
/// anything else is the unitless multiple. `font_rem` is the element's font size in rem.
pub fn line_height(multiple: f32, font_rem: f32) -> gpui::DefiniteLength {
    if multiple == 0.0 {
        line_normal(font_rem * REM).into()
    } else {
        gpui::relative(multiple)
    }
}

/// The root font size in px: 1rem.
pub const REM: f32 = 16.0;

/// `rem(0.8)` is `0.8rem` in logical pixels.
pub fn rem(value: f32) -> Pixels {
    px(REM * value)
}

/// 0.65rem: tiny captions, HP prefix.
pub fn fs_tiny() -> Pixels {
    rem(0.65)
}
/// 0.72rem: small controls (toggle, hints, timecodes in dense rows).
pub fn fs_xs() -> Pixels {
    rem(0.72)
}
/// 0.8rem: inspector text, menu items, toolbar buttons (toolbar uses 0.78rem).
pub fn fs_sm() -> Pixels {
    rem(0.8)
}
/// 1rem: the base size (wizard fields, primary buttons).
pub fn fs_base() -> Pixels {
    rem(1.0)
}

// ─── Backgrounds ─────────────────────────────────────────────────────────────

/// `#1a1a1a`: app background, menu bar, form field background.
pub const BG_APP: u32 = 0x1a1a1a;
/// `#222`: modal panel, menus, popover panels.
pub const BG_PANEL: u32 = 0x222222;
/// `#1c1c1c`: popover body, list rows.
pub const BG_POPOVER: u32 = 0x1c1c1c;
/// `#181818`: roster panel strip.
pub const BG_STRIP: u32 = 0x181818;
/// `#1e1e1e`: secondary surface button.
pub const BG_SURFACE: u32 = 0x1e1e1e;
/// `#141414`: dense inline field (timecode).
pub const BG_FIELD_DENSE: u32 = 0x141414;
/// `#2a2a2a`: button / toggle background; also an empty (unset) slot.
pub const BG_BUTTON: u32 = 0x2a2a2a;
/// `#353535`: button / toggle hover.
pub const BG_BUTTON_HOVER: u32 = 0x353535;
/// `#232323`: button pressed.
pub const BG_BUTTON_ACTIVE: u32 = 0x232323;
/// `#242424`: tile hover.
pub const BG_TILE_HOVER: u32 = 0x242424;
/// `#2f3f4a`: highlighted menu / list item.
pub const BG_MENU_HOVER: u32 = 0x2f3f4a;
/// `#1f2a35`: selected row tint.
pub const BG_SELECTED: u32 = 0x1f2a35;
/// `#333`: disabled primary button background, missing-icon placeholder.
pub const BG_DISABLED: u32 = 0x333333;

// ─── Borders ─────────────────────────────────────────────────────────────────

/// `#333`: panel / divider border.
pub const BORDER: u32 = 0x333333;
/// `#3a3a3a`: menu panel border, dense field border, toolbar divider.
pub const BORDER_SUBTLE: u32 = 0x3a3a3a;
/// `#3d3d3d`: secondary button border.
pub const BORDER_SURFACE: u32 = 0x3d3d3d;
/// `#444`: form field border.
pub const BORDER_FIELD: u32 = 0x444444;
/// `#454545`: toolbar button border.
pub const BORDER_BUTTON: u32 = 0x454545;
/// `#5a5a5a`: toolbar button hover border.
pub const BORDER_BUTTON_HOVER: u32 = 0x5a5a5a;
/// `#555`: placeholder dashed border, tile hover border.
pub const BORDER_STRONG: u32 = 0x555555;

// ─── Text ────────────────────────────────────────────────────────────────────

/// `#e0e0e0`: default text.
pub const TEXT: u32 = 0xe0e0e0;
/// `#d7d7d7`: toolbar button text.
pub const TEXT_BUTTON: u32 = 0xd7d7d7;
/// `#cfcfcf`: secondary button text.
pub const TEXT_SECONDARY: u32 = 0xcfcfcf;
/// `#ccc`: labels, list text.
pub const TEXT_LABEL: u32 = 0xcccccc;
/// `#aaa`: field captions.
pub const TEXT_CAPTION: u32 = 0xaaaaaa;
/// `#888`: hints and muted text.
pub const TEXT_MUTED: u32 = 0x888888;
/// `#666`: faint text (empty slot, delete glyph).
pub const TEXT_FAINT: u32 = 0x666666;
/// `#555`: disabled menu items.
pub const TEXT_DISABLED: u32 = 0x555555;
/// `#6a6a6a`: disabled export rows.
pub const TEXT_DISABLED_ROW: u32 = 0x6a6a6a;
/// `#fff`: emphasised text / hover on close glyphs.
pub const TEXT_STRONG: u32 = 0xffffff;
/// `#eaf4ff`: toolbar button text on hover.
pub const TEXT_HOVER: u32 = 0xeaf4ff;
/// `#cfe6ff`: text on a highlighted menu item.
pub const TEXT_MENU_HOVER: u32 = 0xcfe6ff;
/// `#9cf`: link text.
pub const TEXT_LINK: u32 = 0x99ccff;
/// `#111`: text on the green primary button.
pub const TEXT_ON_ACCENT: u32 = 0x111111;
/// `#8aa`: the wizard's add-button label.
pub const TEXT_WIZARD_ADD: u32 = 0x88aaaa;
/// The rule above the wizard's actions.
pub const BORDER_WIZARD_RULE: u32 = 0x303030;

// ─── Accent, selection, status ───────────────────────────────────────────────

/// `#4a8`: the green accent (primary buttons, hover borders).
pub const ACCENT: u32 = 0x44aa88;
/// `#9fe0c4`: light accent text.
pub const ACCENT_TEXT: u32 = 0x9fe0c4;
/// `#232a27`: accent hover background.
pub const ACCENT_HOVER_BG: u32 = 0x232a27;
/// `#2d4d3f`: accent-tinted button background.
pub const ACCENT_BG: u32 = 0x2d4d3f;
/// `#5a8`: keyboard focus outline on toolbar / menu controls.
pub const ACCENT_FOCUS: u32 = 0x55aa88;
/// `#6cf`: the selection blue (focused inputs, selected rows and chips).
pub const SELECTION: u32 = 0x66ccff;
/// `#6db3f2`: secondary selection blue (selected simple-grid rows).
pub const SELECTION_ALT: u32 = 0x6db3f2;
/// `#3a5a7a`: dashed blue guide border.
pub const SELECTION_BORDER: u32 = 0x3a5a7a;
/// `#d33`: invalid border on HP fields.
pub const DANGER: u32 = 0xdd3333;
/// `#c66`: invalid border in modals.
pub const DANGER_BORDER: u32 = 0xcc6666;
/// `#e44`: invalid border on dense timecode fields.
pub const DANGER_DENSE: u32 = 0xee4444;
/// `#f88`: invalid / error text.
pub const DANGER_TEXT: u32 = 0xff8888;
/// `#ffb4b4`: invalid text on HP fields.
pub const DANGER_TEXT_SOFT: u32 = 0xffb4b4;
/// `#f0a9a9`: destructive button hover text.
pub const DANGER_HOVER_TEXT: u32 = 0xf0a9a9;
/// `#3a1f1f`: danger tinted background.
pub const DANGER_BG: u32 = 0x3a1f1f;
/// `#844`: danger tinted border.
pub const DANGER_BG_BORDER: u32 = 0x884444;
/// Wizard error border.
pub const DANGER_ERROR_BORDER: u32 = 0x6a2f2f;
/// Wizard error text.
pub const DANGER_ERROR_TEXT: u32 = 0xf3b9b9;
/// `#fa3`: warning / caution (conflict glyph, needs-target).
pub const WARNING: u32 = 0xffaa33;
/// `#ecc163` / `#dca743`: the gold Export button gradient (top, bottom).
pub const GOLD_TOP: u32 = 0xecc163;
/// See [`GOLD_TOP`].
pub const GOLD_BOTTOM: u32 = 0xdca743;
/// `#d4a544`: export menu glyph colour.
pub const GOLD_GLYPH: u32 = 0xd4a544;

// ─── Role colours ────────────────────────────────────────────────────────────

/// Tank lane / roster tint.
pub const ROLE_TANK: u32 = 0x2d3a80;
/// Healer lane / roster tint.
pub const ROLE_HEALER: u32 = 0x346624;
/// Unset slot.
pub const ROLE_UNSET: u32 = 0x2a2a2a;

// ─── Overlay, selection and sizes ────────────────────────────────────────────

/// `rgba(0,0,0,0.6)`: modal backdrop.
pub fn backdrop() -> Hsla {
    black_a(0.6)
}

/// Text selection highlight inside text fields (`#6cf` at 30%).
pub fn text_selection() -> Hsla {
    rgb_hex(SELECTION).opacity(0.30)
}

/// Toolbar toggle height.
pub const TOGGLE_HEIGHT: f32 = 24.0;
/// Corner radius of buttons, panels and fields (3, 4, 5, 6 or 8).
pub const RADIUS_SM: f32 = 3.0;
/// 4px radius: form fields, menu items.
pub const RADIUS_MD: f32 = 4.0;
/// 5px radius: toolbar buttons.
pub const RADIUS_LG: f32 = 5.0;
/// 8px radius: modal panels.
pub const RADIUS_PANEL: f32 = 8.0;

/// `#bbb`: icon-only menu bar button.
pub const TEXT_ICON: u32 = 0xbbbbbb;
/// `#9a9a9a`: quiet destructive button text.
pub const TEXT_QUIET: u32 = 0x9a9a9a;
/// `#ddd`: toggle / menu trigger text.
pub const TEXT_TOGGLE: u32 = 0xdddddd;

// ─── Simple grid (including the row-size slider and the add row) ─────────────

/// Row hover fill.
pub const GRID_ROW_HOVER_BG: u32 = 0x232323;
/// The opaque colour the lane tint is mixed into on a hovered row.
pub const GRID_CELL_HOVER_BASE: u32 = 0x2b2b2b;
/// Ability name text.
pub const GRID_NAME_TEXT: u32 = 0xeeeeee;
/// Phase header fill.
pub const GRID_PHASE_HEAD_BG: u32 = 0x242424;
/// Phase header top rule and table header bottom rule.
pub const GRID_RULE: u32 = 0x444444;
/// Slot label text.
pub const GRID_SLOT_TEXT: u32 = 0xcccccc;
/// Empty-state text (empty row, empty picker).
pub const GRID_EMPTY_TEXT: u32 = 0x777777;
/// The chip remove badge.
pub const GRID_CHIP_REMOVE_BG: u32 = 0xc0392b;
/// Dashed outline of a gated chip.
pub const GRID_CHIP_GATED_OUTLINE: u32 = 0x888888;
/// Picker border.
pub const GRID_PICKER_BORDER: u32 = 0x555555;
/// Picker item hover fill.
pub const GRID_PICKER_ITEM_HOVER: u32 = 0x2f2f2f;
/// Picker availability reason text (`#c98`).
pub const GRID_PICKER_REASON: u32 = 0xcc9988;
/// Keyboard-focus outline of a cell's add button.
pub const GRID_CELL_ADD_FOCUS: u32 = 0x666666;
/// Add-row submit button: fill, border and hover fill.
pub const ADDROW_SUBMIT_BG: u32 = 0x2f5d8a;
/// See [`ADDROW_SUBMIT_BG`].
pub const ADDROW_SUBMIT_BORDER: u32 = 0x3d6fa0;
/// See [`ADDROW_SUBMIT_BG`].
pub const ADDROW_SUBMIT_HOVER: u32 = 0x366aa0;
/// Row-size slider: thumb and filled track.
pub const SLIDER_ACCENT: u32 = 0x888888;
/// Row-size slider unfilled track.
pub const SLIDER_TRACK: u32 = 0x3b3b3b;
/// Row-size slider track outline.
pub const SLIDER_TRACK_BORDER: u32 = 0x858585;

/// Alternate row fill in the fixed columns: `rgba(255,255,255,.03)`.
pub fn grid_row_alt_bg() -> Hsla {
    white_a(0.03)
}
/// Selected row fill in the fixed columns: `rgba(109,179,242,.12)`.
pub fn grid_row_selected_bg() -> Hsla {
    rgb_hex(SELECTION_ALT).opacity(0.12)
}
/// Body cell bottom rule `rgba(255,255,255,.11)`.
pub fn grid_cell_rule() -> Hsla {
    white_a(0.11)
}
/// Lane left rule `rgba(255,255,255,.1)` (body cells and the filler).
pub fn grid_lane_rule() -> Hsla {
    white_a(0.1)
}
/// Damage column right rule `rgba(255,255,255,.2)`.
pub fn grid_data_rule() -> Hsla {
    white_a(0.2)
}
/// Slot header cell left rule `rgba(0,0,0,.28)`.
pub fn grid_head_lane_rule() -> Hsla {
    black_a(0.28)
}
/// Picker shadow colour `rgba(0,0,0,.5)`.
pub fn grid_picker_shadow() -> Hsla {
    black_a(0.5)
}
/// Placement slot hover fill: `#6db3f2` at 25%.
pub fn grid_placement_hover_bg() -> Hsla {
    rgb_hex(SELECTION_ALT).opacity(0.25)
}

// Right sidebar (mit inspector, boss inspector, conflicts, mit reference detail).
/// `#7dc4a0`: mitigation reference effect text.
pub const MIT_EFFECT: u32 = 0x7dc4a0;
/// `#2a2a2a`: divider above the inspector sections.
pub const INSPECTOR_RULE: u32 = 0x2a2a2a;
/// `#999`: inspector meta lines, conflict detail.
pub const TEXT_SUBTLE: u32 = 0x999999;
/// `#777`: italic empty-state lines.
pub const TEXT_EMPTY: u32 = 0x777777;
/// `#eee`: inspector / conflict titles.
pub const TEXT_BRIGHT: u32 = 0xeeeeee;
/// `#e0b34a`: boss inspector badge.
pub const TEXT_UNTARGETABLE: u32 = 0xe0b34a;
/// `#262626`: boss inspector mitigation row hover.
pub const BG_ROW_HOVER: u32 = 0x262626;
/// `#ff8080`: child slot remove button hover text.
pub const TEXT_REMOVE_HOVER: u32 = 0xff8080;
/// `#8fd8ff`: child slot add button hover text.
pub const TEXT_ADD_HOVER: u32 = 0x8fd8ff;
/// `#c33`: conflicts badge.
pub const BADGE_BG: u32 = 0xcc3333;
/// `#2a4`: conflicts badge fill when there are no conflicts.
pub const BADGE_ZERO_BG: u32 = 0x22aa44;
/// `#061`: conflicts badge text when there are no conflicts.
pub const BADGE_ZERO_TEXT: u32 = 0x006611;
/// `#232323`: conflict row.
pub const BG_CONFLICT_ROW: u32 = 0x232323;
/// `#2c2c2c`: number-input spin button block.
pub const SPIN_BUTTON_BG: u32 = 0x2c2c2c;
/// `#9f9f9f`: the up / down triangles of the spin button.
pub const SPIN_BUTTON_ARROW: u32 = 0x9f9f9f;

// ─── Settings modals (job defaults, ability colours, mit lanes, help) ────────

/// The normal line height of Consolas as a multiple of the font size (15px at 0.8rem):
/// the help modal's key caps.
pub const LINE_MONO: f32 = 15.0 / 12.8;
/// `#2c2c2c`: mit-lane job hover.
pub const BG_JOB_NAV_HOVER: u32 = 0x2c2c2c;
/// `#2f3a36`: mit-lane job selected.
pub const BG_JOB_NAV_SELECTED: u32 = 0x2f3a36;
/// `#7a7a7a`: mit-lane row eye icon while the row is hidden.
pub const TEXT_EYE_HIDDEN: u32 = 0x7a7a7a;
/// `#99c8ff`: a checked radio.
pub const RADIO_CHECKED: u32 = 0x99c8ff;
/// `#b3d6ff`: a checked radio under the pointer (estimate).
pub const RADIO_CHECKED_HOVER: u32 = 0xb3d6ff;
/// `#a8a8a8`: an unchecked radio's border under the pointer (estimate).
pub const RADIO_BORDER_HOVER: u32 = 0xa8a8a8;

// ─── Transitions ─────────────────────────────────────────────────────────────
// Everything not listed here changes instantly; do not animate it.
// Each constant is a duration in milliseconds; build the animation with the
// `transition_*` functions (they return the kit's
// `gpui_base::motion::Transition`, sampled with `gpui_base::motion::transition`).

/// Toolbar button: background, border colour, text colour and shadow, 120ms ease.
pub const TOOLBAR_BTN_MS: u64 = 120;
/// Export button chevron flip: 120ms ease.
pub const EXPORT_CHEVRON_MS: u64 = 120;
/// Wizard open button: border colour, background and text colour, 0.15s ease.
pub const SURFACE_BTN_MS: u64 = 150;
/// Wizard add button: scale, 0.12s ease.
pub const ADD_BTN_TRANSFORM_MS: u64 = 120;
/// Wizard add button: shadow and background, 0.18s ease.
pub const ADD_BTN_COLOR_MS: u64 = 180;
/// Roster slot remove hint: opacity, 0.1s ease.
pub const REMOVE_HINT_MS: u64 = 100;
/// Roster slot hover glyph and reorder handle: opacity, 80ms ease-in-out.
pub const HOVER_REVEAL_MS: u64 = 80;
/// Mit bar and simple-grid row flash: 1.2s ease-out, played once.
/// Keyframes: 0% and 100% shadow alpha 0, 30% peak (mit bar: a 4px ring of
/// `rgba(255,220,80,.75)`; grid row: an inset `rgba(255,220,80,.28)` tint).
pub const FLASH_MS: u64 = 1200;
/// Peak of the flash keyframes at 30% of the duration.
pub const FLASH_PEAK_AT: f32 = 0.30;
/// `rgba(255,220,80,1)` base colour of the flash.
pub const FLASH_COLOR: u32 = 0xffdc50;

fn css(ms: u64, easing: Easing) -> Transition {
    Transition::new(Duration::from_millis(ms))
        .easing(easing)
        .reduced_motion(ReducedMotion::Continue)
}

/// Toolbar button colours: 120ms `ease`.
pub fn transition_toolbar_btn() -> Transition {
    css(TOOLBAR_BTN_MS, Easing::Ease)
}
/// Export chevron flip: 120ms `ease`.
pub fn transition_export_chevron() -> Transition {
    css(EXPORT_CHEVRON_MS, Easing::Ease)
}
/// Wizard open button colours: 150ms `ease`.
pub fn transition_surface_btn() -> Transition {
    css(SURFACE_BTN_MS, Easing::Ease)
}
/// Wizard add button scale: 120ms `ease`.
pub fn transition_add_btn_transform() -> Transition {
    css(ADD_BTN_TRANSFORM_MS, Easing::Ease)
}
/// Wizard add button shadow/background: 180ms `ease`.
pub fn transition_add_btn_color() -> Transition {
    css(ADD_BTN_COLOR_MS, Easing::Ease)
}
/// Remove hint opacity: 100ms `ease`.
pub fn transition_remove_hint() -> Transition {
    css(REMOVE_HINT_MS, Easing::Ease)
}
/// Hover glyph / reorder handle opacity: 80ms `ease-in-out`.
pub fn transition_hover_reveal() -> Transition {
    css(HOVER_REVEAL_MS, Easing::EaseInOut)
}

// ─── Kit theme ───────────────────────────────────────────────────────────────

/// Applies the app's look to the gpui-component theme. Call once at
/// startup after `gpui_component::init` (`ui::init` does both). Per-component
/// differences the theme cannot express are handled by the wrappers in
/// `ui::controls` / `ui::fields`.
pub fn install(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |t| {
        let c = &mut t.colors;
        // Surfaces.
        c.background = rgb_hex(BG_APP);
        c.foreground = rgb_hex(TEXT);
        c.border = rgb_hex(BORDER);
        c.input = rgb_hex(BORDER_FIELD);
        c.popover = rgb_hex(BG_PANEL);
        c.popover_foreground = rgb_hex(TEXT);
        c.muted = rgb_hex(BG_BUTTON);
        c.muted_foreground = rgb_hex(TEXT_MUTED);
        c.overlay = backdrop();
        c.caret = rgb_hex(TEXT);
        c.selection = text_selection();
        // Menu / list hover.
        c.accent = rgb_hex(BG_MENU_HOVER);
        c.accent_foreground = rgb_hex(TEXT_MENU_HOVER);
        c.list = rgb_hex(BG_PANEL);
        c.list_hover = rgb_hex(BG_MENU_HOVER);
        c.list_active = rgb_hex(BG_SELECTED);
        c.list_active_border = rgb_hex(SELECTION_BORDER);
        c.list_even = rgb_hex(BG_PANEL);
        c.list_head = rgb_hex(BG_PANEL);
        c.table = rgb_hex(BG_APP);
        c.table_even = rgb_hex(BG_APP);
        c.table_head = rgb_hex(BG_SURFACE);
        c.table_head_foreground = rgb_hex(TEXT_CAPTION);
        c.table_hover = rgb_hex(BG_TILE_HOVER);
        c.table_active = rgb_hex(BG_SELECTED);
        c.table_active_border = rgb_hex(SELECTION_BORDER);
        c.table_row_border = rgb_hex(BORDER);
        c.title_bar = rgb_hex(BG_APP);
        c.title_bar_border = rgb_hex(BORDER);
        // Focus ring (accent green on toolbar buttons).
        c.ring = rgb_hex(ACCENT_FOCUS);
        c.link = rgb_hex(TEXT_LINK);
        c.link_hover = rgb_hex(TEXT_LINK);
        c.link_active = rgb_hex(TEXT_LINK);
        // Default button = toolbar button.
        c.button = rgb_hex(BG_BUTTON);
        c.button_hover = rgb_hex(BG_BUTTON_HOVER);
        c.button_active = rgb_hex(BG_BUTTON_ACTIVE);
        c.button_foreground = rgb_hex(TEXT_BUTTON);
        c.secondary = rgb_hex(BG_BUTTON);
        c.secondary_hover = rgb_hex(BG_BUTTON_HOVER);
        c.secondary_active = rgb_hex(BG_BUTTON_ACTIVE);
        c.secondary_foreground = rgb_hex(TEXT_BUTTON);
        c.button_secondary = rgb_hex(BG_BUTTON);
        c.button_secondary_hover = rgb_hex(BG_BUTTON_HOVER);
        c.button_secondary_active = rgb_hex(BG_BUTTON_ACTIVE);
        c.button_secondary_foreground = rgb_hex(TEXT_BUTTON);
        // Primary = modal submit button (green, no hover change).
        c.primary = rgb_hex(ACCENT);
        c.primary_hover = rgb_hex(ACCENT);
        c.primary_active = rgb_hex(ACCENT);
        c.primary_foreground = rgb_hex(TEXT_ON_ACCENT);
        c.button_primary = rgb_hex(ACCENT);
        c.button_primary_hover = rgb_hex(ACCENT);
        c.button_primary_active = rgb_hex(ACCENT);
        c.button_primary_foreground = rgb_hex(TEXT_ON_ACCENT);
        // Danger = clear-timeline confirm button (#5a2424 / #6a2828, text #fcc).
        c.danger = rgb_hex(DANGER);
        c.danger_hover = rgb_hex(DANGER);
        c.danger_active = rgb_hex(DANGER);
        c.danger_foreground = rgb_hex(0xffcccc);
        c.button_danger = rgb_hex(0x5a2424);
        c.button_danger_hover = rgb_hex(0x6a2828);
        c.button_danger_active = rgb_hex(0x5a2424);
        c.button_danger_foreground = rgb_hex(0xffcccc);
        c.warning = rgb_hex(WARNING);
        c.success = rgb_hex(ACCENT);
        c.info = rgb_hex(SELECTION);
        // Scrollbars (dark, always visible).
        c.scrollbar = rgb_hex(BG_APP);
        c.scrollbar_thumb = rgb_hex(0x555555);
        c.scrollbar_thumb_hover = rgb_hex(0x777777);
        // Checkbox / switch accents follow `primary`.
        c.switch = rgb_hex(BORDER_STRONG);
        c.switch_thumb = rgb_hex(TEXT_STRONG);
        c.slider_bar = rgb_hex(0x888888);
        c.slider_thumb = rgb_hex(0x888888);
        // Typography and geometry.
        t.font_family = FONT_FAMILY.into();
        t.mono_font_family = FONT_MONO.into();
        t.font_size = px(REM);
        t.radius = px(RADIUS_SM);
        t.radius_lg = px(RADIUS_PANEL);
        t.shadow = false;
        t.focus_ring = true;
        t.scrollbar_mode = ScrollbarMode::Always;
    });
    install_scrollbars(cx);
}

/// The dark scrollbar: a 15px track `#2c2c2c`, the thumb `#9f9f9f` 9px wide with a
/// 3px inset and fully rounded ends. The hover / pressed thumb colours are
/// estimates. The arrow buttons and the corner are drawn by `ui::scrollbar`; the
/// layout reservation (the kit scrollbar overlays the content) is the caller's.
pub const SCROLLBAR_WIDTH: f32 = 15.0;
/// Track colour of the dark scrollbar.
pub const SCROLLBAR_TRACK: u32 = 0x2c2c2c;
/// Thumb colour at rest.
pub const SCROLLBAR_THUMB: u32 = 0x9f9f9f;
/// Thumb colour while hovered (estimate).
pub const SCROLLBAR_THUMB_HOVER: u32 = 0xbdbdbd;
/// Thumb colour while dragged (estimate).
pub const SCROLLBAR_THUMB_ACTIVE: u32 = 0xd6d6d6;

// ─── Left panels (Phases panel, Boss ability panel) ──────────────────────────

/// `1px solid #353535`: the panel header rule and the phase row border.
pub const BORDER_PANEL_RULE: u32 = 0x353535;
/// Phase row background.
pub const BG_PHASE_ROW: u32 = 0x232323;
/// Collapsed boss type entry hover background.
pub const BG_ENTRY_HOVER: u32 = 0x333333;
/// Collapsed boss type entry hover border.
pub const BORDER_ENTRY_HOVER: u32 = 0x6a6a6a;
/// Boss instance phase header bottom rule.
pub const BORDER_PHASE_GROUP: u32 = 0x2a3a4a;
/// Boss type name text (collapsed and editable).
pub const TEXT_TYPE_NAME: u32 = 0xf0f0f0;

fn install_scrollbars(cx: &mut App) {
    use gpui_base::{ScrollbarStyles, ScrollbarTheme};
    let track = rgb_hex(SCROLLBAR_TRACK);
    let styles = ScrollbarStyles::default()
        .track(|s| s.bg(track).width(px(SCROLLBAR_WIDTH)))
        .track_hover(|s| s.bg(track).width(px(SCROLLBAR_WIDTH)))
        .track_active(|s| s.bg(track).width(px(SCROLLBAR_WIDTH)))
        .thumb(|s| {
            s.bg(rgb_hex(SCROLLBAR_THUMB))
                .width(px(9.))
                .inset(px(3.))
                .radius(px(4.5))
                .min_length(px(24.))
        })
        .thumb_hover(|s| {
            s.bg(rgb_hex(SCROLLBAR_THUMB_HOVER))
                .width(px(9.))
                .inset(px(3.))
                .radius(px(4.5))
        })
        .thumb_active(|s| {
            s.bg(rgb_hex(SCROLLBAR_THUMB_ACTIVE))
                .width(px(9.))
                .inset(px(3.))
                .radius(px(4.5))
        });
    let base = gpui_base::Theme::global_mut(cx);
    let (mode, motion) = (base.scrollbar.mode(), base.scrollbar.motion());
    base.scrollbar = ScrollbarTheme::new()
        .with_mode(mode)
        .with_motion(motion)
        .with_styles(styles);
}

// ─── Share / Image export / Update notice / Export menu ──────────────────────

/// The dark radio button (the Share modal's Attribution group): fill and ring.
pub const RADIO_FILL: u32 = 0x3b3b3b;
pub const RADIO_BORDER: u32 = 0x858585;
/// Glyph of a disabled export menu row.
pub const EXPORT_GLYPH_DISABLED: u32 = 0x5a5340;
/// Export menu badge: text, border and fill (`rgba(212, 165, 68, 0.08)`, as RRGGBBAA).
pub const EXPORT_BADGE_TEXT: u32 = 0xb89042;
pub const EXPORT_BADGE_BORDER: u32 = 0x5a4a26;
pub const EXPORT_BADGE_BG: u32 = 0xd4a54414;
/// `#8c8`: image-export status (success).
pub const STATUS_OK: u32 = 0x88cc88;
/// `#e57373`: share count over the limit, image-export status (error).
pub const STATUS_ERROR: u32 = 0xe57373;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip_every_channel_value() {
        for v in 0..=255u32 {
            for shift in [16, 8, 0] {
                let hex = format!("#{:06x}", v << shift);
                let parsed = parse_hex_color(&hex).expect("parses");
                assert_eq!(to_hex_color(parsed), hex);
            }
        }
    }

    #[test]
    fn parses_short_and_upper_case_forms() {
        assert_eq!(to_hex_color(parse_hex_color("#4A8").unwrap()), "#44aa88");
        assert_eq!(to_hex_color(parse_hex_color(" 4a8 ").unwrap()), "#44aa88");
        assert_eq!(to_hex_color(parse_hex_color("#FFAA33").unwrap()), "#ffaa33");
        assert!(parse_hex_color("#12345").is_none());
        assert!(parse_hex_color("#gggggg").is_none());
        assert!(parse_hex_color("#ééé").is_none());
        assert!(parse_hex_color("").is_none());
    }
}
