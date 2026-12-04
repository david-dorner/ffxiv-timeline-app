//! Colours and fixed sizes of the canvas for the two Timeline appearances (Dark and
//! Light).
//!
//! Lanes read their colours from here so the Light / Dark toggle reaches every row.

use gpui::Hsla;

use crate::ui::theme::{black_a, rgb_hex, rgba_hex, white_a};

/// Width of a lane label (`LANE_LABEL_WIDTH_PX`).
pub const LABEL_WIDTH: f32 = 140.0;
/// Width of the job gutter in the separated chip layouts (`JOB_GUTTER_PX`).
pub const GUTTER_WIDTH: f32 = 28.0;
/// Height of a ruler row (includes the 1px bottom border).
pub const RULER_ROW_HEIGHT: f32 = 28.0;
/// Height of the solid separator below the boss row.
pub const BOSS_ROW_BORDER: f32 = 10.0;
/// Height of a player header row and of a chip section row.
pub const PLAYER_HEADER_ROW_HEIGHT: f32 = 28.0;

/// Paint order of the layers that stay put while the canvas scrolls.
/// Higher values paint on top (they are `deferred` draws, see `frame::StickyLayer`).
pub mod z {
    /// Lane labels and sub-lane labels.
    pub const LABEL: usize = 2;
    /// Job gutters and ruler rows; later siblings win ties.
    pub const GUTTER_RULER: usize = 3;
    /// The boss placement picker.
    pub const BOSS_PICKER: usize = 60;
}

/// Every colour that differs between the appearances, resolved for one of them.
#[derive(Clone, Copy, Debug)]
pub struct CanvasPalette {
    pub light: bool,
    /// Background of the scroll region.
    pub scroll_bg: Hsla,
    /// Bottom border of a lane row.
    pub row_border: Hsla,
    /// Lane label fill, text, right border.
    pub label_bg: Hsla,
    pub label_text: Hsla,
    pub label_border: Hsla,
    /// Ruler label fill; the phase row fill is the same.
    pub ruler_label_bg: Hsla,
    /// Ruler track fill and its bottom border (also the phase row's dashed border).
    pub ruler_track_bg: Hsla,
    pub ruler_track_border: Hsla,
    /// Tick, labelled tick and tick label colours.
    pub tick: Hsla,
    pub tick_labeled: Hsla,
    pub tick_label: Hsla,
    /// Boss label fill and text, Start / End prefix colour.
    pub boss_label_bg: Hsla,
    pub boss_label_text: Hsla,
    pub boss_prefix: Hsla,
    /// Boss name and Start / End field border and fill on hover / focus.
    pub boss_field_border: Hsla,
    pub boss_field_bg: Hsla,
    /// Separator below the boss row.
    pub boss_row_border: Hsla,
    /// Boss pin track fill.
    pub boss_track_bg: Hsla,
    /// Boss label strip fill and bottom border (the same in both appearances).
    pub strip_bg: Hsla,
    pub strip_border: Hsla,
    /// Boss marker label rest fill / text, selected ring, lethal border.
    pub marker_label_bg: Hsla,
    pub marker_label_text: Hsla,
    pub marker_selected_ring: Hsla,
    pub marker_lethal_border: Hsla,
    /// Gridline colour.
    pub gridline: Hsla,
    /// Pre-pull shade and pull line.
    pub pre_pull_shade: Hsla,
    pub pull_line: Hsla,
    /// Phase divider (colour already carries its opacity).
    pub phase_divider: Hsla,
    /// The chip section's 10px border (Top: bottom, Bottom: top); the same in both appearances.
    pub chip_section_border: Hsla,
    /// Job gutter fill and right border, and the phantom gutter on the ruler row.
    pub gutter_bg: Hsla,
    pub gutter_border: Hsla,
    pub phantom_ruler_bg: Hsla,
    // ── player lanes and sub-lanes ──
    /// Player header row bottom border.
    pub player_header_border: Hsla,
    /// Player header track and chip row track (black in both appearances).
    pub player_header_track_bg: Hsla,
    /// Sub-lane bottom border.
    pub sub_lane_border: Hsla,
    /// Sub-lane track fill.
    pub sub_lane_track_bg: Hsla,
    /// Boss-hit guide and lethal boss-hit guide fill.
    pub damage_guide: Hsla,
    pub damage_guide_lethal: Hsla,
    /// Top border (4px) between slot mit groups.
    pub slot_group_border: Hsla,
    /// Mit bar fill shares (active / faint / strong / child) as 0..1.
    pub mit_fill_active: f32,
    pub mit_fill_faint: f32,
    pub mit_fill_strong: f32,
    pub mit_fill_child: f32,
}

