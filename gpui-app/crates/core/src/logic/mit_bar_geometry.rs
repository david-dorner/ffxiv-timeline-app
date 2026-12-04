//! Pure pixel geometry for the mit-bar render.
//! Inputs are pre-resolved scalars (caller does the domain lookups); outputs are
//! widths and offsets the view uses directly.
//!
//! Two entry points:
//!   - [`compute_bar_geometry`]: the parent bar (active band, held/zone extensions,
//!     cooldown tail, dispel-clip backfill, tier overlays, conditional-marker anchor).
//!   - [`compute_child_geometry`]: a single child overlay on a parent bar (icon
//!     position, inner band over parent active, hashed extension past it).

use crate::domain::types::MitigationType;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarTierGeometry {
    /// Source-tier identity: the tier's `offset_seconds` in the type definition.
    /// Stable across zoom changes; serves as the view key.
    pub offset_sec: f64,
    pub left_px: f64,
    pub width_px: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BarGeometry {
    /// Bar left, in pixels from the lane origin.
    pub left_px: f64,
    /// Visible active band: the only part of the bar that drives Coverage.
    pub duration_px: f64,
    /// Headroom past the held value, out to the type's maximum (Passage of Arms).
    /// 0 when N/A.
    pub held_extension_px: f64,
    /// Extension past the active end when a gated child's exec zone exceeds the
    /// parent's duration (Sun Sign on Neutral Sect). 0 when N/A.
    pub zone_extension_px: f64,
    /// Faded tail from end-of-extensions out to effective cooldown.
    pub cooldown_tail_px: f64,
    /// Inner shading marking a shorter child exec zone (Divine Caress on
    /// Temperance). `None` => don't render the inner band.
    pub zone_inner_px: Option<f64>,
    /// Tier overlays, pre-clipped to the visible active band.
    pub tiers: Vec<BarTierGeometry>,
    /// Distance from the bar's right edge to the right edge of the visible active
    /// band: anchors the conditional-bonus marker so it sits flush against active
    /// regardless of which extensions are present.
    pub right_of_active_px: f64,
}

#[derive(Clone, Debug)]
pub struct ComputeBarGeometryArgs<'a> {
    /// Render-time effect time (drag override already applied by caller).
    pub effect_time: f64,
    /// The mit type.
    pub ty: &'a MitigationType,
    pub px_per_sec: f64,
    pub lane_duration_sec: f64,
    /// Lane left-edge time: 0 normally (`None`), negative when a Pre-pull section
    /// extends the track left of the pull. Offsets `left_px` only: widths are
    /// durations.
    pub lane_start_sec: Option<f64>,
    /// Result of `effective_cooldown_seconds()`: pre-resolved by caller.
    pub effective_cd_sec: f64,
    /// The instance state's `dispelled_at`: pre-resolved by caller.
    pub dispelled_at: Option<f64>,
    /// The drag's held duration, else the instance's active duration:
    /// pre-resolved by caller.
    pub held_duration_sec: f64,
    /// `get_gated_children_of(type.id)`: pre-resolved by caller.
    pub child_types: &'a [&'a MitigationType],
}

