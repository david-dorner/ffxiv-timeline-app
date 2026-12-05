//! Sizing inputs for potency barriers: the healer's Mind and the potency-to-HP
//! conversion.

use std::collections::HashMap;

use super::cast_resolution::{resolved_form, ResolvedCast};
use super::mit_windows::InstanceWindow;
use super::types::{
    instance_active_duration_seconds, instance_reaches, round_half_up, Barrier, BarrierKind,
    ElapsedScale, FormBarrier, HealDirection, HealModifier, MitigationInstance, MitigationType,
    PlayerSlot,
};

/// Default healer Mind at level 100 in current raid gear.
pub const MIND_DEFAULT: f64 = 6_490.0;
/// Lowest accepted Mind.
pub const MIND_MIN: f64 = 100.0;
/// Highest accepted Mind.
pub const MIND_MAX: f64 = 20_000.0;
/// Lowest accepted Strength.
pub const STRENGTH_MIN: f64 = 100.0;
/// Highest accepted Strength.
pub const STRENGTH_MAX: f64 = 20_000.0;
/// HP of a tank's potency barrier per point of potency and Strength (85 / 10,000).
/// Measured on Bloodwhetting: 400 potency at 6,127 Strength is about 20,860 HP,
/// against 20,832 from this factor.
pub const TANK_POTENCY_FACTOR: f64 = 0.0085;
/// What a pet's listed potency is scaled by (the fairy's Consolation shield).
pub const PET_POTENCY_FACTOR: f64 = 0.65;

/// Rounds to a whole number and clamps into `MIND_MIN..=MIND_MAX`.
pub fn clamp_mind(n: f64) -> f64 {
    MIND_MAX.min(MIND_MIN.max(round_half_up(n)))
}

/// The slot's Mind, clamped; `MIND_DEFAULT` when the slot has none (or a
/// non-finite one).
pub fn slot_mind(slot: &PlayerSlot) -> f64 {
    slot.mind
        .filter(|m| m.is_finite())
        .map(clamp_mind)
        .unwrap_or(MIND_DEFAULT)
}

/// Rounds to a whole number and clamps into `STRENGTH_MIN..=STRENGTH_MAX`.
pub fn clamp_strength(n: f64) -> f64 {
    STRENGTH_MAX.min(STRENGTH_MIN.max(round_half_up(n)))
}

/// The slot's Strength, clamped; `None` when the slot has none (or a non-finite one).
pub fn slot_strength(slot: &PlayerSlot) -> Option<f64> {
    slot.strength.filter(|s| s.is_finite()).map(clamp_strength)
}

/// Unrounded HP of a tank's potency barrier: potency x Strength x 0.0085. The
/// factor is applied as 85 / 10,000 so a result that lands on a half (Guardian at
/// 6,127 Strength is 52,079.5) is exact and rounds up like every other pool size.
pub fn tank_potency_hp(potency: f64, strength: f64) -> f64 {
    potency * strength * 85.0 / 10_000.0
}

/// Unrounded HP of a potency barrier before healing modifiers.
pub fn potency_hp(potency: f64, mind: f64) -> f64 {
    potency * mind * 81.0 / 10_000.0
}

/// What a critical heal multiplies a potency barrier by.
///
/// The game's multiplier is `(1400 + floor(200 x (Critical Hit - 420) / 2780)) / 1000`.
/// Current best-in-slot healer sets carry 3,300 to 3,470 Critical Hit, which gives
/// 1.607 to 1.619; a low-crit set (2,800) gives 1.571. 1.6 is within 2% of all of
/// them, so no Critical Hit value is asked for.
pub const CRIT_HEAL_MULTIPLIER: f64 = 1.6;