impl CanvasPalette {
    pub fn of(light: bool) -> Self {
        if light {
            Self::light()
        } else {
            Self::dark()
        }
    }

    fn dark() -> Self {
        Self {
            light: false,
            scroll_bg: rgb_hex(0x161616),
            row_border: rgb_hex(0x333333),
            label_bg: rgb_hex(0x1c1c1c),
            label_text: rgb_hex(0xcccccc),
            label_border: rgb_hex(0x333333),
            ruler_label_bg: rgb_hex(0x1f1f1f),
            ruler_track_bg: rgb_hex(0x1f1f1f),
            ruler_track_border: rgb_hex(0x333333),
            tick: rgb_hex(0x333333),
            tick_labeled: rgb_hex(0x555555),
            tick_label: rgb_hex(0xffffff),
            boss_label_bg: rgb_hex(0x2a1f15),
            boss_label_text: rgb_hex(0xff8800),
            boss_prefix: rgba_hex(0xff8800bf),
            boss_field_border: rgba_hex(0xff880073),
            boss_field_bg: black_a(0.25),
            boss_row_border: rgb_hex(0x2a1f15),
            boss_track_bg: rgb_hex(0x161616),
            strip_bg: rgb_hex(0x141414),
            strip_border: rgb_hex(0x222222),
            marker_label_bg: rgb_hex(0x2a2a2a),
            marker_label_text: rgb_hex(0xe8e8e8),
            marker_selected_ring: rgb_hex(0x66ccff),
            marker_lethal_border: rgb_hex(0xff5a5a),
            gridline: white_a(0.03),
            pre_pull_shade: rgba_hex(0xffc85a0d),
            pull_line: rgba_hex(0xffc85a73),
            phase_divider: rgb_hex(0xd0d0d0).opacity(0.3),
            chip_section_border: rgb_hex(0x2a1f15),
            gutter_bg: rgb_hex(0x2a2a2a),
            gutter_border: rgb_hex(0x333333),
            phantom_ruler_bg: rgb_hex(0x1f1f1f),
            player_header_border: rgb_hex(0x2a2a2a),
            player_header_track_bg: rgb_hex(0x000000),
            sub_lane_border: rgb_hex(0x242424),
            sub_lane_track_bg: rgb_hex(0x181818),
            damage_guide: rgba_hex(0xffdc7859),
            damage_guide_lethal: rgba_hex(0xff5a5a8c),
            slot_group_border: rgba_hex(0xffffff46),
            mit_fill_active: 0.33,
            mit_fill_faint: 0.16,
            mit_fill_strong: 0.60,
            mit_fill_child: 0.55,
        }
    }

    fn light() -> Self {
        Self {
            light: true,
            scroll_bg: rgb_hex(0xffffff),
            row_border: rgb_hex(0xc4c4c4),
            label_bg: rgb_hex(0xf3f3f3),
            label_text: rgb_hex(0x1a1a1a),
            label_border: rgb_hex(0xd4d4d4),
            ruler_label_bg: rgb_hex(0xececec),
            ruler_track_bg: rgb_hex(0xececec),
            ruler_track_border: rgb_hex(0xd4d4d4),
            tick: rgb_hex(0xc8c8c8),
            tick_labeled: rgb_hex(0x888888),
            tick_label: rgb_hex(0x000000),
            boss_label_bg: rgb_hex(0xf0c47e),
            boss_label_text: rgb_hex(0x663600),
            boss_prefix: rgba_hex(0x663600d9),
            boss_field_border: rgba_hex(0x66360073),
            boss_field_bg: white_a(0.6),
            boss_row_border: rgb_hex(0xe6b262),
            boss_track_bg: rgb_hex(0xffffff),
            strip_bg: rgb_hex(0x141414),
            strip_border: rgb_hex(0x222222),
            marker_label_bg: rgb_hex(0xececec),
            marker_label_text: rgb_hex(0x1f1f1f),
            marker_selected_ring: rgb_hex(0x1565c0),
            marker_lethal_border: rgb_hex(0xc62828),
            gridline: black_a(0.11),
            pre_pull_shade: rgba_hex(0xbe780014),
            pull_line: rgba_hex(0xbe780080),
            phase_divider: rgb_hex(0x1a1a1a).opacity(0.25),
            chip_section_border: rgb_hex(0x2a1f15),
            gutter_bg: rgb_hex(0x2a2a2a),
            gutter_border: rgb_hex(0xd4d4d4),
            phantom_ruler_bg: rgb_hex(0xececec),
            player_header_border: rgb_hex(0xe6e6e6),
            player_header_track_bg: rgb_hex(0x000000),
            sub_lane_border: rgb_hex(0xd6d6d6),
            sub_lane_track_bg: rgb_hex(0xffffff),
            damage_guide: rgba_hex(0xcd7c10a6),
            damage_guide_lethal: rgba_hex(0xce2828b3),
            slot_group_border: rgb_hex(0x333333),
            mit_fill_active: 0.60,
            mit_fill_faint: 0.34,
            mit_fill_strong: 0.82,
            mit_fill_child: 0.78,
        }
    }
}

