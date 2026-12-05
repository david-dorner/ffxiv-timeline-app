//! Number and string rules that Rust does not provide and that existing files and
//! displayed values depend on: lenient string-to-number parsing, base-10 integer
//! prefix parsing, fixed-decimal formatting with ties rounded up in magnitude,
//! locale number grouping (user locale, `locale`) and id ordering for plain ASCII
//! ids.
//!
//! NaN note: a min/max/round that propagates NaN differs from Rust's `f64::min/max`,
//! which return the other operand. The pure UI helpers use the Rust behaviour; no UI
//! input produces NaN (the number parsers reject it).

use std::cmp::Ordering;

use crate::util::{format_number, is_trim_whitespace, trim_whitespace};

fn all_ascii_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// Parses a string as a number: `NaN` when `s` is not a numeric literal.
///
/// Grammar: surrounding whitespace is ignored,
/// an empty/blank string is `0`, `0x`/`0o`/`0b` integer literals (unsigned), or a
/// decimal literal with optional sign, `Infinity`, digits with an optional fraction
/// and an optional exponent. No `_` separators, no `inf`/`nan` words.
pub fn parse_number_literal(s: &str) -> f64 {
    let t = trim_whitespace(s);
    if t.is_empty() {
        return 0.0;
    }
    let bytes = t.as_bytes();
    if bytes.len() > 2 && bytes[0] == b'0' {
        let radix = match bytes[1] {
            b'x' | b'X' => Some(16),
            b'o' | b'O' => Some(8),
            b'b' | b'B' => Some(2),
            _ => None,
        };
        if let Some(radix) = radix {
            let digits = &t[2..];
            let mut acc = 0f64;
            for c in digits.chars() {
                match c.to_digit(radix) {
                    Some(d) => acc = acc * f64::from(radix) + f64::from(d),
                    None => return f64::NAN,
                }
            }
            return acc;
        }
    }
    let (sign, rest) = match bytes[0] {
        b'+' => (1.0, &t[1..]),
        b'-' => (-1.0, &t[1..]),
        _ => (1.0, t),
    };
    if rest == "Infinity" {
        return sign * f64::INFINITY;
    }
    // DecimalDigits [. DecimalDigits] | . DecimalDigits, then an optional exponent.
    let (mantissa, exp) = match rest.find(['e', 'E']) {
        Some(i) => (&rest[..i], Some(&rest[i + 1..])),
        None => (rest, None),
    };
    let (int_part, frac_part) = match mantissa.split_once('.') {
        Some((i, f)) => (i, f),
        None => (mantissa, ""),
    };
    let int_ok = int_part.is_empty() || all_ascii_digits(int_part);
    let frac_ok = frac_part.is_empty() || all_ascii_digits(frac_part);
    let has_digits = !int_part.is_empty() || !frac_part.is_empty();
    if !(int_ok && frac_ok && has_digits) {
        return f64::NAN;
    }
    let exp_str = match exp {
        None => "0".to_string(),
        Some(e) => {
            let (esign, edigits) = match e.as_bytes().first() {
                Some(b'+') => ("", &e[1..]),
                Some(b'-') => ("-", &e[1..]),
                _ => ("", e),
            };
            if !all_ascii_digits(edigits) {
                return f64::NAN;
            }
            format!("{esign}{edigits}")
        }
    };
    let normalized = format!(
        "{}.{}e{}",
        if int_part.is_empty() { "0" } else { int_part },
        if frac_part.is_empty() { "0" } else { frac_part },
        exp_str
    );
    match normalized.parse::<f64>() {
        Ok(v) => sign * v,
        Err(_) => f64::NAN,
    }
}

/// Parses a base-10 integer prefix: leading whitespace skipped, optional sign, the
/// longest run of ASCII digits; `None` (NaN) when there is no digit.
pub fn parse_int_prefix(s: &str) -> Option<f64> {
    let t = s.trim_start_matches(is_trim_whitespace);
    let (sign, rest) = match t.as_bytes().first() {
        Some(b'+') => (1.0, &t[1..]),
        Some(b'-') => (-1.0, &t[1..]),
        _ => (1.0, t),
    };
    let end = rest
        .bytes()
        .position(|b| !b.is_ascii_digit())
        .unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    rest[..end].parse::<f64>().ok().map(|v| sign * v)
}

