//! Zoom bounds, tick ladder, lane geometry
//! constants, timecode formatting/parsing and cursor-to-second snapping. Pixel values
//! stay `f64`.

use super::js_format::js_parse_number;
use crate::domain::types::js_round;
use crate::util::{js_number_to_string, js_trim, utf16_len};

// Zoom bounds. DEFAULT_PX_PER_SEC = 12 is the zoom on first launch. The minimum is dynamic
// (viewport_width / fight_duration_sec) and lives in `view_state::ZoomState` -- see
// FALLBACK_MIN_PX_PER_SEC for the bootstrap value before the viewport is measured.
// MAX gives ~80px per second for sub-second placement work.
pub const FALLBACK_MIN_PX_PER_SEC: f64 = 1.0;
pub const MAX_PX_PER_SEC: f64 = 80.0;
pub const DEFAULT_PX_PER_SEC: f64 = 12.0;

// Step factor for header [-] / [+] buttons and per-wheel-notch zoom.
// 1.25 -> 3 clicks ~ 2x, smooth enough to scrub through zoom levels.
pub const ZOOM_BUTTON_FACTOR: f64 = 1.25;
pub const ZOOM_WHEEL_FACTOR: f64 = 1.1;

// Tick ladder. Renderer picks the smallest interval that yields >= MIN_TICK_GAP_PX
// between ticks. Label every Nth tick (next ladder step up) so labels don't crowd.
const TICK_LADDER: [f64; 5] = [1.0, 5.0, 15.0, 30.0, 60.0];
const MIN_TICK_GAP_PX: f64 = 50.0;

pub fn pick_tick_interval_sec(px_per_sec: f64) -> f64 {
    for t in TICK_LADDER {
        if t * px_per_sec >= MIN_TICK_GAP_PX {
            return t;
        }
    }
    TICK_LADDER[TICK_LADDER.len() - 1]
}

pub fn pick_label_interval_sec(tick_interval_sec: f64) -> f64 {
    match TICK_LADDER.iter().position(|&t| t == tick_interval_sec) {
        Some(idx) if idx < TICK_LADDER.len() - 1 => TICK_LADDER[idx + 1],
        _ => tick_interval_sec,
    }
}

/// Clamps a zoom to `[min_px_per_sec, MAX_PX_PER_SEC]`: pass
/// [`FALLBACK_MIN_PX_PER_SEC`] while the viewport is not yet measured.
pub fn clamp_zoom(px_per_sec: f64, min_px_per_sec: f64) -> f64 {
    if !px_per_sec.is_finite() {
        return DEFAULT_PX_PER_SEC.max(min_px_per_sec);
    }
    MAX_PX_PER_SEC.min(min_px_per_sec.max(px_per_sec))
}

// Party-wide HP constant: the domain constant, re-exported instead of duplicated.
pub use crate::domain::damage::PLAYER_MAX_HP;

// Damage chip stacked-bar width. Uniform across all players -- segments inside
// (HP, missing, shield) are percentage fills of each player's own max HP.
pub const CHIP_BAR_PX: f64 = 64.0;

// Width of the sticky lane-label column. Subtracted from the scroll container's
// width to derive the visible track region.
pub const LANE_LABEL_WIDTH_PX: f64 = 140.0;

// Width of the job gutter rendered in non-interleaved chip layouts to the LEFT of the
// lane label. Carries the per-slot JobIcon and tints the row by role. Phantom (empty)
// gutters render at the same width on Ruler/Boss rows to keep the time axis aligned.
pub const JOB_GUTTER_PX: f64 = 28.0;

// ─── Boss-lane geometry ─────────────────────────────────────────────────────
// The boss lane is a stack: a label strip above a pin track. Strip height grows with
// the deepest row in greedy row-packing. Pin track is fixed.