/// Boss marker colours that do not change with the appearance.
pub mod marker {
    /// Pin fill and glow (4px, `rgba(255,136,0,.5)`).
    pub const PIN: u32 = 0xff8800;
    pub const PIN_GLOW: u32 = 0xff880080;
    /// Lethal pin (`#e44`, glow 6px `rgba(238,68,68,.6)`).
    pub const LETHAL_PIN: u32 = 0xee4444;
    pub const LETHAL_PIN_GLOW: u32 = 0xee444499;
    /// Needs-target pin (`#fa3`, glow 6px `rgba(255,170,51,.7)`), label fill, label text.
    pub const NEEDS_TARGET_PIN: u32 = 0xffaa33;
    pub const NEEDS_TARGET_PIN_GLOW: u32 = 0xffaa33b3;
    pub const NEEDS_TARGET_LABEL_TEXT: u32 = 0x111111;
    /// Leader line strokes (`rgba(255,136,0,.45)`, lethal `rgba(238,68,68,.45)`, needs target `rgba(255,170,51,.55)`).
    pub const LEADER: u32 = 0xff880073;
    pub const LETHAL_LEADER: u32 = 0xee444473;
    pub const NEEDS_TARGET_LEADER: u32 = 0xffaa338c;
}

/// The boss track's hover ghost (a translucent green block).
pub mod ghost {
    pub const FILL: u32 = 0x78dc7838;
    pub const BORDER: u32 = 0x78dc7880;
}

/// Boss placement picker colours (the same in both appearances).
pub mod picker {
    /// Picker fill and border (shadow: 0 4px 16px `rgba(0,0,0,.55)`).
    pub const BG: u32 = 0x1a1a1a;
    pub const BORDER: u32 = 0x555555;
    /// Header text.
    pub const HEADER_TEXT: u32 = 0xcccccc;
    /// Empty-state and meta text.
    pub const MUTED_TEXT: u32 = 0x888888;
    /// Item fill, border, text; hover fill and border.
    pub const ITEM_BG: u32 = 0x222222;
    pub const ITEM_BORDER: u32 = 0x333333;
    pub const ITEM_TEXT: u32 = 0xdddddd;
    pub const ITEM_HOVER_BG: u32 = 0x2c2c2c;
    pub const ITEM_HOVER_BORDER: u32 = 0x555555;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearances_differ_only_where_expected() {
        let (d, l) = (CanvasPalette::of(false), CanvasPalette::of(true));
        assert_ne!(d.scroll_bg, l.scroll_bg);
        assert_eq!(d.strip_bg, l.strip_bg);
        assert_eq!(d.player_header_track_bg, l.player_header_track_bg);
    }
}

// ─── Player lanes, sub-lanes, mit bars, damage chips ─────────────────────────

