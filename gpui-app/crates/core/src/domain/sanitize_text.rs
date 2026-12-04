//! Cleans user-provided text before it lands in the store or in a saved file.
//! Pure string transforms -- no I/O.
//!
//! The threat model is dual-purpose:
//!   1. Visual spoofing: a stray RLO inside a boss name flips rendering
//!      direction; an NBSP between two visible words looks identical to a
//!      regular space but trips byte-wise equality (so duplicate detection
//!      misses it).
//!   2. Storage hygiene: control characters, BOMs, and zero-width "no-op"
//!      characters serialize cleanly into JSON but bleed into every consumer
//!      (clipboard, terminal output, future filename derivation).
//!
//! What we strip:
//!   - C0/C1 control characters (single-line fields strip all; multi-line
//!     description preserves `\n` `\t` `\r`).
//!   - Bidi formatting overrides (U+200E/F, U+202A-E, U+2066-9).
//!   - BOM / zero-width no-break space (U+FEFF).
//!   - Zero-width space (U+200B) and word joiner (U+2060).
//!
//! What we preserve:
//!   - Zero-width joiner (U+200D) and non-joiner (U+200C). Required by emoji
//!     ZWJ sequences and Persian script. Visible-equality concerns are handled in
//!     [`normalize_name_for_compare`], not here.
//!   - Variation selectors (U+FE00-FE0F). Required for emoji presentation
//!     (snowman + VS16, etc.).
//!
//! What we normalize:
//!   - Unicode whitespace variants (NBSP, narrow NBSP, ideographic space, ...)
//!     collapse to a regular ASCII space, so trim and slicing are predictable and
//!     storage stays clean.

