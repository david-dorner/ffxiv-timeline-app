//! Pure helpers for the Share image: which parts of the rendered grid are
//! editing chrome ([`should_include_node`] / [`is_empty_row_node`] /
//! [`DROPPED_CLASSES`]), the pixel-ratio clamp ([`clamp_pixel_ratio`]), the
//! filename sanitiser ([`sanitize_filename`]) and the layout constants of the
//! title band. The rasterising itself lives in the app crate.

use crate::util::{is_js_whitespace, js_trim};

/// Maximum image dimension (width or height) the export allows, in pixels.
pub const MAX_CANVAS_PX: f64 = 15000.0;
/// Unscaled title-band height.
pub const TITLE_BAND_PX: f64 = 48.0;
/// Unscaled left padding of the title text.
pub const TITLE_PAD_PX: f64 = 16.0;
/// Unscaled title font size.
pub const TITLE_FONT_PX: f64 = 22.0;
/// The app font stack, so the title reads as app chrome.
pub const APP_FONT: &str = "system-ui, -apple-system, \"Segoe UI\", sans-serif";

/// Editing-only chrome dropped from the raster: the per-cell + add buttons, the
/// gated-child re-anchor placement slots, and the width-filler column. (Class
/// names of the grid's parts.)
pub const DROPPED_CLASSES: [&str; 3] = [
    "simple-grid-cell-add",
    "simple-grid-placement-slot",
    "simple-grid-col-filler",
];

/// A loose structural view of a rendered node, so the filter predicate is testable
/// on its own. A text node has no `class_list` and no `empty_row` value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NodeLike<'a> {
    pub tag_name: Option<&'a str>,
    pub class_list: Option<&'a [&'a str]>,
    /// The node's empty-row marker value (`"true"` for a mitigation-free row).
    pub empty_row: Option<&'a str>,
}

/// True for a hit row the Simple grid tagged mitigation-free.
pub fn is_empty_row_node(node: &NodeLike<'_>) -> bool {
    node.tag_name == Some("TR") && node.empty_row == Some("true")
}

/// The capture filter: returning false drops the node AND its subtree from the
/// captured copy. Drops editing chrome always, and mitigation-free rows when opted in;
/// returns true for everything else (including the root, which is none of these).
pub fn should_include_node(node: &NodeLike<'_>, auto_hide_empty_rows: bool) -> bool {
    if let Some(class_list) = node.class_list {
        for cls in DROPPED_CLASSES {
            if class_list.contains(&cls) {
                return false;
            }
        }
    }
    !(auto_hide_empty_rows && is_empty_row_node(node))
}

/// Target ratio 2 for crisp text/icons, stepped down (integer floor => {1, 2} in
/// practice) so neither dimension exceeds the maximum image dimension. Very long fights
/// (ultimates) drop to 1; never below 1. The usual `max_canvas_px` is
/// [`MAX_CANVAS_PX`].
pub fn clamp_pixel_ratio(width: f64, height: f64, max_canvas_px: f64) -> f64 {
    let max_dim = width.max(height).max(1.0);
    let fit = (max_canvas_px / max_dim).floor();
    1.0_f64.max(2.0_f64.min(fit))
}