pub fn compute_bar_geometry(args: &ComputeBarGeometryArgs<'_>) -> BarGeometry {
    let ComputeBarGeometryArgs {
        effect_time,
        ty,
        px_per_sec,
        lane_duration_sec,
        effective_cd_sec,
        dispelled_at,
        held_duration_sec,
        child_types,
        ..
    } = *args;

    let is_held_ability = ty.min_duration_seconds.is_some();

    // Library-driven child-zone derivations. max_child_exec_zone is the largest
    // execution zone across all gated child *types* (defaults to the parent's
    // duration when a child has no override).
    let max_child_exec_zone = child_types.iter().fold(0.0_f64, |max, ct| {
        max.max(ct.execution_zone_seconds.unwrap_or(ty.duration_seconds))
    });
    let zone_extension_sec = (max_child_exec_zone - ty.duration_seconds).max(0.0);
    let child_type_with_shorter_zone = child_types.iter().find(|ct| {
        ct.execution_zone_seconds
            .is_some_and(|z| z < ty.duration_seconds)
    });

    // A bar near the end of the fight may legally extend past it; clip widths so
    // nothing renders past lane_duration_sec.
    let remaining_sec = (lane_duration_sec - effect_time).max(0.0);

    // Dispel-clip: when a consumes_many consumer (or held-truncation) shortens this
    // instance's active, the visible band ends at the dispel time and the cooldown
    // tail backfills the freed span. Total bar footprint is unchanged.
    let effective_active_sec = match dispelled_at {
        Some(d) => held_duration_sec.min(d - effect_time).max(0.0),
        None => held_duration_sec,
    };
    let visible_duration_sec = effective_active_sec.min(remaining_sec);

    // Held extension: extensible headroom for held abilities. Hidden once at max,
    // once dispelled, and for any non-held ability.
    let held_extension_sec = if is_held_ability && dispelled_at.is_none() {
        (ty.duration_seconds - held_duration_sec).max(0.0)
    } else {
        0.0
    };
    let visible_held_extension_sec = held_extension_sec
        .min(remaining_sec - visible_duration_sec)
        .max(0.0);

    let visible_zone_extension_sec = zone_extension_sec
        .min(remaining_sec - visible_duration_sec - visible_held_extension_sec)
        .max(0.0);

    // Cooldown tail visually starts AFTER the larger of (active + held ext) or the
    // max child exec zone: the off-to-off cooldown is unchanged; only the
    // active/tail split shifts.
    let visual_active_plus_zone =
        (effective_active_sec + held_extension_sec).max(max_child_exec_zone);
    let cooldown_tail_sec = (effective_cd_sec - visual_active_plus_zone).max(0.0);
    let visible_cooldown_tail_sec = cooldown_tail_sec
        .min(
            remaining_sec
                - visible_duration_sec
                - visible_held_extension_sec
                - visible_zone_extension_sec,
        )
        .max(0.0);

    let duration_px = visible_duration_sec * px_per_sec;
    let held_extension_px = visible_held_extension_sec * px_per_sec;
    let zone_extension_px = visible_zone_extension_sec * px_per_sec;
    let cooldown_tail_px = visible_cooldown_tail_sec * px_per_sec;

    let mut tiers: Vec<BarTierGeometry> = Vec::new();
    for tier in ty.tiers.as_deref().unwrap_or(&[]) {
        let tier_width_sec = tier
            .duration_seconds
            .min(visible_duration_sec - tier.offset_seconds)
            .max(0.0);
        if tier_width_sec <= 0.0 {
            continue;
        }
        tiers.push(BarTierGeometry {
            offset_sec: tier.offset_seconds,
            left_px: tier.offset_seconds * px_per_sec,
            width_px: tier_width_sec * px_per_sec,
        });
    }

    let zone_inner_px = child_type_with_shorter_zone
        .map(|ct| ct.execution_zone_seconds.unwrap_or(0.0) * px_per_sec);

    BarGeometry {
        left_px: (effect_time - args.lane_start_sec.unwrap_or(0.0)) * px_per_sec,
        duration_px,
        held_extension_px,
        zone_extension_px,
        cooldown_tail_px,
        zone_inner_px,
        tiers,
        right_of_active_px: cooldown_tail_px + held_extension_px + zone_extension_px,
    }
}

// ── Child overlay ──────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChildBandGeometry {
    pub left_px: f64,
    pub width_px: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChildGeometry {
    /// Icon position inside the parent bar, centered on the child's effect_time.
    pub icon_left_px: f64,
    /// Solid band inside the parent's active window. `None` => don't render.
    pub inner_band: Option<ChildBandGeometry>,
    /// Hashed band past the parent's active window. `None` => don't render.
    pub extension_band: Option<ChildBandGeometry>,
}