/// LRM, RLM, LRE, RLE, PDF, LRO, RLO, LRI, RLI, FSI, PDI.
fn is_bidi_format(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// ZWSP (U+200B), WJ (U+2060), BOM/ZWNBSP (U+FEFF).
fn is_invisible_no_use(c: char) -> bool {
    matches!(c, '\u{200B}' | '\u{2060}' | '\u{FEFF}')
}

fn is_c0_c1(c: char) -> bool {
    matches!(c, '\u{0000}'..='\u{001F}' | '\u{007F}'..='\u{009F}')
}

/// Same as [`is_c0_c1`] but preserves `\t` (U+0009), `\n` (U+000A), `\r` (U+000D).
fn is_c0_c1_except_newline_tab_cr(c: char) -> bool {
    is_c0_c1(c) && !matches!(c, '\t' | '\n' | '\r')
}

/// NBSP (U+00A0), Ogham space mark (U+1680), en/em/thin/hair spaces
/// (U+2000-U+200A), narrow NBSP (U+202F), medium math space (U+205F),
/// ideographic space (U+3000).
fn is_unicode_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{00A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

/// ZWJ (U+200D) and ZWNJ (U+200C). Stripped only for duplicate-name comparison;
/// preserved at storage for emoji ZWJ sequences and Persian script.
fn is_zw_joiner(c: char) -> bool {
    matches!(c, '\u{200C}' | '\u{200D}')
}

fn sanitize_with(s: &str, is_control: fn(char) -> bool) -> String {
    s.chars()
        .filter(|&c| !is_bidi_format(c) && !is_invisible_no_use(c) && !is_control(c))
        .map(|c| if is_unicode_whitespace(c) { ' ' } else { c })
        .collect()
}

pub fn sanitize_single_line_name(s: &str) -> String {
    sanitize_with(s, is_c0_c1)
}

pub fn sanitize_description(s: &str) -> String {
    sanitize_with(s, is_c0_c1_except_newline_tab_cr)
}

/// Duplicate-name comparison key. Sanitizes, then additionally strips ZWJ/ZWNJ
/// and collapses whitespace runs to a single space, then trims and lowercases. So
/// "Death Sentence", "Death Sentence" (NBSP), "Death  Sentence" (double space),
/// and "Death<ZWJ>Sentence" all collide on the same key.
pub fn normalize_name_for_compare(s: &str) -> String {
    let stripped: String = sanitize_single_line_name(s)
        .chars()
        .filter(|&c| !is_zw_joiner(c))
        .collect();
    stripped
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    // ─── sanitize_single_line_name ─────────────────────────────────────────────

    #[test]
    fn strips_bidi_formatting_overrides_rlo_lro_fsi_etc() {
        // U+202E RLO -- flips rendering direction
        assert_eq!(sanitize_single_line_name("Boss\u{202e}Name"), "BossName");
        // U+202D LRO + U+202C PDF
        assert_eq!(sanitize_single_line_name("\u{202d}Boss\u{202c}"), "Boss");
        // U+2066 FSI + U+2069 PDI
        assert_eq!(sanitize_single_line_name("\u{2066}hi\u{2069}"), "hi");
        // U+200E LRM, U+200F RLM
        assert_eq!(sanitize_single_line_name("a\u{200e}b\u{200f}c"), "abc");
    }

    #[test]
    fn strips_bom_and_zero_width_space_word_joiner() {
        assert_eq!(sanitize_single_line_name("\u{feff}Boss"), "Boss");
        assert_eq!(sanitize_single_line_name("Boss\u{200b}Name"), "BossName");
        assert_eq!(sanitize_single_line_name("Boss\u{2060}Name"), "BossName");
    }

    #[test]
    fn strips_c0_c1_control_characters() {
        // U+0007 bell, U+001B esc, U+007F del, U+009F APC
        assert_eq!(
            sanitize_single_line_name("a\u{07}b\u{1b}c\u{7f}d\u{9f}e"),
            "abcde"
        );
        // newline/tab/CR in a single-line field are still stripped
        assert_eq!(
            sanitize_single_line_name("line1\nline2\tend\r"),
            "line1line2end"
        );
    }

    #[test]
    fn replaces_unicode_whitespace_variants_with_a_regular_ascii_space() {
        // NBSP (U+00A0)
        assert_eq!(
            sanitize_single_line_name("Death\u{a0}Sentence"),
            "Death Sentence"
        );
        // narrow NBSP (U+202F), em space (U+2003), ideographic space (U+3000)
        assert_eq!(
            sanitize_single_line_name("a\u{202f}b\u{2003}c\u{3000}d"),
            "a b c d"
        );
    }

    #[test]
    fn preserves_zwj_and_zwnj_emoji_zwj_sequences_persian_script() {
        // Family emoji contains U+200D joiners
        let family = "\u{1F468}\u{200d}\u{1F469}\u{200d}\u{1F467}\u{200d}\u{1F466}";
        assert_eq!(sanitize_single_line_name(family), family);
        // ZWNJ U+200C
        assert_eq!(sanitize_single_line_name("a\u{200c}b"), "a\u{200c}b");
    }

    #[test]
    fn preserves_variation_selectors_emoji_presentation() {
        // Snowman + VS16
        assert_eq!(
            sanitize_single_line_name("\u{2603}\u{fe0f}"),
            "\u{2603}\u{fe0f}"
        );
    }

    #[test]
    fn is_idempotent_on_already_clean_text() {
        assert_eq!(
            sanitize_single_line_name("Death Sentence"),
            "Death Sentence"
        );
        assert_eq!(
            sanitize_single_line_name("Boss Name 2 (Heroic)"),
            "Boss Name 2 (Heroic)"
        );
    }

    // ─── sanitize_description ────────────────────────────────────────────────

    #[test]
    fn preserves_newlines_tabs_and_carriage_returns() {
        assert_eq!(
            sanitize_description("line1\nline2\tend\r\n"),
            "line1\nline2\tend\r\n"
        );
    }

    #[test]
    fn still_strips_bidi_overrides_and_boms_inside_multi_line_text() {
        assert_eq!(
            sanitize_description("intro\n\u{202e}bad\nend"),
            "intro\nbad\nend"
        );
        assert_eq!(sanitize_description("\u{feff}start"), "start");
    }

    #[test]
    fn still_strips_non_newline_c0_controls() {
        // U+0007 bell stripped, U+000A newline kept
        assert_eq!(sanitize_description("a\u{07}b\nc"), "ab\nc");
    }

    #[test]
    fn replaces_unicode_whitespace_with_ascii_space_newlines_untouched() {
        assert_eq!(
            sanitize_description("Death\u{a0}Sentence\nNext\u{3000}Line"),
            "Death Sentence\nNext Line"
        );
    }

    // ─── normalize_name_for_compare ────────────────────────────────────────────

    #[test]
    fn collides_nbsp_with_regular_space() {
        assert_eq!(
            normalize_name_for_compare("Death Sentence"),
            normalize_name_for_compare("Death\u{a0}Sentence")
        );
    }

    #[test]
    fn collides_zwj_padded_names_with_un_padded_ones() {
        assert_eq!(
            normalize_name_for_compare("DeathSentence"),
            normalize_name_for_compare("Death\u{200d}Sentence")
        );
        assert_eq!(
            normalize_name_for_compare("DeathSentence"),
            normalize_name_for_compare("Death\u{200c}Sentence")
        );
    }

    #[test]
    fn collapses_internal_whitespace_runs() {
        assert_eq!(
            normalize_name_for_compare("Death   Sentence"),
            "death sentence"
        );
        assert_eq!(
            normalize_name_for_compare("Death\u{a0}\u{202f}\u{2003}Sentence"),
            "death sentence"
        );
    }

    #[test]
    fn strips_bidi_overrides_for_compare() {
        assert_eq!(normalize_name_for_compare("Boss\u{202e}Name"), "bossname");
    }

    #[test]
    fn is_case_insensitive_and_trims() {
        assert_eq!(
            normalize_name_for_compare("  DEATH sentence  "),
            "death sentence"
        );
    }
}
