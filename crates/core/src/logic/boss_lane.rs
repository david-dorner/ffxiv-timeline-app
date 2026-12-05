//! Pure computations behind the boss lane: label strip, pins, hover/click
//! placement, and the name/Start/End label.
//!
//! | Function | What |
//! |---|---|
//! | [`phase_prefix_by_id`] | per-instance `"P{n}: "` prefix |
//! | [`pack_boss_labels`] | label-strip row packing (items + shift by `start_sec`) |
//! | [`content_height`] | strip + track height |
//! | [`hover_sec`], [`track_click_sec`] | no boss ghost / clicks in the Pre-pull section |
//! | [`hover_ghost_width_px`] | ghost width |
//! | [`is_lethal`] | marker lethal flag from the aggregate damage at that time |
//! | [`marker_layout`] | label top, label dx, leader SVG geometry, pin |
//! | [`marker_title`] | marker tooltip |
//! | [`marker_target_state`] | needs-target colouring rule |
//! | [`commit_boss_name`], [`strip_newlines`] | boss-name draft commit |
//! | [`start_is_valid`], [`start_commit`], [`end_is_valid`], titles | Start / End field rules |
//!
//! Placement click = `TimelineStore::add_boss_ability_instance(BossInstanceInput {
//! type_id, effect_time: sec, target_slot_ids: vec![] })` after the
//! `BossPlacementPicker` pick (the placement picker lists `types`; it needs no
//! further logic). Not extracted (view-only): the centring scroll-into-view effect.

use std::collections::HashMap;

use super::boss_label_packing::{clamp_label_center, pack_label_rows, PackInput, PackResult};
use super::number_format::to_locale_string;
use super::timeline_constants::{
    boss_lane_strip_height, estimate_label_width, seconds_to_timecode, BOSS_PIN_HEIGHT,
    BOSS_TRACK_HEIGHT, LABEL_HEIGHT, LABEL_ROW_GAP, STRIP_BOTTOM_PADDING,
};
use crate::domain::damage::DamageByTime;
use crate::domain::phases::phase_ordinal_for;
use crate::domain::tank_buster::tank_buster_summary;
use crate::domain::targeting::targeting_for_boss;
use crate::domain::types::{
    BossAbilityInstance, BossAbilityType, Phase, MAX_FIGHT_DURATION_SEC, MAX_PRE_PULL_SEC,
};

/// Hard ceiling on the visible width of a marker label.
/// `estimate_label_width` can exceed this for long names; clamping uses the visible
/// width so we don't over-shift labels whose extra text is invisible anyway.
pub const MAX_LABEL_WIDTH_PX: f64 = 140.0;
/// Fallback when the boss-name draft is blank.
pub const BOSS_NAME_FALLBACK: &str = "Boss Name";
/// Boss-name textarea placeholder.
pub const BOSS_NAME_PLACEHOLDER: &str = "Boss name";
pub const START_ARIA_LABEL: &str = "Timeline start (0:00 or a negative pre-pull time)";
pub const END_ARIA_LABEL: &str = "Fight end (mm:ss)";

/// Per-instance `"P{n}: "` prefix derived from the current phase list. Empty map
/// when no user-added phases exist. Used both for label-strip packing (so a prefixed
/// label's width is measured correctly) and for rendering.
pub fn phase_prefix_by_id(
    instances: &[BossAbilityInstance],
    phases: &[Phase],
) -> HashMap<String, String> {
    let mut m = HashMap::new();
    if phases.is_empty() {
        return m;
    }
    for inst in instances {
        if let Some(ord) = phase_ordinal_for(inst.effect_time, phases) {
            m.insert(inst.id.clone(), format!("P{ord}: "));
        }
    }
    m
}