/// Formats `x` with `digits` decimals. `NaN` -> `"NaN"`; `|x| >= 1e21` ->
/// [`format_number`]. Ties (only possible for dyadic values such as `1.25`)
/// round up in magnitude, where Rust's `format!` rounds half to even (1.25 with one
/// decimal is `"1.3"`, Rust prints `1.2`).
pub fn format_fixed(x: f64, digits: usize) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x.abs() >= 1e21 {
        return format_number(x);
    }
    let x = if x == 0.0 { 0.0 } else { x }; // -0 prints as "0.0"
    let neg = x < 0.0;
    let mag = x.abs();
    // Exact tie test: mag * 10^d has fractional part exactly 1/2 iff mag * 2^(d+1)
    // is an odd integer (the scaling is exact in binary floating point).
    let scaled = mag * 2f64.powi(digits as i32 + 1);
    let is_tie = scaled.is_finite()
        && scaled < 9_007_199_254_740_992.0
        && scaled.fract() == 0.0
        && (scaled % 2.0) == 1.0;
    let body = if is_tie {
        let n = (mag * 10f64.powi(digits as i32)).floor() + 1.0;
        let s = format!("{n:.0}");
        if digits == 0 {
            s
        } else {
            let padded = format!("{s:0>width$}", width = digits + 1);
            let (i, f) = padded.split_at(padded.len() - digits);
            format!("{i}.{f}")
        }
    } else {
        format!("{mag:.digits$}")
    };
    if neg {
        format!("-{body}")
    } else {
        body
    }
}

/// Locale-aware number text in the user's locale (see [`super::locale`], `en-US` until
/// the app installs the system's): grouped integer digits, at most 3 fraction digits
/// (trailing zeros dropped). Used for damage / HP readouts.
pub fn to_locale_string(x: f64) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x.is_infinite() {
        return if x < 0.0 { "-∞" } else { "∞" }.to_string();
    }
    let neg = x < 0.0 || (x == 0.0 && x.is_sign_negative());
    let mag = x.abs();
    if mag >= 1e21 {
        return format_number(x); // not a UI value
    }
    // Rounds the shortest round-trip decimal digits (what Rust's `Display` for
    // floats prints, never in exponent form) half away from zero, not the exact
    // binary value as `format_fixed` does: 1.0005 is grouped as "1.001".
    let shortest = format!("{mag}");
    let (int_digits, frac_digits) = shortest.split_once('.').unwrap_or((shortest.as_str(), ""));
    let mut digits: Vec<u8> = int_digits.bytes().collect();
    digits.extend(frac_digits.bytes().chain(std::iter::repeat(b'0')).take(3));
    if frac_digits.as_bytes().get(3).is_some_and(|&d| d >= b'5') {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, b'1');
                break;
            }
            i -= 1;
            if digits[i] == b'9' {
                digits[i] = b'0';
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    let split = digits.len() - 3;
    let int_part = String::from_utf8_lossy(&digits[..split]).into_owned();
    let int_part = int_part.as_str();
    let frac_part = String::from_utf8_lossy(&digits[split..])
        .trim_end_matches('0')
        .to_string();
    let frac_part = frac_part.as_str();
    let locale = super::locale::current();
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    out.push_str(&locale.group_digits(int_part));
    if !frac_part.is_empty() {
        out.push_str(&locale.decimal);
        out.push_str(frac_part);
    }
    out
}