/// Strip characters illegal in file names (Windows is the strictest target) and
/// collapse whitespace (folding tabs/newlines), for the Save dialog's default name.
/// May return `""`: the caller falls back to `"timeline"`.
pub fn sanitize_filename(title: &str) -> String {
    let replaced: String = title
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                ' '
            } else {
                c
            }
        })
        .collect();
    // Collapse each whitespace run to a single space.
    let mut collapsed = String::with_capacity(replaced.len());
    let mut in_run = false;
    for c in replaced.chars() {
        if is_js_whitespace(c) {
            if !in_run {
                collapsed.push(' ');
            }
            in_run = true;
        } else {
            collapsed.push(c);
            in_run = false;
        }
    }
    js_trim(&collapsed).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Minimal structural stand-ins for rendered nodes.
    fn el<'a>(tag: &'a str, classes: &'a [&'a str], empty_row: Option<&'a str>) -> NodeLike<'a> {
        NodeLike {
            tag_name: Some(tag),
            class_list: Some(classes),
            empty_row,
        }
    }

    // ─── should_include_node (capture filter predicate) ─────────────────────

    #[test]
    fn keeps_the_root_table_and_ordinary_cells() {
        assert!(should_include_node(
            &el("TABLE", &["simple-grid"], None),
            false
        ));
        assert!(should_include_node(
            &el("TD", &["simple-grid-cell"], None),
            false
        ));
    }

    #[test]
    fn drops_the_add_button_child_placement_slots_and_the_filler_column() {
        assert!(!should_include_node(
            &el("BUTTON", &["simple-grid-cell-add"], None),
            false
        ));
        assert!(!should_include_node(
            &el("BUTTON", &["simple-grid-placement-slot"], None),
            false
        ));
        assert!(!should_include_node(
            &el("TD", &["simple-grid-col-filler"], None),
            false
        ));
    }

    #[test]
    fn drops_an_empty_row_only_when_auto_hide_is_on() {
        let row = el("TR", &["simple-grid-row"], Some("true"));
        assert!(should_include_node(&row, false));
        assert!(!should_include_node(&row, true));
    }

    #[test]
    fn keeps_a_non_empty_row_even_when_auto_hide_is_on() {
        assert!(should_include_node(
            &el("TR", &["simple-grid-row"], None),
            true
        ));
    }

    #[test]
    fn keeps_nodes_without_a_class_list_e_g_text_nodes() {
        assert!(should_include_node(&NodeLike::default(), true));
    }

    // ─── is_empty_row_node ──────────────────────────────────────────────────

    #[test]
    fn is_true_only_for_a_tr_tagged_data_empty_row_true() {
        let tr_true = NodeLike {
            tag_name: Some("TR"),
            empty_row: Some("true"),
            ..NodeLike::default()
        };
        let tr_none = NodeLike {
            tag_name: Some("TR"),
            ..NodeLike::default()
        };
        let td_true = NodeLike {
            tag_name: Some("TD"),
            empty_row: Some("true"),
            ..NodeLike::default()
        };
        assert!(is_empty_row_node(&tr_true));
        assert!(!is_empty_row_node(&tr_none));
        assert!(!is_empty_row_node(&td_true));
    }

    // ─── clamp_pixel_ratio ──────────────────────────────────────────────────

    #[test]
    fn targets_2_for_normal_grids() {
        assert_eq!(clamp_pixel_ratio(1200.0, 2000.0, MAX_CANVAS_PX), 2.0);
    }

    #[test]
    fn stays_at_2_right_at_the_half_ceiling_boundary() {
        assert_eq!(clamp_pixel_ratio(7500.0, 100.0, 15000.0), 2.0);
    }

    #[test]
    fn steps_down_to_1_once_a_dimension_passes_the_half_ceiling() {
        assert_eq!(clamp_pixel_ratio(100.0, 8000.0, 15000.0), 1.0);
    }

    #[test]
    fn never_drops_below_1_even_past_the_full_ceiling() {
        assert_eq!(clamp_pixel_ratio(100.0, 16000.0, 15000.0), 1.0);
    }

    #[test]
    fn never_exceeds_2_for_tiny_grids() {
        assert_eq!(clamp_pixel_ratio(10.0, 10.0, 15000.0), 2.0);
    }

    // ─── sanitize_filename ──────────────────────────────────────────────────

    #[test]
    fn replaces_characters_illegal_in_file_names() {
        assert_eq!(sanitize_filename("UCOB: P2 <mit>/\"x\""), "UCOB P2 mit x");
    }

    #[test]
    fn keeps_hyphens_and_collapses_runs_of_whitespace() {
        assert_eq!(sanitize_filename("  UCOB - P2   mit  "), "UCOB - P2 mit");
    }

    #[test]
    fn returns_empty_string_when_nothing_usable_remains() {
        assert_eq!(sanitize_filename("///"), "");
    }

    // ─── additional cases ───────────────────────────────────────────────────

    #[test]
    fn sanitize_folds_tabs_and_newlines() {
        assert_eq!(sanitize_filename("a\t\nb\u{00A0}c"), "a b c");
    }
}