/// Greedy row-packing for the label strip. Recompute whenever the instances, their
/// type names, the zoom, or the lane width changes. Lane width is fed in so labels
/// near the boundaries get the same horizontal clamp the marker applies: otherwise
/// the packer would predict overlaps from un-clamped positions and a clamped
/// end-label could collide with its in-row neighbour. Instances with an unknown type
/// are skipped. The packer positions by `effect_time * px_per_sec` from the track's
/// left edge; shifting by `start_sec` lines labels up when a Pre-pull section moves
/// that edge left of the pull.
pub fn pack_boss_labels(
    instances: &[BossAbilityInstance],
    types: &[BossAbilityType],
    prefixes: &HashMap<String, String>,
    px_per_sec: f64,
    start_sec: f64,
    lane_width_px: f64,
) -> PackResult {
    let type_map: HashMap<&str, &BossAbilityType> =
        types.iter().map(|t| (t.id.as_str(), t)).collect();
    let items: Vec<PackInput> = instances
        .iter()
        .filter_map(|inst| {
            let t = type_map.get(inst.type_id.as_str())?;
            let prefix = prefixes.get(&inst.id).map_or("", String::as_str);
            Some(PackInput {
                id: inst.id.clone(),
                effect_time: inst.effect_time - start_sec,
                name: format!("{prefix}{}", t.name),
            })
        })
        .collect();
    pack_label_rows(&items, px_per_sec, Some(lane_width_px))
}

/// `(strip_height, content_height)` for a packed row count.
pub fn content_height(row_count: usize) -> (f64, f64) {
    let strip = boss_lane_strip_height(row_count);
    (strip, strip + BOSS_TRACK_HEIGHT)
}

/// The lane is inert (no hover ghost, no clicks) until a boss ability type exists.
pub fn is_inert(type_count: usize) -> bool {
    type_count == 0
}

/// The Pre-pull section is mit-only: the boss cannot act before the pull, so the
/// boss lane shows no ghost there (`None`).
pub fn hover_sec(snapped_sec: f64) -> Option<f64> {
    (snapped_sec >= 0.0).then_some(snapped_sec)
}

/// Same rule for clicks (only clicks landing on the lane track itself count: markers
/// and the open picker have a different target). `Some(sec)` => open the placement
/// picker at `sec` and deselect the instance.
pub fn track_click_sec(snapped_sec: f64) -> Option<f64> {
    (snapped_sec >= 0.0).then_some(snapped_sec)
}

/// Ghost width: `px_per_sec` floored at 2.
pub fn hover_ghost_width_px(px_per_sec: f64) -> f64 {
    px_per_sec.max(2.0)
}