/// Colours of the player lanes, sub-lane labels, mit bars and damage chips that differ
/// between the Timeline appearances. Values that
/// are the same in both appearances live in the plain modules below.
#[derive(Clone, Copy, Debug)]
pub struct LanePalette {
    /// Opacity of the lane / chip row of an unset slot (`1` in light).
    pub unset_opacity: f32,
    /// Player label text of an assigned slot (`#ccc` in dark, `#ddd` in light).
    pub player_label_text: Hsla,
    /// Chip section row bottom border (`#2a2a2a` in both appearances).
    pub chip_row_border: Hsla,
    /// Active band border.
    pub bar_border: Hsla,
    /// Cooldown stripes (`a`, `b`) and border, also used by shared-cooldown bands.
    pub cooldown_a: Hsla,
    pub cooldown_b: Hsla,
    pub cooldown_border: Hsla,
    /// Held extension right dashed border colour and the solid border.
    pub held_dash: Hsla,
    pub held_border: Hsla,
    /// Resize handle line (rest / hover) colours.
    pub handle: Hsla,
    pub handle_active: Hsla,
    /// Inner execution-zone borders.
    pub zone_inner: Hsla,
    /// Conditional bonus marker glyph colour.
    pub marker: Hsla,
    /// Selected bar border and inset ring; selected child icon outline.
    pub select: Hsla,
    pub select_inset: Hsla,
}

impl LanePalette {
    pub fn of(light: bool) -> Self {
        if light {
            Self {
                unset_opacity: 1.0,
                player_label_text: rgb_hex(0xdddddd),
                chip_row_border: rgb_hex(0x2a2a2a),
                bar_border: black_a(0.25),
                cooldown_a: rgba_hex(0x2d2d2d80),
                cooldown_b: rgba_hex(0x2d2d2d29),
                cooldown_border: rgba_hex(0x2d2d2d8c),
                held_dash: black_a(0.4),
                held_border: black_a(0.14),
                handle: black_a(0.55),
                handle_active: black_a(0.85),
                zone_inner: black_a(0.35),
                marker: black_a(0.75),
                select: rgb_hex(0x1565c0),
                select_inset: rgba_hex(0x1565c066),
            }
        } else {
            Self {
                unset_opacity: 0.55,
                player_label_text: rgb_hex(0xcccccc),
                chip_row_border: rgb_hex(0x2a2a2a),
                bar_border: white_a(0.18),
                cooldown_a: rgba_hex(0xa0a0a038),
                cooldown_b: rgba_hex(0xa0a0a014),
                cooldown_border: rgba_hex(0xa0a0a04d),
                held_dash: white_a(0.4),
                held_border: white_a(0.14),
                handle: white_a(0.55),
                handle_active: white_a(0.9),
                zone_inner: white_a(0.45),
                marker: white_a(0.85),
                select: rgb_hex(0x66ccff),
                select_inset: rgba_hex(0x66ccff66),
            }
        }
    }
}

/// Placement preview (active and cooldown parts); same in both appearances.
pub mod placement_ghost {
    pub const ACTIVE_FILL: u32 = 0x78dc7838;
    pub const ACTIVE_BORDER: u32 = 0x78dc7880;
    pub const COOLDOWN_FILL: u32 = 0xa0a0a029;
    pub const COOLDOWN_BORDER: u32 = 0xa0a0a059;
}

/// Mit bar colours shared by both appearances.
pub mod bar {
    /// Dashed border of a bar that needs a target or is in conflict; unset badge border.
    pub const NEEDS_TARGET: u32 = 0xffaa33;
    /// Zone extension border.
    pub const ZONE_EXTENSION_BORDER: u32 = 0xffffff24;
    pub const BADGE_UNSET_BG: u32 = 0x281900b3;
    pub const BADGE_UNSET_TEXT: u32 = 0xffcc66;
    /// Child remove button fill and hover fill.
    pub const CHILD_X_BG: u32 = 0xee4444;
    pub const CHILD_X_HOVER: u32 = 0xff5a5a;
}

/// Damage chip colours (the chip lane is black in both appearances).
pub mod chip {
    pub const BORDER: u32 = 0x3a8e4f;
    pub const BORDER_LETHAL: u32 = 0xcc3333;
    pub const BORDER_ZERO: u32 = 0xdddddd;
    pub const HP: u32 = 0x7ed094;
    pub const MISSING: u32 = 0xffffff;
    pub const MISSING_LETHAL: u32 = 0xffaaaa;
    pub const SHIELD: u32 = 0xf0a040;
    pub const TEXT: u32 = 0x000000;
    pub const FOCUS: u32 = 0x4aa3ff;
    /// Ring and glow of a chip whose slot carries its HP.
    pub const CARRIED_RING: u32 = 0xc46fe6;
    pub const CARRIED_GLOW: u32 = 0xb25fd6b3;
}