/// Id ordering approximated with ICU root collation: punctuation < digits <
/// letters, letters case-insensitively first, and lowercase before uppercase only
/// as the final tie-break. Exact for UUIDs and any
/// `[0-9A-Za-z-]` id (the only ids the app generates); other characters compare by
/// code point.
pub fn locale_compare(a: &str, b: &str) -> Ordering {
    fn class(c: char) -> u8 {
        if c.is_ascii_digit() {
            1
        } else if c.is_alphabetic() {
            2
        } else {
            0
        }
    }
    fn primary(c: char) -> (u8, char) {
        let lower = c.to_lowercase().next().unwrap_or(c);
        (class(c), lower)
    }
    let mut ai = a.chars();
    let mut bi = b.chars();
    loop {
        match (ai.next(), bi.next()) {
            (None, None) => break,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let o = primary(x).cmp(&primary(y));
                if o != Ordering::Equal {
                    return o;
                }
            }
        }
    }
    // Tertiary: lowercase sorts before uppercase at the first case difference.
    for (x, y) in a.chars().zip(b.chars()) {
        if x != y {
            return if x.is_lowercase() {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
    }
    Ordering::Equal
}

/// en-US text for a wall-clock time: `3:05:09 PM`
/// (12-hour clock without a leading zero on the hour, `12:00:00 AM` at midnight).
pub fn format_time_en_us(hour: u32, minute: u32, second: u32) -> String {
    let suffix = if hour < 12 { "AM" } else { "PM" };
    let h12 = match hour % 12 {
        0 => 12,
        h => h,
    };
    format!("{h12}:{minute:02}:{second:02} {suffix}")
}

/// The ISO timestamp (`util::now_iso` form)
/// shown as wall-clock time in the machine's local time zone, in the user's locale (see
/// [`super::locale`]). An unparsable timestamp gives `"Invalid Date"`.
pub fn to_locale_time_string(iso: &str) -> String {
    use chrono::{DateTime, Local, Timelike};
    match DateTime::parse_from_rfc3339(iso) {
        Ok(utc) => {
            let local = utc.with_timezone(&Local);
            super::locale::current().format_time(local.hour(), local.minute(), local.second())
        }
        Err(_) => "Invalid Date".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn en_us_time_text_uses_a_twelve_hour_clock() {
        assert_eq!(format_time_en_us(0, 0, 0), "12:00:00 AM");
        assert_eq!(format_time_en_us(9, 5, 7), "9:05:07 AM");
        assert_eq!(format_time_en_us(12, 30, 0), "12:30:00 PM");
        assert_eq!(format_time_en_us(15, 45, 12), "3:45:12 PM");
        assert_eq!(format_time_en_us(23, 59, 59), "11:59:59 PM");
    }

    #[test]
    fn locale_time_string_rejects_garbage() {
        assert_eq!(to_locale_time_string("not a date"), "Invalid Date");
        let shown = to_locale_time_string("2026-12-04T12:34:56.789Z");
        assert!(shown.ends_with(" AM") || shown.ends_with(" PM"), "{shown}");
    }

    #[test]
    fn parse_number_literal_accepts_and_rejects_the_documented_grammar() {
        assert_eq!(parse_number_literal(""), 0.0);
        assert_eq!(parse_number_literal("  "), 0.0);
        assert_eq!(parse_number_literal("12"), 12.0);
        assert_eq!(parse_number_literal(" 12 "), 12.0);
        assert_eq!(parse_number_literal("+5"), 5.0);
        assert_eq!(parse_number_literal("-5"), -5.0);
        assert_eq!(parse_number_literal(".5"), 0.5);
        assert_eq!(parse_number_literal("5."), 5.0);
        assert_eq!(parse_number_literal("-.5"), -0.5);
        assert_eq!(parse_number_literal("1e3"), 1000.0);
        assert_eq!(parse_number_literal("2.5E-1"), 0.25);
        assert_eq!(parse_number_literal("0x1F"), 31.0);
        assert_eq!(parse_number_literal("0b101"), 5.0);
        assert_eq!(parse_number_literal("0o17"), 15.0);
        assert_eq!(parse_number_literal("Infinity"), f64::INFINITY);
        assert_eq!(parse_number_literal("-Infinity"), f64::NEG_INFINITY);
        assert!(parse_number_literal("inf").is_nan());
        assert!(parse_number_literal("NaN").is_nan());
        assert!(parse_number_literal("abc").is_nan());
        assert!(parse_number_literal("1_000").is_nan());
        assert!(parse_number_literal("-0x1F").is_nan());
        assert!(parse_number_literal("0x").is_nan());
        assert!(parse_number_literal(".").is_nan());
        assert!(parse_number_literal("e5").is_nan());
        assert!(parse_number_literal("1e").is_nan());
        assert!(parse_number_literal("1.2.3").is_nan());
        assert!(parse_number_literal("1 2").is_nan());
    }

    #[test]
    fn parse_int_reads_the_leading_digits() {
        assert_eq!(parse_int_prefix("12"), Some(12.0));
        assert_eq!(parse_int_prefix("  -7abc"), Some(-7.0));
        assert_eq!(parse_int_prefix("3.9"), Some(3.0));
        assert_eq!(parse_int_prefix(""), None);
        assert_eq!(parse_int_prefix("abc"), None);
        assert_eq!(parse_int_prefix("-"), None);
    }

    #[test]
    fn format_fixed_rounds_ties_up_in_magnitude() {
        assert_eq!(format_fixed(1.25, 1), "1.3");
        assert_eq!(format_fixed(1.75, 1), "1.8");
        assert_eq!(format_fixed(0.25, 1), "0.3");
        assert_eq!(format_fixed(1.35, 1), "1.4"); // binary 1.350000000000000088
        assert_eq!(format_fixed(1.45, 1), "1.4"); // binary 1.4499999999999999556
        assert_eq!(format_fixed(1.005, 2), "1.00");
        assert_eq!(format_fixed(81.5, 1), "81.5");
        assert_eq!(format_fixed(80.0, 1), "80.0");
        assert_eq!(format_fixed(2.5, 0), "3");
        assert_eq!(format_fixed(-2.5, 0), "-3");
        assert_eq!(format_fixed(-0.04, 1), "-0.0");
        assert_eq!(format_fixed(-0.0, 1), "0.0");
        assert_eq!(format_fixed(12.345, 3), "12.345");
        assert_eq!(format_fixed(f64::NAN, 1), "NaN");
    }

    #[test]
    fn locale_string_groups_and_trims() {
        assert_eq!(to_locale_string(0.0), "0");
        assert_eq!(to_locale_string(999.0), "999");
        assert_eq!(to_locale_string(1000.0), "1,000");
        assert_eq!(to_locale_string(80_000.0), "80,000");
        assert_eq!(to_locale_string(1_234_567.0), "1,234,567");
        assert_eq!(to_locale_string(1234.5), "1,234.5");
        assert_eq!(to_locale_string(1234.56789), "1,234.568");
        assert_eq!(to_locale_string(-1234.0), "-1,234");
        assert_eq!(to_locale_string(100_000.0), "100,000");
    }

    #[test]
    fn locale_string_rounds_the_shortest_decimal_half_up_like_intl() {
        // Expected values follow en-US formatting: the shortest round-trip
        // decimal digits are rounded, not the exact binary value.
        assert_eq!(to_locale_string(1.0005), "1.001");
        assert_eq!(to_locale_string(26.9635), "26.964");
        assert_eq!(to_locale_string(6_761_388.590_5), "6,761,388.591");
        assert_eq!(
            to_locale_string(459_001_227_747.649_5),
            "459,001,227,747.65"
        );
        assert_eq!(to_locale_string(0.0005), "0.001");
        assert_eq!(to_locale_string(-0.0005), "-0.001");
        assert_eq!(to_locale_string(-0.0004), "-0");
        assert_eq!(to_locale_string(1234.5675), "1,234.568");
        assert_eq!(to_locale_string(0.1 + 0.2), "0.3");
        assert_eq!(to_locale_string(1e-7), "0");
        assert_eq!(to_locale_string(5e-324), "0");
        assert_eq!(to_locale_string(123_456.78949999), "123,456.789");
        assert_eq!(to_locale_string(999_999.999_5), "1,000,000");
        assert_eq!(to_locale_string(0.9995), "1");
        assert_eq!(to_locale_string(-1.0005), "-1.001");
        assert_eq!(to_locale_string(0.0015), "0.002");
        assert_eq!(to_locale_string(4.0005), "4.001");
    }

    #[test]
    fn locale_compare_orders_ids_like_icu() {
        assert_eq!(locale_compare("a", "b"), Ordering::Less);
        assert_eq!(locale_compare("b", "a"), Ordering::Greater);
        assert_eq!(locale_compare("a", "a"), Ordering::Equal);
        assert_eq!(locale_compare("a", "B"), Ordering::Less); // case-insensitive first
        assert_eq!(locale_compare("a", "A"), Ordering::Less); // lowercase first on a tie
        assert_eq!(locale_compare("1", "a"), Ordering::Less); // digits before letters
        assert_eq!(locale_compare("a-1", "a1"), Ordering::Less); // punctuation first
        assert_eq!(locale_compare("ab", "abc"), Ordering::Less);
        assert_eq!(locale_compare("", "a"), Ordering::Less);
    }
}