#[derive(Clone, Debug)]
pub struct ComputeChildGeometryArgs<'a> {
    /// Render-time child effect time (drag override + parent drag delta already
    /// applied by caller).
    pub child_effect_time: f64,
    /// Render-time parent effect time (parent drag delta already applied).
    pub parent_effect_time: f64,
    pub child_type: &'a MitigationType,
    pub parent_duration_sec: f64,
    pub px_per_sec: f64,
    pub lane_duration_sec: f64,
}

pub fn compute_child_geometry(args: &ComputeChildGeometryArgs<'_>) -> ChildGeometry {
    let ComputeChildGeometryArgs {
        child_effect_time,
        parent_effect_time,
        child_type,
        parent_duration_sec,
        px_per_sec,
        lane_duration_sec,
    } = *args;

    let parent_active_end = parent_effect_time + parent_duration_sec;
    let icon_left_px = (child_effect_time - parent_effect_time) * px_per_sec + px_per_sec / 2.0;

    // Any child with a duration shows its band: utility children included (their
    // empty mitigation_per_type already keeps them out of the damage math). Only
    // zero-duration types render icon-only.
    let show_band = child_type.duration_seconds > 0.0;
    if !show_band {
        return ChildGeometry {
            icon_left_px,
            inner_band: None,
            extension_band: None,
        };
    }

    let band_start = child_effect_time;
    let band_end = (child_effect_time + child_type.duration_seconds).min(lane_duration_sec);
    let inner_end = band_end.min(parent_active_end);
    let inner_width_sec = (inner_end - band_start).max(0.0);
    let ext_start = band_start.max(parent_active_end);
    let ext_width_sec = (band_end - ext_start).max(0.0);

    ChildGeometry {
        icon_left_px,
        inner_band: (inner_width_sec > 0.0).then_some(ChildBandGeometry {
            left_px: (band_start - parent_effect_time) * px_per_sec,
            width_px: inner_width_sec * px_per_sec,
        }),
        extension_band: (ext_width_sec > 0.0).then_some(ChildBandGeometry {
            left_px: (ext_start - parent_effect_time) * px_per_sec,
            width_px: ext_width_sec * px_per_sec,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::{Mechanic, MitPerType, Tier};

    // ─── Fixtures ───────────────────────────────────────────────────────────

    // Minimal valid MitigationType: only the fields geometry reads matter; the rest
    // stay at safe defaults (cooldown 30, duration 10) so the factory can be
    // specialized per-test.
    fn mit_type(id: &str) -> MitigationType {
        MitigationType {
            id: id.to_string(),
            name: id.to_string(),
            cooldown_seconds: 30.0,
            duration_seconds: 10.0,
            wiki_url: "https://example.com".to_string(),
            ..MitigationType::base()
        }
    }

    // px_per_sec = 10 keeps the math trivial: 1s == 10px.
    const PX: f64 = 10.0;

    fn bar_args<'a>(
        ty: &'a MitigationType,
        children: &'a [&'a MitigationType],
    ) -> ComputeBarGeometryArgs<'a> {
        ComputeBarGeometryArgs {
            effect_time: 0.0,
            ty,
            px_per_sec: PX,
            lane_duration_sec: 600.0,
            lane_start_sec: None,
            effective_cd_sec: ty.cooldown_seconds,
            dispelled_at: None,
            held_duration_sec: ty.duration_seconds,
            child_types: children,
        }
    }

    fn held_type() -> MitigationType {
        MitigationType {
            duration_seconds: 23.0,
            min_duration_seconds: Some(5.0),
            cooldown_seconds: 120.0,
            ..mit_type("test.held")
        }
    }

    fn child_args(child: &MitigationType) -> ComputeChildGeometryArgs<'_> {
        ComputeChildGeometryArgs {
            child_effect_time: 5.0,
            parent_effect_time: 0.0,
            child_type: child,
            parent_duration_sec: 20.0,
            px_per_sec: PX,
            lane_duration_sec: 600.0,
        }
    }

    // ─── Parent bar ─────────────────────────────────────────────────────────

    #[test]
    fn normal_bar_active_band_plus_cooldown_tail_no_extensions() {
        let ty = mit_type("test.normal");
        let geo = compute_bar_geometry(&bar_args(&ty, &[]));
        assert_eq!(geo.left_px, 0.0);
        assert_eq!(geo.duration_px, 100.0); // 10s x 10
        assert_eq!(geo.held_extension_px, 0.0);
        assert_eq!(geo.zone_extension_px, 0.0);
        assert_eq!(geo.cooldown_tail_px, 200.0); // (30 - 10) x 10
        assert_eq!(geo.zone_inner_px, None);
        assert_eq!(geo.tiers, vec![]);
        assert_eq!(geo.right_of_active_px, 200.0);
    }

    #[test]
    fn lane_edge_clip_widths_clip_to_remaining_seconds() {
        let ty = mit_type("test.normal");
        let geo = compute_bar_geometry(&ComputeBarGeometryArgs {
            effect_time: 95.0,
            lane_duration_sec: 100.0,
            ..bar_args(&ty, &[])
        });
        assert_eq!(geo.left_px, 950.0);
        assert_eq!(geo.duration_px, 50.0); // min(10s, 5s) x 10
        assert_eq!(geo.cooldown_tail_px, 0.0); // nothing left after the active band
    }

    #[test]
    fn held_ability_at_min_duration_held_extension_px_fills_headroom_up_to_max() {
        let held = held_type();
        let geo = compute_bar_geometry(&ComputeBarGeometryArgs {
            held_duration_sec: 5.0,
            effective_cd_sec: 120.0,
            ..bar_args(&held, &[])
        });
        assert_eq!(geo.duration_px, 50.0); // 5s active
        assert_eq!(geo.held_extension_px, 180.0); // 23 - 5 = 18s
        assert_eq!(geo.cooldown_tail_px, 970.0); // 120 - 23 = 97s
    }

    #[test]
    fn held_ability_at_max_duration_held_extension_px_is_0() {
        let held = held_type();
        let geo = compute_bar_geometry(&ComputeBarGeometryArgs {
            held_duration_sec: 23.0,
            effective_cd_sec: 120.0,
            ..bar_args(&held, &[])
        });
        assert_eq!(geo.duration_px, 230.0);
        assert_eq!(geo.held_extension_px, 0.0);
        assert_eq!(geo.cooldown_tail_px, 970.0);
    }

    #[test]
    fn zone_extension_sun_sign_on_neutral_sect_tail_anchors_past_the_zone() {
        let parent = MitigationType {
            duration_seconds: 20.0,
            cooldown_seconds: 120.0,
            ..mit_type("test.zone-parent")
        };
        let sun_sign = MitigationType {
            duration_seconds: 15.0,
            execution_zone_seconds: Some(30.0),
            ..mit_type("test.sun-sign")
        };
        let children = [&sun_sign];
        let geo = compute_bar_geometry(&ComputeBarGeometryArgs {
            effective_cd_sec: 120.0,
            held_duration_sec: 20.0,
            ..bar_args(&parent, &children)
        });
        assert_eq!(geo.duration_px, 200.0); // 20s active
        assert_eq!(geo.zone_extension_px, 100.0); // (30 - 20) x 10
        assert_eq!(geo.cooldown_tail_px, 900.0); // 120 - 30 = 90s (tail anchors past zone, not active)
        assert_eq!(geo.zone_inner_px, None);
    }

    #[test]
    fn zone_inner_divine_caress_on_temperance_zone_inner_px_defined_when_child_zone_lt_parent() {
        let parent = MitigationType {
            duration_seconds: 20.0,
            cooldown_seconds: 120.0,
            ..mit_type("test.zone-parent")
        };
        let divine_caress = MitigationType {
            duration_seconds: 8.0,
            execution_zone_seconds: Some(10.0),
            ..mit_type("test.divine-caress")
        };
        let children = [&divine_caress];
        let geo = compute_bar_geometry(&ComputeBarGeometryArgs {
            effective_cd_sec: 120.0,
            held_duration_sec: 20.0,
            ..bar_args(&parent, &children)
        });
        assert_eq!(geo.zone_inner_px, Some(100.0)); // 10s x 10
        assert_eq!(geo.zone_extension_px, 0.0); // child zone is shorter, not longer
    }

    #[test]
    fn dispel_clip_active_band_truncates_cooldown_tail_backfills_the_freed_span() {
        let coat = MitigationType {
            duration_seconds: 10.0,
            cooldown_seconds: 120.0,
            ..mit_type("test.coat")
        };
        let geo = compute_bar_geometry(&ComputeBarGeometryArgs {
            effective_cd_sec: 120.0,
            held_duration_sec: 10.0,
            dispelled_at: Some(8.0),
            ..bar_args(&coat, &[])
        });
        assert_eq!(geo.duration_px, 80.0); // 8s active (dispelled at t=8)
        assert_eq!(geo.cooldown_tail_px, 1120.0); // 120 - 8 = 112s: total footprint preserved
        assert_eq!(geo.duration_px + geo.cooldown_tail_px, 1200.0); // effective_cd_sec x px_per_sec
    }

    #[test]
    fn dispel_cancels_held_extension_held_extension_px_is_0_even_on_held_abilities() {
        let held = held_type();
        let geo = compute_bar_geometry(&ComputeBarGeometryArgs {
            effective_cd_sec: 120.0,
            held_duration_sec: 10.0,
            dispelled_at: Some(8.0),
            ..bar_args(&held, &[])
        });
        assert_eq!(geo.duration_px, 80.0); // dispelled mid-hold
        assert_eq!(geo.held_extension_px, 0.0); // dispel kills the extension
    }

    #[test]
    fn right_of_active_px_invariant_sum_of_cooldown_tail_held_ext_and_zone_ext() {
        // Synthetic combo: held ability with a gated child whose exec zone exceeds
        // duration. No real ability today combines both, but the invariant must hold.
        let held_zoned = MitigationType {
            duration_seconds: 20.0,
            min_duration_seconds: Some(10.0),
            cooldown_seconds: 120.0,
            ..mit_type("test.held-zoned")
        };
        let zone_child = MitigationType {
            duration_seconds: 10.0,
            execution_zone_seconds: Some(30.0),
            ..mit_type("test.zone-child")
        };
        let children = [&zone_child];
        let geo = compute_bar_geometry(&ComputeBarGeometryArgs {
            effective_cd_sec: 120.0,
            held_duration_sec: 15.0,
            ..bar_args(&held_zoned, &children)
        });
        // visual_active_plus_zone = max(15 + 5, 30) = 30; cooldown_tail = 120 - 30 = 90s.
        assert_eq!(geo.held_extension_px, 50.0); // (20 - 15) x 10
        assert_eq!(geo.zone_extension_px, 100.0); // (30 - 20) x 10
        assert_eq!(geo.cooldown_tail_px, 900.0);
        assert_eq!(
            geo.right_of_active_px,
            geo.cooldown_tail_px + geo.held_extension_px + geo.zone_extension_px
        );
        assert_eq!(geo.right_of_active_px, 1050.0);
    }

    #[test]
    fn tier_overlay_clipping_straddling_tier_clips_to_visible_active_tier_past_active_is_skipped() {
        let tiered = MitigationType {
            duration_seconds: 8.0,
            cooldown_seconds: 30.0,
            tiers: Some(vec![
                Tier {
                    offset_seconds: 0.0,
                    duration_seconds: 4.0,
                    mitigation_per_type: MitPerType::with_all(10.0),
                },
                Tier {
                    offset_seconds: 6.0,
                    duration_seconds: 5.0,
                    mitigation_per_type: MitPerType::with_all(5.0),
                }, // straddles
                Tier {
                    offset_seconds: 10.0,
                    duration_seconds: 2.0,
                    mitigation_per_type: MitPerType::with_all(5.0),
                }, // fully past
            ]),
            ..mit_type("test.tiered")
        };
        let geo = compute_bar_geometry(&ComputeBarGeometryArgs {
            held_duration_sec: 8.0,
            effective_cd_sec: 30.0,
            ..bar_args(&tiered, &[])
        });
        assert_eq!(
            geo.tiers,
            vec![
                BarTierGeometry {
                    offset_sec: 0.0,
                    left_px: 0.0,
                    width_px: 40.0
                }, // tier 1, full
                BarTierGeometry {
                    offset_sec: 6.0,
                    left_px: 60.0,
                    width_px: 20.0
                }, // tier 2 clipped from 5s to 2s
            ]
        );
    }

    // ─── Child overlay ──────────────────────────────────────────────────────

    fn band(left_px: f64, width_px: f64) -> Option<ChildBandGeometry> {
        Some(ChildBandGeometry { left_px, width_px })
    }

    #[test]
    fn inner_band_only_child_duration_fits_inside_parent_active() {
        let c = MitigationType {
            duration_seconds: 10.0,
            ..mit_type("test.c")
        };
        let geo = compute_child_geometry(&ComputeChildGeometryArgs {
            child_effect_time: 5.0,
            parent_effect_time: 0.0,
            parent_duration_sec: 20.0,
            ..child_args(&c)
        });
        assert_eq!(geo.icon_left_px, 55.0); // (5 - 0) x 10 + px_per_sec/2
        assert_eq!(geo.inner_band, band(50.0, 100.0));
        assert_eq!(geo.extension_band, None);
    }

    #[test]
    fn extension_band_only_child_cast_at_parent_active_end() {
        let c = MitigationType {
            duration_seconds: 5.0,
            ..mit_type("test.c")
        };
        let geo = compute_child_geometry(&ComputeChildGeometryArgs {
            child_effect_time: 10.0,
            parent_effect_time: 0.0,
            parent_duration_sec: 10.0,
            ..child_args(&c)
        });
        assert_eq!(geo.icon_left_px, 105.0);
        assert_eq!(geo.inner_band, None);
        assert_eq!(geo.extension_band, band(100.0, 50.0));
    }

    #[test]
    fn mixed_child_duration_straddles_parent_active_end() {
        let c = MitigationType {
            duration_seconds: 10.0,
            ..mit_type("test.c")
        };
        let geo = compute_child_geometry(&ComputeChildGeometryArgs {
            child_effect_time: 5.0,
            parent_effect_time: 0.0,
            parent_duration_sec: 10.0,
            ..child_args(&c)
        });
        assert_eq!(geo.inner_band, band(50.0, 50.0));
        assert_eq!(geo.extension_band, band(100.0, 50.0));
    }

    #[test]
    fn utility_child_bands_render_same_as_mit_children() {
        let c = MitigationType {
            mechanic: Mechanic::Utility,
            duration_seconds: 10.0,
            ..mit_type("test.c")
        };
        let geo = compute_child_geometry(&child_args(&c));
        assert_eq!(geo.icon_left_px, 55.0);
        assert_eq!(geo.inner_band, band(50.0, 100.0));
        assert_eq!(geo.extension_band, None);
    }

    #[test]
    fn zero_duration_child_icon_only_no_bands() {
        let c = MitigationType {
            mechanic: Mechanic::Utility,
            duration_seconds: 0.0,
            ..mit_type("test.c")
        };
        let geo = compute_child_geometry(&child_args(&c));
        assert_eq!(geo.inner_band, None);
        assert_eq!(geo.extension_band, None);
        assert_eq!(geo.icon_left_px, 55.0);
    }

    #[test]
    fn lane_edge_clip_band_end_clips_to_lane_duration_sec() {
        let c = MitigationType {
            duration_seconds: 15.0,
            ..mit_type("test.c")
        };
        let geo = compute_child_geometry(&ComputeChildGeometryArgs {
            child_effect_time: 85.0,
            parent_effect_time: 80.0,
            parent_duration_sec: 20.0,
            lane_duration_sec: 100.0,
            ..child_args(&c)
        });
        // band_end = min(85+15, 100) = 100; parent_active_end = 100.
        assert_eq!(geo.inner_band, band(50.0, 150.0));
        assert_eq!(geo.extension_band, None);
    }
}
