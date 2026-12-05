//! The appearance preference: whether the app follows the operating system's
//! light / dark setting or always uses one of the two. Personal config, never
//! part of any timeline file. Persisted to `appearance.json`.

use crate::json::Json;
use crate::logic::view_state::AppearanceTheme;

/// File name in the AppData directory.
pub const APPEARANCE_FILE: &str = "appearance.json";

/// What the user picked in Settings > Appearance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppearancePreference {
    /// Follow the operating system (and keep following it while the app runs).
    #[default]
    System,
    Light,
    Dark,
}

/// Menu order: (value, label).
pub const APPEARANCE_OPTIONS: [(AppearancePreference, &str); 3] = [
    (AppearancePreference::System, "System"),
    (AppearancePreference::Light, "Light"),
    (AppearancePreference::Dark, "Dark"),
];

impl AppearancePreference {
    /// The stored string value.
    pub const fn as_str(self) -> &'static str {
        match self {
            AppearancePreference::System => "system",
            AppearancePreference::Light => "light",
            AppearancePreference::Dark => "dark",
        }
    }

    fn from_str(value: &str) -> Option<Self> {
        match value {
            "system" => Some(AppearancePreference::System),
            "light" => Some(AppearancePreference::Light),
            "dark" => Some(AppearancePreference::Dark),
            _ => None,
        }
    }

    /// The theme to draw with, given what the operating system currently asks for.
    pub const fn resolve(self, system: AppearanceTheme) -> AppearanceTheme {
        match self {
            AppearancePreference::System => system,
            AppearancePreference::Light => AppearanceTheme::Light,
            AppearancePreference::Dark => AppearanceTheme::Dark,
        }
    }
}

/// Forgiving, shape-only parse. `{ "appearance": "system" | "light" | "dark" }`;
/// a file that only carries an explicit `{ "theme": "light" | "dark" }` choice is
/// honoured as that choice. Anything else degrades to [`AppearancePreference::System`].
pub fn parse_appearance(json: &str) -> AppearancePreference {
    let Some(o) = super::parse_object(json) else {
        return AppearancePreference::default();
    };
    let read = |key: &str| {
        o.get(key)
            .and_then(|v| v.as_str())
            .and_then(AppearancePreference::from_str)
    };
    read("appearance")
        .or_else(|| read("theme").filter(|p| *p != AppearancePreference::System))
        .unwrap_or_default()
}

/// Two-space-indented JSON.
pub fn serialize_appearance(p: &AppearancePreference) -> String {
    Json::obj([("appearance", Json::str(p.as_str()))]).to_pretty_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_system() {
        assert_eq!(
            AppearancePreference::default(),
            AppearancePreference::System
        );
        assert_eq!(parse_appearance("not json {"), AppearancePreference::System);
        assert_eq!(parse_appearance("[1,2]"), AppearancePreference::System);
        assert_eq!(parse_appearance("{}"), AppearancePreference::System);
        assert_eq!(
            parse_appearance(r#"{"appearance": "sepia"}"#),
            AppearancePreference::System
        );
        assert_eq!(
            parse_appearance(r#"{"appearance": 3}"#),
            AppearancePreference::System
        );
    }

    #[test]
    fn round_trips_every_value() {
        for (value, _) in APPEARANCE_OPTIONS {
            assert_eq!(parse_appearance(&serialize_appearance(&value)), value);
        }
        assert_eq!(
            serialize_appearance(&AppearancePreference::Light),
            "{\n  \"appearance\": \"light\"\n}"
        );
    }

    #[test]
    fn an_explicit_theme_choice_is_kept() {
        assert_eq!(
            parse_appearance(r#"{"theme": "light"}"#),
            AppearancePreference::Light
        );
        assert_eq!(
            parse_appearance(r#"{"theme": "dark"}"#),
            AppearancePreference::Dark
        );
        // `appearance` wins when both are present.
        assert_eq!(
            parse_appearance(r#"{"theme": "dark", "appearance": "system"}"#),
            AppearancePreference::System
        );
        assert_eq!(
            parse_appearance(r#"{"theme": "system"}"#),
            AppearancePreference::System
        );
    }

    #[test]
    fn system_follows_the_operating_system_and_explicit_choices_do_not() {
        use AppearancePreference::*;
        for system in [AppearanceTheme::Light, AppearanceTheme::Dark] {
            assert_eq!(System.resolve(system), system);
            assert_eq!(Light.resolve(system), AppearanceTheme::Light);
            assert_eq!(Dark.resolve(system), AppearanceTheme::Dark);
        }
    }

    #[test]
    fn menu_order_is_system_light_dark() {
        let labels: Vec<&str> = APPEARANCE_OPTIONS.iter().map(|(_, l)| *l).collect();
        assert_eq!(labels, ["System", "Light", "Dark"]);
    }
}