/// Lethality is computed against the aggregate damage at this marker's effect_time:
/// simultaneous hits sum, so two markers at the same time share a lethal verdict when
/// their combined damage tips any player over.
pub fn is_lethal(damage_by_time: &DamageByTime, effect_time: f64) -> bool {
    damage_by_time.get(effect_time).is_some_and(|results| {
        results
            .iter()
            .flatten()
            .any(|r| r.damage_taken_to_hp >= r.max_hp)
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeaderGeometry {
    pub svg_left: f64,
    pub svg_top: f64,
    pub svg_width: f64,
    pub svg_height: f64,
    /// Line start (label end) x inside the svg; y1 = 0.
    pub label_x: f64,
    /// Line end (pin) x inside the svg; y2 = `svg_height`.
    pub pin_x: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MarkerLayout {
    /// `"{prefix}{type name}"`.
    pub display_name: String,
    /// Marker (and pin) x: the true effect_time position.
    pub left_px: f64,
    pub label_top: f64,
    /// Label's horizontal shift from the marker (it stays inside the lane).
    pub label_dx: f64,
    /// `None` when `leader_height <= 0`.
    pub leader: Option<LeaderGeometry>,
    pub pin_top: f64,
    pub pin_height: f64,
}

/// Labels anchor to the bottom of the strip so that when the strip is taller than its
/// packed rows (`MIN_BOSS_LABEL_STRIP_HEIGHT` floor), the empty space sits above the
/// labels and they stay glued to the pins. Pin sits at the true effect_time; the
/// label can shift horizontally to stay inside the lane, so the connecting leader
/// slants.
pub fn marker_layout(
    effect_time: f64,
    display_name: &str,
    row_index: usize,
    strip_height: f64,
    start_sec: f64,
    px_per_sec: f64,
    lane_width_px: f64,
) -> MarkerLayout {
    let label_top = strip_height
        - STRIP_BOTTOM_PADDING
        - LABEL_HEIGHT
        - row_index as f64 * (LABEL_HEIGHT + LABEL_ROW_GAP);
    let label_bottom = label_top + LABEL_HEIGHT;
    // Leader line spans from label bottom down to pin top (= strip_height).
    let leader_top = label_bottom;
    let leader_height = strip_height - label_bottom;

    let natural_center = (effect_time - start_sec) * px_per_sec;
    let visible_width = estimate_label_width(display_name).min(MAX_LABEL_WIDTH_PX);
    let label_center = clamp_label_center(natural_center, visible_width, Some(lane_width_px));
    let label_dx = label_center - natural_center;
    // SVG bounding box for the leader: covers both endpoints with 1px stroke pad.
    let leader_svg_left = label_dx.min(0.0) - 1.0;
    let leader_svg_width = label_dx.abs() + 2.0;

    MarkerLayout {
        display_name: display_name.to_string(),
        left_px: natural_center,
        label_top,
        label_dx,
        leader: (leader_height > 0.0).then_some(LeaderGeometry {
            svg_left: leader_svg_left,
            svg_top: leader_top,
            svg_width: leader_svg_width,
            svg_height: leader_height,
            label_x: label_dx - leader_svg_left,
            pin_x: -leader_svg_left,
        }),
        pin_top: strip_height,
        pin_height: BOSS_PIN_HEIGHT,
    }
}

/// Marker tooltip: `"{name} @ {m:ss}\n{damage }{damage_type} · {target_pattern}"`
/// plus warning lines for unset targets / lethal.
pub fn marker_title(
    display_name: &str,
    effect_time: f64,
    ty: &BossAbilityType,
    targets_unset: bool,
    lethal: bool,
) -> String {
    let damage = if ty.base_damage > 0.0 {
        format!("{} ", to_locale_string(ty.base_damage))
    } else {
        String::new()
    };
    let tank_buster = tank_buster_summary(ty).map_or(String::new(), |s| format!("\n{s}"));
    format!(
        "{display_name} @ {}\n{damage}{} · {}{tank_buster}{}{}",
        seconds_to_timecode(effect_time),
        ty.damage_type.as_str(),
        ty.target_pattern.as_str(),
        if targets_unset {
            "\n⚠ no target picked — pick in the panel"
        } else {
            ""
        },
        if lethal {
            "\n⚠ lethal to at least one player"
        } else {
            ""
        }
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarkerTargetState {
    pub needs_target: bool,
    /// Needs a target and the selection is incomplete. The unset-target state wins the
    /// text/bg outright (yellow bg + dark text), so the type colour is suppressed
    /// there; otherwise it's painted (composing with the lethal red border and the
    /// selected blue halo).
    pub targets_unset: bool,
}

pub fn marker_target_state(inst: &BossAbilityInstance, ty: &BossAbilityType) -> MarkerTargetState {
    let t = targeting_for_boss(inst, ty);
    let needs_target = t.max_count > 0;
    MarkerTargetState {
        needs_target,
        targets_unset: needs_target && !t.is_complete,
    }
}

/// Wrapping is purely visual: strip any newlines from typing or paste.
pub fn strip_newlines(s: &str) -> String {
    s.replace('\n', "")
}

/// Boss-name draft commit (on blur / Enter): a blank draft falls back to
/// [`BOSS_NAME_FALLBACK`]; `Some(next)` => `set_boss_name(next)` (only when it
/// differs from the stored name, so a rename is one undo step). Note a non-blank
/// draft is not trimmed.
pub fn commit_boss_name(draft: &str, current: &str) -> Option<String> {
    let next = if crate::util::trim_whitespace(draft).is_empty() {
        BOSS_NAME_FALLBACK
    } else {
        draft
    };
    (next != current).then(|| next.to_string())
}

/// Start field validity: `n <= 0 && n >= -MAX_PRE_PULL_SEC`.
pub fn start_is_valid(n: f64) -> bool {
    (-MAX_PRE_PULL_SEC..=0.0).contains(&n)
}

/// Start field commit: `Err(())` (the field is painted invalid and the draft
/// reverted) when out of range, else `Ok(duration)` for
/// `set_pre_pull_duration(duration)` (`-n`).
#[allow(clippy::result_unit_err)]
pub fn start_commit(n: f64) -> Result<f64, ()> {
    if n > 0.0 || n < -MAX_PRE_PULL_SEC {
        Err(())
    } else {
        Ok(-n)
    }
}

/// Start field tooltip: `"-0:30 to 0:00 — a negative Start adds a pre-pull section"`.
pub fn start_title() -> String {
    format!(
        "{} to 0:00 — a negative Start adds a pre-pull section",
        seconds_to_timecode(-MAX_PRE_PULL_SEC)
    )
}

/// End field validity: `n >= 1 && n <= MAX_FIGHT_DURATION_SEC` (commit =
/// `set_fight_duration(n)`).
pub fn end_is_valid(n: f64) -> bool {
    (1.0..=MAX_FIGHT_DURATION_SEC).contains(&n)
}

/// End field tooltip: `"Max 30:00"`.
pub fn end_title() -> String {
    format!("Max {}", seconds_to_timecode(MAX_FIGHT_DURATION_SEC))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::{DamageType, TargetPattern};

    fn inst(id: &str, t: f64) -> BossAbilityInstance {
        BossAbilityInstance {
            id: id.into(),
            type_id: "t".into(),
            effect_time: t,
            ..BossAbilityInstance::default()
        }
    }

    fn ty(name: &str) -> BossAbilityType {
        BossAbilityType {
            id: "t".into(),
            name: name.into(),
            base_damage: 80_000.0,
            damage_type: DamageType::Physical,
            target_pattern: TargetPattern::Raidwide,
            boss_targetable: true,
            tank_buster: None,
            description: None,
        }
    }

    #[test]
    fn prefixes_follow_phase_ordinals() {
        let phases = [
            Phase {
                id: "p1".into(),
                start_time: 0.0,
                name: "A".into(),
            },
            Phase {
                id: "p2".into(),
                start_time: 60.0,
                name: "B".into(),
            },
        ];
        let m = phase_prefix_by_id(&[inst("a", 10.0), inst("b", 90.0)], &phases);
        assert_eq!(m.get("a").map(String::as_str), Some("P1: "));
        assert_eq!(m.get("b").map(String::as_str), Some("P2: "));
        assert!(phase_prefix_by_id(&[inst("a", 10.0)], &[]).is_empty());
    }

    #[test]
    fn packing_measures_the_prefixed_label_and_skips_unknown_types() {
        let prefixes = HashMap::from([("a".to_string(), "P1: ".to_string())]);
        let mut orphan = inst("z", 5.0);
        orphan.type_id = "missing".into();
        let r = pack_boss_labels(
            &[inst("a", 10.0), inst("b", 11.0), orphan],
            &[ty("Cleave")],
            &prefixes,
            10.0,
            0.0,
            6000.0,
        );
        assert_eq!(r.row_count, 2); // a and b collide at 10 px/s
        assert!(!r.row_by_instance_id.contains_key("z"));
        assert_eq!(
            content_height(2),
            (boss_lane_strip_height(2), boss_lane_strip_height(2) + 64.0)
        );
    }

    #[test]
    fn marker_layout_clamps_the_label_and_slants_the_leader() {
        // t=1 at 10 px/s: natural centre 10; "X" is 21px wide so the label shifts
        // right by 0.5 to stay inside the lane.
        let l = marker_layout(1.0, "X", 0, 64.0, 0.0, 10.0, 1000.0);
        assert_eq!(l.left_px, 10.0);
        assert_eq!(l.label_top, 64.0 - 4.0 - 18.0);
        assert_eq!(l.label_dx, 0.5);
        let leader = l.leader.expect("leader");
        assert_eq!(leader.svg_top, 60.0);
        assert_eq!(leader.svg_height, 4.0);
        assert_eq!(leader.svg_left, -1.0);
        assert_eq!(leader.svg_width, 2.5);
        assert_eq!(leader.label_x, 1.5);
        assert_eq!(leader.pin_x, 1.0);
        assert_eq!((l.pin_top, l.pin_height), (64.0, 56.0));
        // A second row sits one label + gap higher and has a taller leader.
        let l2 = marker_layout(50.0, "X", 1, 64.0, 0.0, 10.0, 1000.0);
        assert_eq!(l2.label_top, 42.0 - 22.0);
        assert_eq!(l2.label_dx, 0.0);
        assert_eq!(l2.leader.map(|g| g.svg_height), Some(26.0));
        // Pre-pull: a negative start shifts the marker right.
        assert_eq!(
            marker_layout(0.0, "X", 0, 64.0, -15.0, 10.0, 1000.0).left_px,
            150.0
        );
    }

    #[test]
    fn titles() {
        assert_eq!(
            marker_title("P1: Cleave", 150.0, &ty("Cleave"), false, false),
            "P1: Cleave @ 2:30\n80,000 physical · raidwide"
        );
        let mut t = ty("Cleave");
        t.base_damage = 0.0;
        assert_eq!(
            marker_title("Cleave", 5.0, &t, true, true),
            "Cleave @ 0:05\nphysical · raidwide\n⚠ no target picked — pick in the panel\n⚠ lethal to at least one player"
        );
        assert_eq!(
            start_title(),
            "-0:30 to 0:00 — a negative Start adds a pre-pull section"
        );
        assert_eq!(end_title(), "Max 30:00");
    }

    #[test]
    fn hover_and_click_ignore_the_pre_pull_section() {
        assert_eq!(hover_sec(-1.0), None);
        assert_eq!(hover_sec(0.0), Some(0.0));
        assert_eq!(track_click_sec(-5.0), None);
        assert_eq!(track_click_sec(12.0), Some(12.0));
        assert_eq!(hover_ghost_width_px(1.0), 2.0);
        assert_eq!(hover_ghost_width_px(12.0), 12.0);
        assert!(is_inert(0) && !is_inert(1));
    }

    #[test]
    fn boss_name_commit_and_field_validators() {
        assert_eq!(commit_boss_name("  ", "Old"), Some("Boss Name".into()));
        assert_eq!(commit_boss_name("Boss Name", "Boss Name"), None);
        assert_eq!(commit_boss_name("Twin ", "Twin"), Some("Twin ".into()));
        assert_eq!(strip_newlines("a\nb\n"), "ab");
        assert!(start_is_valid(0.0) && start_is_valid(-30.0));
        assert!(!start_is_valid(1.0) && !start_is_valid(-31.0));
        assert_eq!(start_commit(-15.0), Ok(15.0));
        assert_eq!(start_commit(5.0), Err(()));
        assert_eq!(start_commit(-31.0), Err(()));
        assert!(end_is_valid(1.0) && end_is_valid(1800.0));
        assert!(!end_is_valid(0.0) && !end_is_valid(1801.0));
    }

    #[test]
    fn marker_target_state_for_raidwide_and_targeted() {
        let raid = marker_target_state(&inst("a", 1.0), &ty("Cleave"));
        assert_eq!(
            raid,
            MarkerTargetState {
                needs_target: false,
                targets_unset: false
            }
        );
        let mut targeted = ty("Buster");
        targeted.target_pattern = TargetPattern::Targeted;
        let s = marker_target_state(&inst("a", 1.0), &targeted);
        assert!(s.needs_target && s.targets_unset);
    }

    #[test]
    fn lethal_flag_reads_the_aggregate_damage_at_the_time() {
        assert!(!is_lethal(&DamageByTime::default(), 10.0));
    }
}
