//! The user's number and time conventions, used when formatting numbers and
//! wall-clock times without an explicit locale. The app reads the symbols from the
//! operating system once at start and
//! [`install`]s them; until then (and in tests) the `en-US` conventions apply.
//!
//! Everything here is pure: the platform lookup lives in the app crate.

use std::sync::OnceLock;

/// Decimal and grouping symbols and the wall-clock pattern of one locale. The time
/// pattern uses the Windows `LOCALE_STIMEFORMAT` syntax (`h:mm:ss tt`, `HH:mm:ss`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocaleSymbols {
    pub decimal: String,
    pub group: String,
    /// Digit group sizes from the decimal point leftwards (`[3]`, Indian `[3, 2]`).
    pub grouping: Vec<usize>,
    /// Whether the last size repeats (Windows `3;0`) or ends the grouping (`3`).
    pub repeat_last_group: bool,
    pub time_pattern: String,
    pub am: String,
    pub pm: String,
}

impl Default for LocaleSymbols {
    fn default() -> Self {
        Self {
            decimal: ".".to_string(),
            group: ",".to_string(),
            grouping: vec![3],
            repeat_last_group: true,
            time_pattern: "h:mm:ss tt".to_string(),
            am: "AM".to_string(),
            pm: "PM".to_string(),
        }
    }
}

static LOCALE: OnceLock<LocaleSymbols> = OnceLock::new();

/// Sets the process-wide locale. Only the first call has an effect; returns whether it
/// was the first.
pub fn install(symbols: LocaleSymbols) -> bool {
    LOCALE.set(symbols).is_ok()
}

/// The installed locale, `en-US` until [`install`] runs.
pub fn current() -> &'static LocaleSymbols {
    LOCALE.get_or_init(LocaleSymbols::default)
}

/// Parses a Windows `LOCALE_SGROUPING` string: `3;0` is `([3], repeat)`, `3;2;0` is
/// `([3, 2], repeat)`, `3` is `([3], no repeat)` and `0` (or empty) is no grouping.
pub fn parse_grouping(spec: &str) -> (Vec<usize>, bool) {
    let mut sizes: Vec<usize> = spec
        .split(';')
        .filter_map(|part| part.trim().parse().ok())
        .collect();
    let repeat = sizes.last() == Some(&0);
    if repeat {
        sizes.pop();
    }
    if sizes.is_empty() || sizes.contains(&0) {
        return (Vec::new(), false);
    }
    (sizes, repeat)
}

impl LocaleSymbols {
    /// Inserts the group separator into a run of integer digits.
    pub fn group_digits(&self, digits: &str) -> String {
        let chars: Vec<char> = digits.chars().collect();
        let mut cuts = Vec::new(); // positions (from the right) that get a separator
        let mut position = 0;
        for (i, size) in self.grouping.iter().enumerate() {
            position += size;
            let last = i + 1 == self.grouping.len();
            if last && self.repeat_last_group {
                while position < chars.len() {
                    cuts.push(position);
                    position += size;
                }
            } else if position < chars.len() {
                cuts.push(position);
            }
        }
        let mut out = String::new();
        for (i, c) in chars.iter().enumerate() {
            if i > 0 && cuts.contains(&(chars.len() - i)) {
                out.push_str(&self.group);
            }
            out.push(*c);
        }
        out
    }

    /// The wall-clock time in this locale's pattern.
    pub fn format_time(&self, hour: u32, minute: u32, second: u32) -> String {
        let pm = hour >= 12;
        let designator = if pm { &self.pm } else { &self.am };
        let hour12 = match hour % 12 {
            0 => 12,
            h => h,
        };
        let mut out = String::new();
        let mut chars = self.time_pattern.chars().peekable();
        while let Some(c) = chars.next() {
            let mut run = 1;
            if matches!(c, 'h' | 'H' | 'm' | 's' | 't') {
                while chars.peek() == Some(&c) {
                    chars.next();
                    run += 1;
                }
            }
            let two = |v: u32, run: usize| {
                if run >= 2 {
                    format!("{v:02}")
                } else {
                    v.to_string()
                }
            };
            match c {
                'h' => out.push_str(&two(hour12, run)),
                'H' => out.push_str(&two(hour, run)),
                'm' => out.push_str(&two(minute, run)),
                's' => out.push_str(&two(second, run)),
                't' if run >= 2 => out.push_str(designator),
                't' => out.extend(designator.chars().next()),
                '\'' => {
                    // Quoted literal; `''` is an apostrophe.
                    while let Some(q) = chars.next() {
                        if q == '\'' {
                            if chars.peek() == Some(&'\'') {
                                chars.next();
                                out.push('\'');
                            } else {
                                break;
                            }
                        } else {
                            out.push(q);
                        }
                    }
                }
                other => out.push(other),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn german() -> LocaleSymbols {
        LocaleSymbols {
            decimal: ",".into(),
            group: ".".into(),
            time_pattern: "HH:mm:ss".into(),
            ..LocaleSymbols::default()
        }
    }

    #[test]
    fn default_is_en_us() {
        let en = LocaleSymbols::default();
        assert_eq!(en.group_digits("1234567"), "1,234,567");
        assert_eq!(en.group_digits("123"), "123");
        assert_eq!(en.group_digits("1234"), "1,234");
        assert_eq!(en.format_time(15, 5, 9), "3:05:09 PM");
        assert_eq!(en.format_time(0, 0, 0), "12:00:00 AM");
        assert_eq!(en.format_time(12, 30, 0), "12:30:00 PM");
    }

    #[test]
    fn twenty_four_hour_pattern_pads_the_hour() {
        let de = german();
        assert_eq!(de.format_time(15, 5, 9), "15:05:09");
        assert_eq!(de.format_time(9, 5, 9), "09:05:09");
        assert_eq!(de.group_digits("1234567"), "1.234.567");
    }

    #[test]
    fn unpadded_and_literal_patterns() {
        let l = LocaleSymbols {
            time_pattern: "H.mm.ss 'Uhr' t".into(),
            ..LocaleSymbols::default()
        };
        assert_eq!(l.format_time(9, 5, 9), "9.05.09 Uhr A");
        let q = LocaleSymbols {
            time_pattern: "h 'o''clock' tt".into(),
            ..LocaleSymbols::default()
        };
        assert_eq!(q.format_time(15, 0, 0), "3 o'clock PM");
    }

    #[test]
    fn grouping_specs() {
        assert_eq!(parse_grouping("3;0"), (vec![3], true));
        assert_eq!(parse_grouping("3;2;0"), (vec![3, 2], true));
        assert_eq!(parse_grouping("3"), (vec![3], false));
        assert_eq!(parse_grouping("0"), (vec![], false));
        assert_eq!(parse_grouping(""), (vec![], false));
    }

    #[test]
    fn indian_and_unrepeated_grouping() {
        let indian = LocaleSymbols {
            grouping: vec![3, 2],
            repeat_last_group: true,
            ..LocaleSymbols::default()
        };
        assert_eq!(indian.group_digits("12345678"), "1,23,45,678");
        let once = LocaleSymbols {
            grouping: vec![3],
            repeat_last_group: false,
            ..LocaleSymbols::default()
        };
        assert_eq!(once.group_digits("12345678"), "12345,678");
        let none = LocaleSymbols {
            grouping: vec![],
            ..LocaleSymbols::default()
        };
        assert_eq!(none.group_digits("1234567"), "1234567");
    }
}