pub const BOSS_PIN_HEIGHT: f64 = 56.0;
pub const BOSS_TRACK_HEIGHT: f64 = 64.0; // pin + small breathing room below
pub const LABEL_HEIGHT: f64 = 18.0; // includes 2px transparent border for selection swap
pub const LABEL_ROW_GAP: f64 = 4.0; // vertical gap between stacked strip rows
pub const LABEL_HORIZONTAL_GAP: f64 = 4.0; // horizontal padding between adjacent labels in the same row
pub const LABEL_HORIZONTAL_PADDING: f64 = 5.0; // horizontal padding inside a boss marker label
pub const STRIP_BOTTOM_PADDING: f64 = 4.0; // gap between the bottom-row label and the pin top
                                           // Floors the label strip so it never reads as narrower than the pin track -- labels
                                           // visually dominate the lane since there are no icons to widen the interactive area.
                                           // Matching the track height yields a 50/50 split at low row counts; the strip
                                           // naturally grows past this when packing needs more rows.
pub const MIN_BOSS_LABEL_STRIP_HEIGHT: f64 = BOSS_TRACK_HEIGHT;
// Conservative per-character estimate for label width (bold sans-serif).
// Over-estimating is safer than under-estimating -- at worst we use one extra row.
pub const AVG_CHAR_PX: f64 = 7.0;

/// Label width estimate by UTF-16 code-unit count, so emoji
/// over-count (safe).
pub fn estimate_label_width(name: &str) -> f64 {
    utf16_len(name) as f64 * AVG_CHAR_PX + LABEL_HORIZONTAL_PADDING * 2.0 + 4.0 // +4 for 2px borders on each side
}

pub fn boss_lane_strip_height(row_count: usize) -> f64 {
    if row_count == 0 {
        return MIN_BOSS_LABEL_STRIP_HEIGHT;
    }
    let n = row_count as f64;
    let packed = STRIP_BOTTOM_PADDING + n * LABEL_HEIGHT + (n - 1.0) * LABEL_ROW_GAP;
    packed.max(MIN_BOSS_LABEL_STRIP_HEIGHT)
}

/// Negative seconds (Pre-pull section times) render with a leading minus:
/// `seconds_to_timecode(-5.0) == "-0:05"`. Rounds half up first.
pub fn seconds_to_timecode(sec: f64) -> String {
    let s = js_round(sec);
    let abs = s.abs();
    let m = (abs / 60.0).floor();
    let r = abs % 60.0;
    let r_str = js_number_to_string(r);
    format!(
        "{}{}:{:0>2}",
        if s < 0.0 { "-" } else { "" },
        js_number_to_string(m),
        r_str
    )
}

/// Inverse of [`seconds_to_timecode`]. Accepts `mm:ss[.s]` or a bare seconds number,
/// optionally with a leading `-` (Pre-pull section times). Snaps to whole seconds
/// (canvas placement precision). `None` on invalid. Callers gate their own range --
/// every consumer validates or clamps its lower bound.
pub fn parse_timecode(input: &str) -> Option<f64> {
    let trimmed = js_trim(input);
    let negative = trimmed.starts_with('-');
    let body = if negative { &trimmed[1..] } else { trimmed };
    if body.is_empty() {
        return None;
    }
    let parsed = parse_unsigned_timecode(body)?;
    Some(if negative && parsed != 0.0 {
        -parsed
    } else {
        parsed
    })
}

fn parse_unsigned_timecode(body: &str) -> Option<f64> {
    // /^(\d+):(\d+(?:\.\d+)?)$/
    if let Some((min_str, sec_str)) = body.split_once(':') {
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        let sec_ok = match sec_str.split_once('.') {
            Some((i, f)) => digits(i) && digits(f),
            None => digits(sec_str),
        };
        if digits(min_str) && sec_ok {
            let minutes = min_str.parse::<f64>().ok()?;
            let seconds = sec_str.parse::<f64>().ok()?;
            if !minutes.is_finite() || !seconds.is_finite() {
                return None;
            }
            if seconds >= 60.0 {
                return None;
            }
            return Some(js_round(minutes * 60.0 + seconds));
        }
    }
    let n = js_parse_number(body);
    if n.is_finite() && n >= 0.0 {
        return Some(js_round(n));
    }
    None
}

/// Snap a viewport-relative cursor X to the nearest whole second within the lane,
/// clamped to the lane bounds. Shared by every click-to-place / hover-ghost renderer
/// so click commits and ghost previews always agree. `lane_start_sec` is the lane's
/// left-edge time -- 0 normally, negative when a Pre-pull section extends the track
/// left of the pull.
pub fn snap_client_x_to_second(
    cursor_client_x: f64,
    lane_left: f64,
    px_per_sec: f64,
    lane_duration_sec: f64,
    lane_start_sec: f64,
) -> f64 {
    let offset_x = cursor_client_x - lane_left;
    lane_start_sec.max(lane_duration_sec.min(lane_start_sec + js_round(offset_x / px_per_sec)))
}

