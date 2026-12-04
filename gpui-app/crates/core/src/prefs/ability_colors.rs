//! App-global Ability color defaults. A sparse, optional per-enum text color the
//! user configures once so boss abilities read at a glance, plus which Color
//! scheme is surfaced on the single-text-channel surfaces. A personal authoring
//! preference -- NOT part of any TimelineFile, persisted to its own AppData file
//! (`ability-colors.json`) and never serialized into a timeline. Parallels the Job
//! HP default store. See CONTEXT.md -> "Appearance".

use std::collections::HashMap;

use crate::domain::types::{DamageType, TargetPattern};
use crate::js_json::Json;

/// File name in the AppData directory.
pub const ABILITY_COLORS_FILE: &str = "ability-colors.json";

/// Which Color scheme is painted on the one-text-channel surfaces (canvas Label,
/// BossAbilityPanel type rows). The Simple view ignores this and paints both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfacedScheme {
    DamageType,
    TargetPattern,
}

impl SurfacedScheme {
    pub const ALL: &'static [SurfacedScheme] =
        &[SurfacedScheme::DamageType, SurfacedScheme::TargetPattern];

    /// The string used in the JSON file (`"damage_type"` / `"target_pattern"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            SurfacedScheme::DamageType => "damage_type",
            SurfacedScheme::TargetPattern => "target_pattern",
        }
    }

    pub fn parse(s: &str) -> Option<SurfacedScheme> {
        Self::ALL.iter().copied().find(|a| a.as_str() == s)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AbilityColorConfig {
    /// hex, e.g. "#a06cff". A key is present only when the user has picked a color
    /// for that value; an absent value falls back to the theme-neutral text color.
    pub damage_type_colors: HashMap<DamageType, String>,
    pub target_pattern_colors: HashMap<TargetPattern, String>,
    pub surfaced_scheme: SurfacedScheme,
}

impl Default for AbilityColorConfig {
    /// No colors, `damage_type` scheme.
    fn default() -> Self {
        AbilityColorConfig {
            damage_type_colors: HashMap::new(),
            target_pattern_colors: HashMap::new(),
            surfaced_scheme: SurfacedScheme::DamageType,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AbilityColorsStore {
    pub config: AbilityColorConfig,
}

impl AbilityColorsStore {
    /// Set or clear one damage-type color. `None` removes the key, reverting that
    /// value to theme-neutral (mirrors blanking a Job HP field). The hex string is
    /// stored as given (no validation).
    pub fn set_damage_type_color(&mut self, ty: DamageType, hex: Option<String>) {
        match hex {
            None => {
                self.config.damage_type_colors.remove(&ty);
            }
            Some(hex) => {
                self.config.damage_type_colors.insert(ty, hex);
            }
        }
    }

    /// Set or clear one target-pattern color (see [`Self::set_damage_type_color`]).
    pub fn set_target_pattern_color(&mut self, pattern: TargetPattern, hex: Option<String>) {
        match hex {
            None => {
                self.config.target_pattern_colors.remove(&pattern);
            }
            Some(hex) => {
                self.config.target_pattern_colors.insert(pattern, hex);
            }
        }
    }

    pub fn set_surfaced_scheme(&mut self, scheme: SurfacedScheme) {
        self.config.surfaced_scheme = scheme;
    }

    /// Replace the whole config (the modal's Save commit and load-time hydration).
    pub fn set_config(&mut self, config: AbilityColorConfig) {
        self.config = config;
    }
}

/// `/^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/`.
fn is_hex_color(s: &str) -> bool {
    match s.strip_prefix('#') {
        Some(rest) => {
            (rest.len() == 3 || rest.len() == 6) && rest.bytes().all(|b| b.is_ascii_hexdigit())
        }
        None => false,
    }
}

/// Keep only known enum keys mapped to a "#hex" string; drop everything else.
fn parse_color_map<K: std::hash::Hash + Eq>(
    value: Option<&serde_json::Value>,
    parse_key: fn(&str) -> Option<K>,
) -> HashMap<K, String> {
    let mut out = HashMap::new();
    let Some(serde_json::Value::Object(obj)) = value else {
        return out;
    };
    for (key, v) in obj {
        let Some(k) = parse_key(key) else { continue };
        let Some(s) = v.as_str().filter(|s| is_hex_color(s)) else {
            continue;
        };
        out.insert(k, s.to_string());
    }
    out
}

/// Forgiving parse: a corrupt or hand-edited file degrades to a partial/empty
/// config rather than failing -- colors are a convenience, never load-blocking.
/// Unknown keys and non-"#hex" values are dropped; an invalid `surfacedScheme`
/// falls back to the "damage_type" default.
pub fn parse_ability_colors(json: &str) -> AbilityColorConfig {
    let Some(obj) = super::parse_object(json) else {
        return AbilityColorConfig::default();
    };
    AbilityColorConfig {
        damage_type_colors: parse_color_map(obj.get("damageTypeColors"), DamageType::parse),
        target_pattern_colors: parse_color_map(
            obj.get("targetPatternColors"),
            TargetPattern::parse,
        ),
        surfaced_scheme: obj
            .get("surfacedScheme")
            .and_then(|v| v.as_str())
            .and_then(SurfacedScheme::parse)
            .unwrap_or(SurfacedScheme::DamageType),
    }
}

/// Two-space-indented JSON. Color keys are written in enum order
/// (magical, physical, unaspected / raidwide, targeted, stack).
pub fn serialize_ability_colors(config: &AbilityColorConfig) -> String {
    let damage = DamageType::ALL
        .iter()
        .filter_map(|t| {
            config
                .damage_type_colors
                .get(t)
                .map(|c| (t.as_str().to_string(), Json::str(c)))
        })
        .collect();
    let pattern = TargetPattern::ALL
        .iter()
        .filter_map(|t| {
            config
                .target_pattern_colors
                .get(t)
                .map(|c| (t.as_str().to_string(), Json::str(c)))
        })
        .collect();
    Json::obj([
        ("damageTypeColors", Json::Obj(damage)),
        ("targetPatternColors", Json::Obj(pattern)),
        ("surfacedScheme", Json::str(config.surfaced_scheme.as_str())),
    ])
    .to_pretty_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dmap(pairs: &[(DamageType, &str)]) -> HashMap<DamageType, String> {
        pairs.iter().map(|(k, v)| (*k, v.to_string())).collect()
    }

    fn pmap(pairs: &[(TargetPattern, &str)]) -> HashMap<TargetPattern, String> {
        pairs.iter().map(|(k, v)| (*k, v.to_string())).collect()
    }

    // ─── Storage ────────────────────────────────────────────────────────────

    #[test]
    fn returns_the_empty_default_config_for_non_json() {
        assert_eq!(
            parse_ability_colors("not json {"),
            AbilityColorConfig {
                damage_type_colors: HashMap::new(),
                target_pattern_colors: HashMap::new(),
                surfaced_scheme: SurfacedScheme::DamageType,
            }
        );
    }

    #[test]
    fn returns_the_default_config_for_a_non_object_json_value() {
        assert_eq!(
            parse_ability_colors("[1,2,3]").surfaced_scheme,
            SurfacedScheme::DamageType
        );
        assert!(parse_ability_colors("42").damage_type_colors.is_empty());
    }

    #[test]
    fn keeps_known_enum_keys_with_valid_hex_values() {
        let cfg = parse_ability_colors(
            r##"{
              "damageTypeColors": {"magical": "#a06cff", "physical": "#abc"},
              "targetPatternColors": {"stack": "#112233"},
              "surfacedScheme": "target_pattern"
            }"##,
        );
        assert_eq!(
            cfg.damage_type_colors,
            dmap(&[
                (DamageType::Magical, "#a06cff"),
                (DamageType::Physical, "#abc")
            ])
        );
        assert_eq!(
            cfg.target_pattern_colors,
            pmap(&[(TargetPattern::Stack, "#112233")])
        );
        assert_eq!(cfg.surfaced_scheme, SurfacedScheme::TargetPattern);
    }

    #[test]
    fn drops_unknown_keys_and_non_hex_values() {
        let cfg = parse_ability_colors(
            r##"{
              "damageTypeColors": {
                "magical": "#a06cff",
                "bogus": "#ffffff",
                "physical": "red",
                "unaspected": 123
              },
              "targetPatternColors": {"raidwide": "a06cff"}
            }"##,
        );
        assert_eq!(
            cfg.damage_type_colors,
            dmap(&[(DamageType::Magical, "#a06cff")])
        );
        assert!(cfg.target_pattern_colors.is_empty());
    }

    #[test]
    fn falls_back_to_the_default_scheme_when_surfaced_scheme_is_invalid_or_missing() {
        assert_eq!(
            parse_ability_colors(r#"{"surfacedScheme": "nonsense"}"#).surfaced_scheme,
            SurfacedScheme::DamageType
        );
        assert_eq!(
            parse_ability_colors("{}").surfaced_scheme,
            SurfacedScheme::DamageType
        );
    }

    #[test]
    fn round_trips_a_configured_value_through_json() {
        let config = AbilityColorConfig {
            damage_type_colors: dmap(&[
                (DamageType::Magical, "#a06cff"),
                (DamageType::Unaspected, "#cccccc"),
            ]),
            target_pattern_colors: pmap(&[
                (TargetPattern::Raidwide, "#ff3344"),
                (TargetPattern::Targeted, "#22bbee"),
                (TargetPattern::Stack, "#33aa55"),
            ]),
            surfaced_scheme: SurfacedScheme::TargetPattern,
        };
        assert_eq!(
            parse_ability_colors(&serialize_ability_colors(&config)),
            config
        );
    }

    #[test]
    fn hex_regex_edges() {
        assert!(is_hex_color("#abc"));
        assert!(is_hex_color("#ABCDEF"));
        assert!(!is_hex_color("#abcd"));
        assert!(!is_hex_color("#abcde"));
        assert!(!is_hex_color("#abg"));
        assert!(!is_hex_color("abc"));
        assert!(!is_hex_color("#abc\n"));
        assert!(!is_hex_color("#"));
    }

    #[test]
    fn serialize_matches_the_expected_shape() {
        let config = AbilityColorConfig {
            damage_type_colors: dmap(&[(DamageType::Magical, "#a06cff")]),
            ..AbilityColorConfig::default()
        };
        assert_eq!(
            serialize_ability_colors(&config),
            "{\n  \"damageTypeColors\": {\n    \"magical\": \"#a06cff\"\n  },\n  \"targetPatternColors\": {},\n  \"surfacedScheme\": \"damage_type\"\n}"
        );
    }

    // ─── Store actions ──────────────────────────────────────────────────────

    #[test]
    fn sets_and_clears_a_damage_type_color() {
        let mut s = AbilityColorsStore::default();
        s.set_damage_type_color(DamageType::Magical, Some("#a06cff".to_string()));
        assert_eq!(
            s.config
                .damage_type_colors
                .get(&DamageType::Magical)
                .map(String::as_str),
            Some("#a06cff")
        );
        s.set_damage_type_color(DamageType::Magical, None);
        assert!(!s
            .config
            .damage_type_colors
            .contains_key(&DamageType::Magical));
    }

    #[test]
    fn sets_and_clears_a_target_pattern_color_independently() {
        let mut s = AbilityColorsStore::default();
        s.set_target_pattern_color(TargetPattern::Stack, Some("#33aa55".to_string()));
        assert_eq!(
            s.config
                .target_pattern_colors
                .get(&TargetPattern::Stack)
                .map(String::as_str),
            Some("#33aa55")
        );
        // Damage-type map is untouched.
        assert!(s.config.damage_type_colors.is_empty());
        s.set_target_pattern_color(TargetPattern::Stack, None);
        assert!(!s
            .config
            .target_pattern_colors
            .contains_key(&TargetPattern::Stack));
    }

    #[test]
    fn switches_the_surfaced_scheme() {
        let mut s = AbilityColorsStore::default();
        s.set_surfaced_scheme(SurfacedScheme::TargetPattern);
        assert_eq!(s.config.surfaced_scheme, SurfacedScheme::TargetPattern);
    }

    #[test]
    fn set_config_replaces_the_whole_config() {
        let mut s = AbilityColorsStore::default();
        s.set_config(AbilityColorConfig {
            damage_type_colors: dmap(&[(DamageType::Physical, "#ff0000")]),
            target_pattern_colors: pmap(&[(TargetPattern::Raidwide, "#00ff00")]),
            surfaced_scheme: SurfacedScheme::TargetPattern,
        });
        assert_eq!(
            s.config.damage_type_colors,
            dmap(&[(DamageType::Physical, "#ff0000")])
        );
        assert_eq!(
            s.config.target_pattern_colors,
            pmap(&[(TargetPattern::Raidwide, "#00ff00")])
        );
        assert_eq!(s.config.surfaced_scheme, SurfacedScheme::TargetPattern);
    }

    // Ability colors are app-global config, never serialized into a timeline:
    // configuring colors must not change the serialized TimelineFile.
    #[test]
    fn does_not_affect_the_serialized_timeline() {
        use crate::persistence::serialize::{new_timeline, serialize};
        let tl = new_timeline("test");
        let before = serialize(&tl);
        let mut s = AbilityColorsStore::default();
        s.set_damage_type_color(DamageType::Magical, Some("#a06cff".to_string()));
        s.set_surfaced_scheme(SurfacedScheme::TargetPattern);
        assert_eq!(serialize(&tl), before);
    }
}