/// The barrier a cast applies: that of the form it resolved to, else the
/// type's own. `None` when the cast has no barrier in that form.
pub fn resolved_barrier<'t>(
    ty: &'t MitigationType,
    resolved: Option<&ResolvedCast>,
) -> Option<&'t Barrier> {
    match resolved_form(ty, resolved).map(|f| &f.barrier) {
        None | Some(FormBarrier::Keep) => ty.barrier.as_ref(),
        Some(FormBarrier::Remove) => None,
        Some(FormBarrier::Replace(barrier)) => Some(barrier),
    }
}

/// Whether a cast's barrier is sized as a critical heal: a prime forced it or
/// the instance declares it, and the barrier is a potency barrier with a crit
/// rule. Anything else ignores the flag.
pub fn barrier_is_critical(
    barrier: &Barrier,
    inst: &MitigationInstance,
    resolved: Option<&ResolvedCast>,
) -> bool {
    barrier.kind == BarrierKind::Potency
        && barrier.crit.is_some()
        && resolved.map_or(inst.crit, |r| r.crit)
}

/// How many steps along `scale.values` a barrier cast `elapsed_seconds` after
/// its parent has moved: one per full `every_seconds`, stopping at the last value.
pub fn elapsed_scale_step(scale: &ElapsedScale, elapsed_seconds: f64) -> usize {
    let last = scale.values.len().saturating_sub(1);
    if scale.every_seconds <= 0.0 || elapsed_seconds.is_nan() || elapsed_seconds <= 0.0 {
        return 0;
    }
    // The nudge keeps a difference of two decimal times (9.3 - 0.3) from
    // landing just under a whole step.
    let steps = (elapsed_seconds / scale.every_seconds + 1e-9).floor();
    if steps >= last as f64 {
        last
    } else {
        steps as usize
    }
}

/// The barrier value at `elapsed_seconds` after the parent's cast; `None` for
/// a scale without values.
pub fn elapsed_scale_value(scale: &ElapsedScale, elapsed_seconds: f64) -> Option<f64> {
    scale
        .values
        .get(elapsed_scale_step(scale, elapsed_seconds))
        .copied()
}

/// One mit instance that carries a healing modifier.
struct Carrier<'a> {
    instance: &'a MitigationInstance,
    modifier: HealModifier,
    ty: &'a MitigationType,
    /// Last second of the instance's resolved window (inclusive).
    window_end: f64,
}

/// Every healing modifier of a timeline's mit instances, resolved once per
/// damage walk so a barrier seed only scans the instances that carry one.
pub struct HealMods<'a> {
    carriers: Vec<Carrier<'a>>,
    dispelled_ends: &'a HashMap<String, f64>,
    effective_ends: &'a HashMap<String, HashMap<String, f64>>,
}

