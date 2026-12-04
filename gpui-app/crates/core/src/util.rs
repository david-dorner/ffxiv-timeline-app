//! Small helpers shared by persistence, preferences and the state layer:
//! id/timestamp generation and the UTF-16 length/slice, `trim` and
//! number-to-string semantics that the file format's text rules are defined in.

use chrono::{DateTime, SecondsFormat, Utc};

/// A random (v4) UUID, lowercase, hyphenated.
pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// The current time as UTC, millisecond precision, `Z` suffix
/// (`2026-12-04T12:34:56.789Z`).
pub fn now_iso() -> String {
    format_iso(Utc::now())
}

/// Formats an instant as UTC with millisecond precision and a `Z` suffix.
pub fn format_iso(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// The number of UTF-16 code units (the unit the file format's length limits count in).
pub fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// The first `max_units` UTF-16 code units of `s`, to keep existing files
/// byte-identical. A lone surrogate cannot exist in a Rust `str`, so a pair that
/// straddles the limit is dropped whole (the result is then `max_units - 1` units
/// long in that case).
pub fn js_slice_utf16(s: &str, max_units: usize) -> &str {
    let mut units = 0;
    for (i, c) in s.char_indices() {
        let n = c.len_utf16();
        if units + n > max_units {
            return &s[..i];
        }
        units += n;
    }
    s
}

/// The characters trimmed from names and text, to keep existing files
/// byte-identical. Differs from `char::is_whitespace` on U+0085 (not trimmed) and
/// U+FEFF (trimmed).
pub fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'
            | '\u{000A}'
            | '\u{000B}'
            | '\u{000C}'
            | '\u{000D}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// Trims [`is_js_whitespace`] characters from both ends.
pub fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

/// Shortest round-trip text of a number, to keep existing files byte-identical:
/// `600` not `600.0`, `1e+21`, `1e-7`, `0` for `-0`, `NaN`, `Infinity`.
pub fn js_number_to_string(x: f64) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x == 0.0 {
        return "0".to_string();
    }
    if x.is_infinite() {
        return if x < 0.0 { "-Infinity" } else { "Infinity" }.to_string();
    }
    if x < 0.0 {
        return format!("-{}", js_number_to_string(-x));
    }
    // An integral value below 2^53 is printed as its integer digits (the shortest
    // round-trip digits of such a value, padded with zeros, are exactly those).
    if x.fract() == 0.0 && x < 9_007_199_254_740_992.0 {
        return (x as u64).to_string();
    }
    positive_number_to_string(x)
}

