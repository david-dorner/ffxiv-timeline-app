//! Derived text colour for a boss ability under a given Color scheme. Pure
//! view-layer helper; nothing is stored on the
//! type/instance -- the colour is resolved at render time from the app-global
//! [`AbilityColorConfig`].

use crate::domain::types::{DamageType, TargetPattern};
use crate::prefs::ability_colors::{AbilityColorConfig, SurfacedScheme};

/// The user-configured `"#rrggbb"` hex for a type under a given scheme, or `None`
/// when that value is unset (the caller falls back to the theme-neutral text colour
/// -- i.e. applies the hex only when `Some`). Takes a type's damage type and
/// target pattern: pass `(ty.damage_type, ty.target_pattern)`.
pub fn ability_text_color(
    damage_type: DamageType,
    target_pattern: TargetPattern,
    scheme: SurfacedScheme,
    config: &AbilityColorConfig,
) -> Option<&str> {
    match scheme {
        SurfacedScheme::DamageType => config.damage_type_colors.get(&damage_type),
        SurfacedScheme::TargetPattern => config.target_pattern_colors.get(&target_pattern),
    }
    .map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn config() -> AbilityColorConfig {
        AbilityColorConfig {
            damage_type_colors: HashMap::from([
                (DamageType::Magical, "#a06cff".to_string()),
                (DamageType::Physical, "#ff5533".to_string()),
            ]),
            target_pattern_colors: HashMap::from([
                (TargetPattern::Raidwide, "#33aaff".to_string()),
                (TargetPattern::Stack, "#33aa55".to_string()),
            ]),
            surfaced_scheme: SurfacedScheme::DamageType,
        }
    }

    // ─── damage_type scheme ─────────────────────────────────────────────────

    #[test]
    fn damage_type_scheme_returns_the_configured_hex_for_a_set_damage_type() {
        assert_eq!(
            ability_text_color(
                DamageType::Magical,
                TargetPattern::Stack,
                SurfacedScheme::DamageType,
                &config()
            ),
            Some("#a06cff")
        );
    }

    #[test]
    fn damage_type_scheme_returns_null_for_an_unset_damage_type() {
        assert_eq!(
            ability_text_color(
                DamageType::Unaspected,
                TargetPattern::Raidwide,
                SurfacedScheme::DamageType,
                &config()
            ),
            None
        );
    }

    // ─── target_pattern scheme ──────────────────────────────────────────────

    #[test]
    fn target_pattern_scheme_returns_the_configured_hex_for_a_set_target_pattern() {
        assert_eq!(
            ability_text_color(
                DamageType::Magical,
                TargetPattern::Raidwide,
                SurfacedScheme::TargetPattern,
                &config()
            ),
            Some("#33aaff")
        );
    }

    #[test]
    fn target_pattern_scheme_returns_null_for_an_unset_target_pattern() {
        assert_eq!(
            ability_text_color(
                DamageType::Physical,
                TargetPattern::Targeted,
                SurfacedScheme::TargetPattern,
                &config()
            ),
            None
        );
    }
}