impl<'a> HealMods<'a> {
    /// `mit_types[i]` is the library type of `all_mits[i]`. `instance_windows`,
    /// `dispelled_ends` and `effective_ends` come from `precompute_mit_windows`.
    pub fn new(
        all_mits: &'a [MitigationInstance],
        mit_types: &[Option<&'a MitigationType>],
        instance_windows: &HashMap<String, InstanceWindow>,
        dispelled_ends: &'a HashMap<String, f64>,
        effective_ends: &'a HashMap<String, HashMap<String, f64>>,
    ) -> Self {
        let carriers = all_mits
            .iter()
            .zip(mit_types)
            .filter_map(|(m, ty)| {
                let ty = (*ty)?;
                let modifier = ty.heal_modifier?;
                Some(Carrier {
                    instance: m,
                    modifier,
                    ty,
                    window_end: match instance_windows.get(&m.id) {
                        Some(w) => w.end,
                        None => m.effect_time + instance_active_duration_seconds(ty, Some(m)),
                    },
                })
            })
            .collect();
        HealMods {
            carriers,
            dispelled_ends,
            effective_ends,
        }
    }

    /// Product of the modifiers active at `t` on a potency barrier cast by
    /// `caster_id` and received by `recipient_id`. A `given` modifier counts only
    /// for its own caster; a `received` one for every recipient its type reaches.
    /// Windows are inclusive at both ends, and a dispel, a cut window end or a
    /// same-group refresh ends a modifier at that second.
    pub fn factor(&self, caster_id: &str, recipient_id: &str, barrier_is_gcd: bool, t: f64) -> f64 {
        let mut f = 1.0;
        for c in &self.carriers {
            let m = c.instance;
            let h = &c.modifier;
            if h.gcd_only && !barrier_is_gcd {
                continue;
            }
            if t < m.effect_time || t > c.window_end {
                continue;
            }
            match h.direction {
                HealDirection::Given => {
                    if m.player_slot_id != caster_id {
                        continue;
                    }
                    if self.dispelled_ends.get(&m.id).is_some_and(|&end| t >= end) {
                        continue;
                    }
                }
                HealDirection::Received => {
                    if !instance_reaches(c.ty, m, recipient_id) {
                        continue;
                    }
                    if self
                        .effective_ends
                        .get(&m.id)
                        .and_then(|ends| ends.get(recipient_id))
                        .is_some_and(|&end| t >= end)
                    {
                        continue;
                    }
                }
            }
            f *= 1.0 + h.pct / 100.0;
        }
        f
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::cast_resolution::resolve_casts;
    use crate::domain::test_support::{lookup_in, standard_roster};
    use crate::domain::types::{FormRule, Job, MitForm};

    #[test]
    fn clamp_mind_rounds_and_clamps() {
        assert_eq!(clamp_mind(50.0), 100.0);
        assert_eq!(clamp_mind(99_999.0), 20_000.0);
        assert_eq!(clamp_mind(6_490.4), 6_490.0);
        assert_eq!(clamp_mind(6_490.5), 6_491.0);
        assert_eq!(clamp_mind(100.0), 100.0);
        assert_eq!(clamp_mind(20_000.0), 20_000.0);
    }

    #[test]
    fn clamp_strength_rounds_and_clamps() {
        assert_eq!(clamp_strength(50.0), 100.0);
        assert_eq!(clamp_strength(99_999.0), 20_000.0);
        assert_eq!(clamp_strength(6_127.4), 6_127.0);
        assert_eq!(clamp_strength(6_127.5), 6_128.0);
    }

    #[test]
    fn slot_strength_is_none_without_one_and_clamps() {
        let mut slot = PlayerSlot::new("s0", Job::WAR);
        assert_eq!(slot_strength(&slot), None);
        slot.strength = Some(6_127.0);
        assert_eq!(slot_strength(&slot), Some(6_127.0));
        slot.strength = Some(5.0);
        assert_eq!(slot_strength(&slot), Some(STRENGTH_MIN));
        slot.strength = Some(1e9);
        assert_eq!(slot_strength(&slot), Some(STRENGTH_MAX));
        slot.strength = Some(f64::NAN);
        assert_eq!(slot_strength(&slot), None);
    }

    #[test]
    fn tank_potency_hp_is_potency_times_strength_times_the_factor() {
        assert!((tank_potency_hp(400.0, 6_127.0) - 20_831.8).abs() < 1e-9);
        // Exactly on a half: not 52,079.500000000015.
        assert_eq!(tank_potency_hp(1_000.0, 6_127.0), 52_079.5);
        assert_eq!(round_half_up(tank_potency_hp(1_000.0, 6_127.0)), 52_080.0);
        assert_eq!(round_half_up(tank_potency_hp(400.0, 6_127.0)), 20_832.0);
        let a = tank_potency_hp(400.0, 6_000.0);
        assert!((a - 400.0 * 6_000.0 * TANK_POTENCY_FACTOR).abs() < 1e-6);
    }

    #[test]
    fn slot_mind_defaults_and_clamps() {
        let mut slot = PlayerSlot::new("s4", Job::SCH);
        assert_eq!(slot_mind(&slot), MIND_DEFAULT);
        slot.mind = Some(7_000.0);
        assert_eq!(slot_mind(&slot), 7_000.0);
        slot.mind = Some(5.0);
        assert_eq!(slot_mind(&slot), MIND_MIN);
        slot.mind = Some(1e9);
        assert_eq!(slot_mind(&slot), MIND_MAX);
        slot.mind = Some(f64::NAN);
        assert_eq!(slot_mind(&slot), MIND_DEFAULT);
        slot.mind = Some(f64::INFINITY);
        assert_eq!(slot_mind(&slot), MIND_DEFAULT);
    }

    #[test]
    fn potency_hp_matches_known_sizes() {
        assert_eq!(round_half_up(potency_hp(432.0, MIND_DEFAULT)), 22_710.0);
        assert_eq!(round_half_up(potency_hp(540.0, MIND_DEFAULT)), 28_387.0);
        // Exact half: rounds up.
        assert_eq!(potency_hp(500.0, MIND_DEFAULT), 26_284.5);
        assert_eq!(round_half_up(potency_hp(500.0, MIND_DEFAULT)), 26_285.0);
        assert_eq!(potency_hp(312.5, MIND_DEFAULT), 16_427.812_5);
        assert_eq!(potency_hp(625.0, MIND_DEFAULT), 32_855.625);
    }

    #[test]
    fn potency_hp_is_linear_in_potency_and_mind() {
        let base = potency_hp(300.0, 6_000.0);
        assert!((potency_hp(600.0, 6_000.0) - 2.0 * base).abs() < 1e-9);
        assert!((potency_hp(300.0, 12_000.0) - 2.0 * base).abs() < 1e-9);
        assert_eq!(potency_hp(0.0, 6_490.0), 0.0);
    }

    /// The game's critical multiplier for a Critical Hit value.
    fn game_crit_multiplier(critical_hit: f64) -> f64 {
        (1400.0 + (200.0 * (critical_hit - 420.0) / 2780.0).floor()) / 1000.0
    }

    #[test]
    fn the_crit_multiplier_is_within_two_percent_of_the_game_s_for_plausible_gear() {
        // floor(200 x (3300 - 420) / 2780) = floor(207.19) = 207.
        assert_eq!(game_crit_multiplier(3_300.0), 1.607);
        assert_eq!(game_crit_multiplier(3_470.0), 1.619);
        assert_eq!(game_crit_multiplier(2_800.0), 1.571);
        for critical_hit in [2_800.0, 3_300.0, 3_470.0] {
            let exact = game_crit_multiplier(critical_hit);
            assert!(
                (CRIT_HEAL_MULTIPLIER - exact).abs() / exact < 0.02,
                "{critical_hit}"
            );
        }
    }

    #[test]
    fn critical_sizes_round_once_at_the_end() {
        let crit = |potency: f64, factor: f64| {
            round_half_up(potency_hp(potency, MIND_DEFAULT) * factor * CRIT_HEAL_MULTIPLIER)
        };
        // 28,387.26 x 1.6 = 45,419.62; 18,924.84 x 1.6 = 30,279.74;
        // 28,387.26 x 1.2 x 1.6 = 54,503.54.
        assert_eq!(crit(540.0, 1.0), 45_420.0);
        assert_eq!(crit(360.0, 1.0), 30_280.0);
        assert_eq!(crit(540.0, 1.2), 54_504.0);
    }

    fn scale() -> ElapsedScale {
        ElapsedScale {
            every_seconds: 3.0,
            values: vec![5.0, 6.0, 7.0, 8.0, 10.0],
        }
    }

    #[test]
    fn elapsed_scale_moves_one_step_per_full_interval_and_stops_at_the_last() {
        let s = scale();
        for (elapsed, step) in [
            (0.0, 0),
            (1.0, 0),
            (2.9, 0),
            (3.0, 1),
            (7.0, 2),
            (9.0, 3),
            (12.0, 4),
            (15.0, 4),
            (1e9, 4),
            (-5.0, 0),
            (f64::NAN, 0),
        ] {
            assert_eq!(elapsed_scale_step(&s, elapsed), step, "{elapsed}");
        }
        assert_eq!(elapsed_scale_value(&s, 7.0), Some(7.0));
        assert_eq!(elapsed_scale_value(&s, 12.0), Some(10.0));
        // Two decimal times a whole interval apart land on the step.
        assert_eq!(elapsed_scale_step(&s, 109.3 - 100.3), 3);
        assert_eq!(elapsed_scale_step(&s, 3.4 - 0.4), 1);
    }

    #[test]
    fn elapsed_scale_tolerates_bad_data() {
        let empty = ElapsedScale {
            every_seconds: 3.0,
            values: vec![],
        };
        assert_eq!(elapsed_scale_step(&empty, 9.0), 0);
        assert_eq!(elapsed_scale_value(&empty, 9.0), None);
        let frozen = ElapsedScale {
            every_seconds: 0.0,
            ..scale()
        };
        assert_eq!(elapsed_scale_step(&frozen, 9.0), 0);
    }

    fn formed(barrier: FormBarrier) -> MitigationType {
        MitigationType {
            id: "t.cast".into(),
            barrier: Some(Barrier::potency(540.0).with_crit(None)),
            duration_seconds: 30.0,
            forms: vec![MitForm {
                when: FormRule::WhileActive("t.effect".into()),
                name: "Other".into(),
                icon: None,
                barrier,
                cooldown_seconds: None,
                resource_effects: None,
                wiki_url: None,
            }],
            ..MitigationType::base()
        }
    }

    fn inst(id: &str, type_id: &str, t: f64) -> MitigationInstance {
        MitigationInstance {
            id: id.into(),
            type_id: type_id.into(),
            player_slot_id: "s2".into(),
            effect_time: t,
            ..Default::default()
        }
    }

    #[test]
    fn the_resolved_barrier_is_the_form_s() {
        let effect = MitigationType {
            id: "t.effect".into(),
            duration_seconds: 20.0,
            ..MitigationType::base()
        };
        let mits = [
            inst("effect", "t.effect", 0.0),
            inst("during", "t.cast", 5.0),
            inst("after", "t.cast", 25.0),
        ];
        let potency_of = |cast_type: MitigationType, id: &str| {
            let types = [effect.clone(), cast_type];
            let lk = lookup_in!(&types);
            let resolution = resolve_casts(&mits, &lk, &standard_roster(), &Default::default());
            resolved_barrier(&types[1], resolution.get(id)).map(|b| b.value)
        };
        let other = Barrier::potency(648.0);
        assert_eq!(
            potency_of(formed(FormBarrier::Replace(Box::new(other))), "during"),
            Some(648.0)
        );
        assert_eq!(potency_of(formed(FormBarrier::Keep), "during"), Some(540.0));
        assert_eq!(potency_of(formed(FormBarrier::Remove), "during"), None);
        // Outside the effect, and for a cast that was never resolved: the type's own.
        assert_eq!(
            potency_of(formed(FormBarrier::Remove), "after"),
            Some(540.0)
        );
        assert_eq!(
            resolved_barrier(&formed(FormBarrier::Remove), None).map(|b| b.value),
            Some(540.0)
        );
    }

    #[test]
    fn only_a_potency_barrier_with_a_crit_rule_can_be_critical() {
        let declared = MitigationInstance {
            crit: true,
            ..inst("x", "t.cast", 0.0)
        };
        let plain = inst("y", "t.cast", 0.0);
        let with_rule = Barrier::potency(540.0).with_crit(None);
        assert!(barrier_is_critical(&with_rule, &declared, None));
        assert!(!barrier_is_critical(&with_rule, &plain, None));
        assert!(!barrier_is_critical(
            &Barrier::potency(540.0),
            &declared,
            None
        ));
        assert!(!barrier_is_critical(
            &Barrier::max_hp_pct(10.0).with_crit(None),
            &declared,
            None
        ));
    }
}
