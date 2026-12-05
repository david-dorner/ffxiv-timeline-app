//! The shared numeric-input parser for every
//! user-typed number field.
//!
//! Accepts the natural forms users type for FFXIV numbers:
//!   "12345"  -> 12345      plain integer
//!   "12,345" -> 12345      comma thousands separators (any position; we just strip
//!                          them -- placement isn't enforced)
//!   "300k"   -> 300_000    "k" suffix multiplies by 1000 (case-insensitive)
//!   "1.5k"   -> 1500       decimals allowed under "k"
//!   ".5k"    -> 500
//!   "1,500k" -> 1_500_000  commas + k compose
//!   ""       -> None       empty input is "not a number"
//!   "abc"    -> None       non-numeric
//!
//! Callers are responsible for range validation, rounding, and the integer-vs-decimal
//! choice.

use super::number_format::parse_number_literal;
use crate::util::trim_whitespace;

/// `/^(-?\d*\.?\d+)k$/i`: returns the numeric part when `s` matches.
fn k_suffix_body(s: &str) -> Option<&str> {
    let body = s.strip_suffix(['k', 'K'])?;
    let unsigned = body.strip_prefix('-').unwrap_or(body);
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    let ok = match unsigned.split_once('.') {
        // \d*\.\d+
        Some((int, frac)) => digits(int) && !frac.is_empty() && digits(frac),
        // \d+ (the \d* backtracks to leave one digit for \d+)
        None => !unsigned.is_empty() && digits(unsigned),
    };
    ok.then_some(body)
}

pub fn parse_numeric_input(input: &str) -> Option<f64> {
    let trimmed = trim_whitespace(input);
    if trimmed.is_empty() {
        return None;
    }
    let no_commas = trimmed.replace(',', "");
    if let Some(body) = k_suffix_body(&no_commas) {
        let n = parse_number_literal(body);
        return if n.is_finite() {
            Some(n * 1000.0)
        } else {
            None
        };
    }
    let n = parse_number_literal(&no_commas);
    if n.is_finite() {
        Some(n)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_integers() {
        assert_eq!(parse_numeric_input("0"), Some(0.0));
        assert_eq!(parse_numeric_input("12345"), Some(12345.0));
    }

    #[test]
    fn strips_commas() {
        assert_eq!(parse_numeric_input("12,345"), Some(12345.0));
        assert_eq!(parse_numeric_input("1,234,567"), Some(1234567.0));
        // We intentionally don't enforce thousands-grouping placement -- users may
        // type commas in unconventional spots and we still accept the digits.
        assert_eq!(parse_numeric_input("1,2,3"), Some(123.0));
    }

    #[test]
    fn expands_k_suffix_case_insensitive() {
        assert_eq!(parse_numeric_input("300k"), Some(300_000.0));
        assert_eq!(parse_numeric_input("300K"), Some(300_000.0));
        assert_eq!(parse_numeric_input("1.5k"), Some(1500.0));
        assert_eq!(parse_numeric_input(".5k"), Some(500.0));
    }

    #[test]
    fn composes_commas_and_k() {
        assert_eq!(parse_numeric_input("1,500k"), Some(1_500_000.0));
    }

    #[test]
    fn trims_surrounding_whitespace() {
        assert_eq!(parse_numeric_input("  42  "), Some(42.0));
        assert_eq!(parse_numeric_input(" 300k "), Some(300_000.0));
    }

    #[test]
    fn returns_none_for_empty_non_numeric_malformed_input() {
        assert_eq!(parse_numeric_input(""), None);
        assert_eq!(parse_numeric_input("   "), None);
        assert_eq!(parse_numeric_input("abc"), None);
        assert_eq!(parse_numeric_input("k"), None);
        assert_eq!(parse_numeric_input("12k5"), None);
        assert_eq!(parse_numeric_input("1.2.3"), None);
    }

    #[test]
    fn returns_negative_numbers_untouched_callers_enforce_sign() {
        assert_eq!(parse_numeric_input("-100"), Some(-100.0));
        assert_eq!(parse_numeric_input("-1k"), Some(-1000.0));
    }

    #[test]
    fn rejects_infinity_and_nan_literals_via_is_finite() {
        assert_eq!(parse_numeric_input("Infinity"), None);
        assert_eq!(parse_numeric_input("-Infinity"), None);
        assert_eq!(parse_numeric_input("NaN"), None);
    }

    #[test]
    fn accepts_scientific_notation_callers_clamp_range() {
        assert_eq!(parse_numeric_input("1e9"), Some(1_000_000_000.0));
        assert_eq!(parse_numeric_input("2.5e3"), Some(2500.0));
    }

    #[test]
    fn accepts_minus_zero_as_zero_sign_of_zero_is_discarded_by_callers() {
        // The parsed value keeps the negative zero.
        let n = parse_numeric_input("-0");
        assert_eq!(n, Some(0.0));
        assert!(n.is_some_and(|v| v.is_sign_negative()));
    }

    #[test]
    fn accepts_hex_literals_via_number_uncommon_but_ultimately_clamped_at_the_store() {
        assert_eq!(parse_numeric_input("0x1F"), Some(31.0));
    }

    #[test]
    fn rejects_multi_decimal_forms_even_after_comma_stripping() {
        assert_eq!(parse_numeric_input("1,000.5.5"), None);
    }

    #[test]
    fn expands_large_k_suffix_values_caller_clamps_the_result() {
        assert_eq!(parse_numeric_input("999000k"), Some(999_000_000.0));
    }

    #[test]
    fn rejects_malformed_k_suffix_variants() {
        assert_eq!(parse_numeric_input("1.5kk"), None);
        assert_eq!(parse_numeric_input("1.5k.5"), None);
        assert_eq!(parse_numeric_input("kk"), None);
    }
}