#[cfg(test)]
mod tests {
    use super::*;

    // ─── parse_timecode ─────────────────────────────────────────────────────

    #[test]
    fn parse_timecode_parses_mm_ss_form() {
        assert_eq!(parse_timecode("0:00"), Some(0.0));
        assert_eq!(parse_timecode("1:30"), Some(90.0));
        assert_eq!(parse_timecode("30:00"), Some(1800.0));
    }

    #[test]
    fn parse_timecode_accepts_bare_seconds() {
        assert_eq!(parse_timecode("0"), Some(0.0));
        assert_eq!(parse_timecode("90"), Some(90.0));
        assert_eq!(parse_timecode("1800"), Some(1800.0));
    }

    #[test]
    fn parse_timecode_trims_whitespace() {
        assert_eq!(parse_timecode("  1:30  "), Some(90.0));
        assert_eq!(parse_timecode("\t90\n"), Some(90.0));
    }

    #[test]
    fn parse_timecode_snaps_fractional_seconds_to_the_nearest_whole_second() {
        assert_eq!(parse_timecode("30:00.00"), Some(1800.0));
        assert_eq!(parse_timecode("30:00.01"), Some(1800.0));
        assert_eq!(parse_timecode("29:59.999"), Some(1800.0));
        assert_eq!(parse_timecode("0:00.49"), Some(0.0));
        assert_eq!(parse_timecode("0:00.5"), Some(1.0));
    }

    #[test]
    fn parse_timecode_rejects_seconds_ge_60_in_the_colon_form() {
        assert_eq!(parse_timecode("1:60"), None);
        assert_eq!(parse_timecode("0:99"), None);
    }

    #[test]
    fn parse_timecode_rejects_malformed_colon_forms() {
        assert_eq!(parse_timecode("1:2:3"), None);
        assert_eq!(parse_timecode("::"), None);
        assert_eq!(parse_timecode(":30"), None);
        assert_eq!(parse_timecode("30:"), None);
        assert_eq!(parse_timecode(":"), None);
    }

    #[test]
    fn parse_timecode_rejects_empty_non_numeric_input() {
        assert_eq!(parse_timecode(""), None);
        assert_eq!(parse_timecode("   "), None);
        assert_eq!(parse_timecode("abc"), None);
        assert_eq!(parse_timecode("-"), None);
        assert_eq!(parse_timecode("-abc"), None);
    }

    #[test]
    fn parse_timecode_accepts_a_leading_minus_callers_gate_range() {
        assert_eq!(parse_timecode("-1"), Some(-1.0));
        assert_eq!(parse_timecode("-1:30"), Some(-90.0));
        assert_eq!(parse_timecode("-0:05"), Some(-5.0));
        assert_eq!(parse_timecode("-0"), Some(0.0));
        assert_eq!(parse_timecode("-0:00"), Some(0.0));
    }

    #[test]
    fn parse_timecode_rejects_infinity_and_nan_literals_via_is_finite() {
        assert_eq!(parse_timecode("Infinity"), None);
        assert_eq!(parse_timecode("-Infinity"), None);
        assert_eq!(parse_timecode("NaN"), None);
    }

    #[test]
    fn parse_timecode_accepts_hex_and_scientific_notation_in_bare_seconds_form() {
        assert_eq!(parse_timecode("0x1F"), Some(31.0));
        assert_eq!(parse_timecode("1e3"), Some(1000.0));
    }

    // ─── seconds_to_timecode ────────────────────────────────────────────────

    #[test]
    fn seconds_to_timecode_formats_whole_seconds_as_mm_ss_with_zero_padding() {
        assert_eq!(seconds_to_timecode(0.0), "0:00");
        assert_eq!(seconds_to_timecode(9.0), "0:09");
        assert_eq!(seconds_to_timecode(60.0), "1:00");
        assert_eq!(seconds_to_timecode(1800.0), "30:00");
    }

