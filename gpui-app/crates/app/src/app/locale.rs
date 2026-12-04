//! The user's regional settings, read once at start for the number and time text of the
//! UI. Other platforms keep the `en-US` conventions.

use ffxiv_timeline_core::logic::locale::LocaleSymbols;

/// Reads the system locale and installs it for the core crate's number and time formatting.
pub fn install_system_locale() {
    if let Some(symbols) = system_symbols() {
        ffxiv_timeline_core::logic::locale::install(symbols);
    }
}

#[cfg(windows)]
fn system_symbols() -> Option<LocaleSymbols> {
    use ffxiv_timeline_core::logic::locale::parse_grouping;
    use windows::Win32::Globalization::{
        LOCALE_S1159, LOCALE_S2359, LOCALE_SDECIMAL, LOCALE_SGROUPING, LOCALE_STHOUSAND,
        LOCALE_STIMEFORMAT,
    };

    let (grouping, repeat_last_group) = parse_grouping(&win::locale_info(LOCALE_SGROUPING)?);
    Some(LocaleSymbols {
        decimal: win::locale_info(LOCALE_SDECIMAL)?,
        group: win::locale_info(LOCALE_STHOUSAND)?,
        grouping,
        repeat_last_group,
        time_pattern: win::locale_info(LOCALE_STIMEFORMAT)?,
        am: win::locale_info(LOCALE_S1159)?,
        pm: win::locale_info(LOCALE_S2359)?,
    })
}

#[cfg(not(windows))]
fn system_symbols() -> Option<LocaleSymbols> {
    None
}

/// The only FFI of the app: one `GetLocaleInfoEx` call.
#[cfg(windows)]
mod win {
    use windows::{core::PCWSTR, Win32::Globalization::GetLocaleInfoEx};

    /// One string of the user's default locale (`LOCALE_NAME_USER_DEFAULT` is a null
    /// name), e.g. the decimal separator. `None` when the lookup fails.
    pub fn locale_info(kind: u32) -> Option<String> {
        let mut buffer = [0u16; 128];
        // SAFETY: `buffer` is valid and writable for its whole length, which is the
        // capacity passed to the call; the null locale name selects the user default.
        let written = unsafe { GetLocaleInfoEx(PCWSTR::null(), kind, Some(&mut buffer)) };
        // `written` counts the terminating NUL; 0 is a failure.
        let len = usize::try_from(written).ok()?.checked_sub(1)?;
        String::from_utf16(buffer.get(..len)?).ok()
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn reads_the_user_locale() {
        let symbols = system_symbols().expect("GetLocaleInfoEx failed");
        println!("{symbols:?}");
        assert!(!symbols.decimal.is_empty());
        assert!(!symbols.time_pattern.is_empty());
        let shown = symbols.format_time(15, 5, 9);
        assert!(shown.contains("05"), "{shown}");
    }
}