/// The general `Number::toString` path for a finite `x > 0`.
fn positive_number_to_string(x: f64) -> String {
    // `{:e}` yields the shortest round-tripping digits, e.g. "1.2345e-7". When two
    // k-digit candidates are equally close to `x` (an exact decimal tie) it may pick
    // the wrong one; ECMAScript picks the closest k-digit value (ties to even),
    // which is what an exact fixed-precision format of the same length produces.
    let shortest = format!("{x:e}");
    let k = shortest
        .split_once('e')
        .map_or(shortest.as_str(), |(m, _)| m)
        .chars()
        .filter(char::is_ascii_digit)
        .count();
    let exact = format!("{:.*e}", k.saturating_sub(1), x);
    let sci = if exact.parse::<f64>() == Ok(x) {
        exact
    } else {
        shortest
    };
    let (mantissa, exp) = match sci.split_once('e') {
        Some((m, e)) => (m, e.parse::<i32>().unwrap_or(0)),
        None => (sci.as_str(), 0),
    };
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i32;
    let n = exp + 1; // value = 0.<digits> * 10^n
    if k <= n && n <= 21 {
        format!("{digits}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        let (int, frac) = digits.split_at(n as usize);
        format!("{int}.{frac}")
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat((-n) as usize))
    } else {
        let e = n - 1;
        let sign = if e < 0 { '-' } else { '+' };
        let abs = e.abs();
        if k == 1 {
            format!("{digits}e{sign}{abs}")
        } else {
            format!("{}.{}e{sign}{abs}", &digits[..1], &digits[1..])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_id_is_a_lowercase_hyphenated_v4_uuid() {
        let id = new_id();
        assert_eq!(id.len(), 36);
        assert_eq!(id, id.to_lowercase());
        let parts: Vec<&str> = id.split('-').collect();
        assert_eq!(
            parts.iter().map(|p| p.len()).collect::<Vec<_>>(),
            vec![8, 4, 4, 4, 12]
        );
        assert!(parts[2].starts_with('4'), "version nibble: {id}");
        assert!(matches!(parts[3].as_bytes()[0], b'8' | b'9' | b'a' | b'b'));
        assert!(id.chars().all(|c| c == '-' || c.is_ascii_hexdigit()));
        assert_ne!(new_id(), new_id());
    }

    #[test]
    fn now_iso_has_the_exact_to_iso_string_shape() {
        let s = now_iso();
        let b = s.as_bytes();
        assert_eq!(s.len(), 24, "{s}");
        for (i, c) in b.iter().enumerate() {
            match i {
                4 | 7 => assert_eq!(*c, b'-', "{s}"),
                10 => assert_eq!(*c, b'T', "{s}"),
                13 | 16 => assert_eq!(*c, b':', "{s}"),
                19 => assert_eq!(*c, b'.', "{s}"),
                23 => assert_eq!(*c, b'Z', "{s}"),
                _ => assert!(c.is_ascii_digit(), "{s}"),
            }
        }
    }

    #[test]
    fn format_iso_matches_a_known_instant_with_millis_padding() {
        let t = DateTime::from_timestamp_millis(1_796_387_696_789).unwrap_or_default();
        assert_eq!(format_iso(t), "2026-12-04T12:34:56.789Z");
        let t = DateTime::from_timestamp_millis(1_796_387_696_007).unwrap_or_default();
        assert_eq!(format_iso(t), "2026-12-04T12:34:56.007Z");
        let t = DateTime::from_timestamp_millis(1_796_387_696_000).unwrap_or_default();
        assert_eq!(format_iso(t), "2026-12-04T12:34:56.000Z");
    }

    #[test]
    fn utf16_len_counts_code_units() {
        assert_eq!(utf16_len("abc"), 3);
        assert_eq!(utf16_len("é"), 1);
        assert_eq!(utf16_len("😀"), 2);
    }

    #[test]
    fn js_slice_utf16_cuts_by_code_units_and_drops_a_split_pair() {
        assert_eq!(js_slice_utf16("hello", 3), "hel");
        assert_eq!(js_slice_utf16("hello", 10), "hello");
        assert_eq!(js_slice_utf16("a😀b", 2), "a");
        assert_eq!(js_slice_utf16("a😀b", 3), "a😀");
        assert_eq!(js_slice_utf16("héllo", 2), "hé");
    }

    #[test]
    fn js_trim_uses_the_ecmascript_whitespace_set() {
        assert_eq!(js_trim("  \t x \n\r"), "x");
        assert_eq!(js_trim("\u{00A0}x\u{3000}"), "x");
        assert_eq!(js_trim("\u{FEFF}x\u{2028}"), "x");
        // U+0085 is not trimmed.
        assert_eq!(js_trim("\u{0085}x"), "\u{0085}x");
    }

    #[test]
    fn js_number_to_string_matches_javascript() {
        let cases: &[(f64, &str)] = &[
            (600.0, "600"),
            (0.0, "0"),
            (-0.0, "0"),
            (-5.0, "-5"),
            (0.1, "0.1"),
            (1.5, "1.5"),
            (-2.5, "-2.5"),
            (4.35, "4.35"),
            (100_000.0, "100000"),
            (9_999_999.0, "9999999"),
            (0.000001, "0.000001"),
            (0.0000015, "0.0000015"),
            (1e-7, "1e-7"),
            (1.5e-7, "1.5e-7"),
            (5e-324, "5e-324"),
            (1e20, "100000000000000000000"),
            (1e21, "1e+21"),
            (1.5e21, "1.5e+21"),
            (123_456_789_012_345_680_000.0, "123456789012345680000"),
            (9_007_199_254_740_992.0, "9007199254740992"),
            // exact decimal tie between two 17-digit candidates: ties go to the even digit
            (f64::from_bits(0x4243_fb77_aaff_2200), "171646604798.26562"),
            (f64::MAX, "1.7976931348623157e+308"),
            (f64::INFINITY, "Infinity"),
            (f64::NEG_INFINITY, "-Infinity"),
            (f64::NAN, "NaN"),
        ];
        for (x, want) in cases {
            assert_eq!(js_number_to_string(*x), *want, "for {x:?}");
        }
    }

    #[test]
    fn the_integer_fast_path_agrees_with_the_general_path() {
        let mut xs: Vec<f64> = (1..=5000).map(f64::from).collect();
        xs.extend([
            10_000.0,
            99_999.0,
            100_000.0,
            1_234_567.0,
            999_999_999_999.0,
            123_456_789_012_345.0,
            1e15,
            4_503_599_627_370_495.0,
            4_503_599_627_370_496.0,
            9_007_199_254_740_991.0,
        ]);
        // A deterministic spread of large and mid-size integers up to 2^53.
        let mut v: u64 = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..20_000 {
            v ^= v << 13;
            v ^= v >> 7;
            v ^= v << 17;
            xs.push((v >> (11 + v % 50)) as f64);
        }
        for x in xs
            .into_iter()
            .filter(|x| *x >= 1.0 && *x < 9_007_199_254_740_992.0)
        {
            assert_eq!(
                js_number_to_string(x),
                positive_number_to_string(x),
                "for {x}"
            );
        }
    }
}