    #[test]
    fn seconds_to_timecode_formats_negative_values_with_a_leading_minus() {
        assert_eq!(seconds_to_timecode(-5.0), "-0:05");
        assert_eq!(seconds_to_timecode(-90.0), "-1:30");
    }

    #[test]
    fn seconds_to_timecode_rounds_fractional_seconds_before_formatting() {
        assert_eq!(seconds_to_timecode(0.49), "0:00");
        assert_eq!(seconds_to_timecode(0.5), "0:01");
        assert_eq!(seconds_to_timecode(59.5), "1:00");
    }

    // ─── snap_client_x_to_second ────────────────────────────────────────────

    #[test]
    fn snap_snaps_relative_to_the_lanes_left_edge_and_clamps_to_0_duration_by_default() {
        assert_eq!(snap_client_x_to_second(105.0, 100.0, 10.0, 600.0, 0.0), 1.0);
        assert_eq!(snap_client_x_to_second(50.0, 100.0, 10.0, 600.0, 0.0), 0.0);
        assert_eq!(
            snap_client_x_to_second(100.0 + 7000.0, 100.0, 10.0, 600.0, 0.0),
            600.0
        );
    }

    #[test]
    fn snap_offsets_by_lane_start_sec_and_clamps_to_lane_start_duration() {
        // Track origin at -15: x = lane_left lands on -15, the pull sits 150px in.
        assert_eq!(
            snap_client_x_to_second(100.0, 100.0, 10.0, 600.0, -15.0),
            -15.0
        );
        assert_eq!(
            snap_client_x_to_second(250.0, 100.0, 10.0, 600.0, -15.0),
            0.0
        );
        assert_eq!(
            snap_client_x_to_second(200.0, 100.0, 10.0, 600.0, -15.0),
            -5.0
        );
        assert_eq!(
            snap_client_x_to_second(0.0, 100.0, 10.0, 600.0, -15.0),
            -15.0
        );
    }

    // ─── additional cases ───────────────────────────────────────────────────

    #[test]
    fn tick_and_label_ladders_pick_the_documented_steps() {
        assert_eq!(pick_tick_interval_sec(80.0), 1.0); // 1s * 80 >= 50
        assert_eq!(pick_tick_interval_sec(12.0), 5.0); // 5 * 12 = 60 >= 50
        assert_eq!(pick_tick_interval_sec(4.0), 15.0); // 15 * 4 = 60
        assert_eq!(pick_tick_interval_sec(2.0), 30.0);
        assert_eq!(pick_tick_interval_sec(1.0), 60.0);
        assert_eq!(pick_tick_interval_sec(0.1), 60.0); // falls off the ladder
        assert_eq!(pick_label_interval_sec(1.0), 5.0);
        assert_eq!(pick_label_interval_sec(30.0), 60.0);
        assert_eq!(pick_label_interval_sec(60.0), 60.0);
        assert_eq!(pick_label_interval_sec(7.0), 7.0);
    }

    #[test]
    fn clamp_zoom_clamps_and_replaces_non_finite_values() {
        assert_eq!(clamp_zoom(500.0, 1.0), MAX_PX_PER_SEC);
        assert_eq!(clamp_zoom(0.1, 1.0), 1.0);
        assert_eq!(clamp_zoom(20.0, 1.0), 20.0);
        assert_eq!(clamp_zoom(f64::NAN, 1.0), DEFAULT_PX_PER_SEC);
        assert_eq!(clamp_zoom(f64::INFINITY, 20.0), 20.0); // max(default 12, min 20)
    }

    #[test]
    fn label_width_and_strip_height_match_the_formulas() {
        assert_eq!(estimate_label_width("X"), 21.0);
        assert_eq!(estimate_label_width(""), 14.0);
        assert_eq!(boss_lane_strip_height(0), 64.0);
        assert_eq!(boss_lane_strip_height(1), 64.0); // 4 + 18 = 22 < floor
    }

    #[test]
    fn strip_height_grows_past_the_floor() {
        // 4 + 3*18 + 2*4 = 66 > 64
        assert_eq!(boss_lane_strip_height(3), 66.0);
        assert_eq!(boss_lane_strip_height(4), 4.0 + 72.0 + 12.0);
    }
}
