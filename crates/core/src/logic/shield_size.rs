//! Texts of the inspector's Shield section: the size line and the one-line
//! breakdown beneath it.

use super::number_format::to_locale_string;
use crate::domain::barrier_size::{CRIT_HEAL_MULTIPLIER, TANK_POTENCY_FACTOR};
use crate::domain::damage::{PoolEnd, PoolOutcome};
use crate::domain::types::{round_half_up, Barrier, BarrierBasis, BarrierKind, MitigationType};
use crate::util::format_number;

/// Two heal multipliers closer than this count as the same.
const MULTIPLIER_EPSILON: f64 = 1e-9;

/// The pools that were applied; one kept out by a recipient's standing pool has
/// no size to show.
fn applied(pools: &[PoolOutcome]) -> impl Iterator<Item = &PoolOutcome> + Clone {
    pools.iter().filter(|p| p.end != PoolEnd::NotApplied)
}

/// The size line: `28,387 HP`, or `18,925–21,764 HP` when recipients differ. `None`
/// when the instance applied no pool.
pub fn shield_size_line(pools: &[PoolOutcome]) -> Option<String> {
    let sizes = applied(pools).map(|p| round_half_up(p.applied_hp));
    let lo = sizes.clone().reduce(f64::min)?;
    let hi = sizes.reduce(f64::max)?;
    Some(if lo == hi {
        format!("{} HP", to_locale_string(lo))
    } else {
        format!("{}–{} HP", to_locale_string(lo), to_locale_string(hi))
    })
}

/// The caption under the size line. Potency barrier: `540 potency · Mind 6,490`,
/// plus ` · ×1.6 critical` for a critical cast and ` · ×1.15 healing` when every
/// recipient shares a multiplier other than 1. Max-HP barrier: `10% of the caster's
/// max HP` or `25% of the recipient's max HP`, the percent including `dispel_count`
/// ended effects (the Shake It Off bonus). A tank's potency barrier sized from the
/// caster's Strength reads `1000 potency · Strength 6,127 · ×0.0085` instead.
/// `barrier` is the one the cast applied (its form's, else the type's) and `value`
/// replaces its listed value when the cast sized it by the time since its parent.
/// Empty when there is no barrier.
#[allow(clippy::too_many_arguments)]
pub fn shield_breakdown(
    ty: &MitigationType,
    barrier: Option<&Barrier>,
    critical: bool,
    value: Option<f64>,
    caster_mind: f64,
    caster_strength: Option<f64>,
    dispel_count: usize,
    pools: &[PoolOutcome],
) -> String {
    let Some(barrier) = barrier else {
        return String::new();
    };
    let value = value.unwrap_or(barrier.value);
    match barrier.kind {
        BarrierKind::Potency => {
            let mut text = format!(
                "{} potency · Mind {}",
                format_number(value),
                to_locale_string(caster_mind)
            );
            if critical {
                text.push_str(&format!(
                    " · ×{} critical",
                    format_number(CRIT_HEAL_MULTIPLIER)
                ));
            }
            if let Some(m) =
                shared_multiplier(pools).filter(|m| (m - 1.0).abs() > MULTIPLIER_EPSILON)
            {
                text.push_str(&format!(" · ×{} healing", to_locale_string(m)));
            }
            text
        }
        BarrierKind::MaxHpPct => {
            if let Some((potency, strength)) = barrier.tank_potency.zip(caster_strength) {
                return format!(
                    "{} potency · Strength {} · ×{}",
                    format_number(potency),
                    to_locale_string(strength),
                    format_number(TANK_POTENCY_FACTOR)
                );
            }
            let bonus = ty.barrier_bonus_per_dispelled_pct.unwrap_or(0.0) * dispel_count as f64;
            let whose = match barrier.basis {
                BarrierBasis::Caster => "caster's",
                BarrierBasis::Recipient => "recipient's",
            };
            format!("{}% of the {whose} max HP", format_number(value + bonus))
        }
    }
}

/// The multiplier every recipient got, `None` when there are none or they differ.
fn shared_multiplier(pools: &[PoolOutcome]) -> Option<f64> {
    let first = applied(pools).next()?.heal_multiplier;
    applied(pools)
        .all(|p| (p.heal_multiplier - first).abs() <= MULTIPLIER_EPSILON)
        .then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::Barrier;

    fn seeded(hp: f64, heal_multiplier: f64) -> PoolOutcome {
        PoolOutcome {
            slot_index: 0,
            status_key: "test.synthetic".to_string(),
            status_name: "Synthetic".to_string(),
            applied_hp: hp,
            heal_multiplier,
            applied_at: 0.0,
            ended_at: 30.0,
            end: PoolEnd::Expired,
            ended_by: None,
            breaks: Vec::new(),
            stacks_left: 0,
        }
    }

    /// A pool the recipient's standing pool kept out.
    fn kept_out(hp: f64, heal_multiplier: f64) -> PoolOutcome {
        PoolOutcome {
            ended_at: 0.0,
            end: PoolEnd::NotApplied,
            ended_by: Some("other".to_string()),
            ..seeded(hp, heal_multiplier)
        }
    }

    fn ty(barrier: Barrier) -> MitigationType {
        MitigationType {
            id: "test.synthetic".to_string(),
            barrier: Some(barrier),
            ..MitigationType::base()
        }
    }

    fn breakdown(t: &MitigationType, dispels: usize, s: &[PoolOutcome]) -> String {
        shield_breakdown(
            t,
            t.barrier.as_ref(),
            false,
            None,
            6_490.0,
            None,
            dispels,
            s,
        )
    }

    #[test]
    fn size_line_for_one_size() {
        assert_eq!(
            shield_size_line(&[seeded(28_387.0, 1.0)]).as_deref(),
            Some("28,387 HP")
        );
        let same = [seeded(28_387.0, 1.0), seeded(28_387.0, 1.0)];
        assert_eq!(shield_size_line(&same).as_deref(), Some("28,387 HP"));
        assert_eq!(
            shield_size_line(&[seeded(900.0, 1.0)]).as_deref(),
            Some("900 HP")
        );
    }

    #[test]
    fn size_line_for_differing_recipients_is_a_range() {
        let s = [
            seeded(21_764.0, 1.15),
            seeded(18_925.0, 1.0),
            seeded(18_925.0, 1.0),
        ];
        assert_eq!(shield_size_line(&s).as_deref(), Some("18,925–21,764 HP"));
    }

    #[test]
    fn size_line_rounds_a_max_hp_pool_to_whole_hp() {
        assert_eq!(
            shield_size_line(&[seeded(48_750.4, 1.0)]).as_deref(),
            Some("48,750 HP")
        );
        let s = [seeded(48_750.4, 1.0), seeded(48_749.6, 1.0)];
        assert_eq!(shield_size_line(&s).as_deref(), Some("48,750 HP"));
    }

    #[test]
    fn size_line_is_absent_without_a_barrier() {
        assert_eq!(shield_size_line(&[]), None);
    }

    #[test]
    fn pools_that_were_not_applied_are_left_out() {
        let s = [kept_out(18_925.0, 1.0), seeded(21_764.0, 1.15)];
        assert_eq!(shield_size_line(&s).as_deref(), Some("21,764 HP"));
        let t = ty(Barrier::potency(360.0));
        assert_eq!(
            breakdown(&t, 0, &s),
            "360 potency · Mind 6,490 · ×1.15 healing"
        );
        assert_eq!(shield_size_line(&[kept_out(18_925.0, 1.0)]), None);
    }

    #[test]
    fn breakdown_of_a_potency_barrier() {
        let t = ty(Barrier::potency(540.0));
        assert_eq!(
            breakdown(&t, 0, &[seeded(28_387.0, 1.0)]),
            "540 potency · Mind 6,490"
        );
        let t = ty(Barrier::potency(162.5));
        assert_eq!(breakdown(&t, 0, &[]), "162.5 potency · Mind 6,490");
    }

    #[test]
    fn breakdown_shows_a_shared_healing_multiplier() {
        let t = ty(Barrier::potency(540.0));
        let s = [seeded(32_645.0, 1.15), seeded(32_645.0, 1.15)];
        assert_eq!(
            breakdown(&t, 0, &s),
            "540 potency · Mind 6,490 · ×1.15 healing"
        );
        // A product of float factors still reads cleanly.
        let m = 1.15 * 1.2;
        assert_eq!(
            breakdown(&t, 0, &[seeded(1.0, m)]),
            "540 potency · Mind 6,490 · ×1.38 healing"
        );
    }

    #[test]
    fn breakdown_hides_the_multiplier_when_recipients_differ() {
        let t = ty(Barrier::potency(360.0));
        let s = [seeded(21_764.0, 1.15), seeded(18_925.0, 1.0)];
        assert_eq!(breakdown(&t, 0, &s), "360 potency · Mind 6,490");
    }

    #[test]
    fn breakdown_uses_the_casters_mind_and_locale_grouping() {
        let t = ty(Barrier::potency(540.0));
        assert_eq!(
            shield_breakdown(
                &t,
                t.barrier.as_ref(),
                false,
                None,
                7_000.0,
                None,
                0,
                &[seeded(30_618.0, 1.0)]
            ),
            "540 potency · Mind 7,000"
        );
    }

    #[test]
    fn breakdown_of_max_hp_barriers() {
        let caster = ty(Barrier::max_hp_pct(10.0).from_caster());
        assert_eq!(breakdown(&caster, 0, &[]), "10% of the caster's max HP");
        let recipient = ty(Barrier::max_hp_pct(25.0));
        assert_eq!(
            breakdown(&recipient, 0, &[]),
            "25% of the recipient's max HP"
        );
    }

    #[test]
    fn breakdown_includes_the_dispel_bonus() {
        let mut shake = ty(Barrier::max_hp_pct(15.0).from_caster());
        shake.barrier_bonus_per_dispelled_pct = Some(2.0);
        assert_eq!(breakdown(&shake, 0, &[]), "15% of the caster's max HP");
        assert_eq!(breakdown(&shake, 1, &[]), "17% of the caster's max HP");
        assert_eq!(breakdown(&shake, 3, &[]), "21% of the caster's max HP");
    }

    #[test]
    fn breakdown_of_a_type_without_a_barrier_is_empty() {
        let t = MitigationType::base();
        assert_eq!(breakdown(&t, 0, &[]), "");
    }

    #[test]
    fn breakdown_names_a_critical_cast_before_the_healing_multiplier() {
        let t = ty(Barrier::potency(540.0).with_crit(None));
        let pools = [seeded(54_504.0, 1.2)];
        let text = shield_breakdown(&t, t.barrier.as_ref(), true, None, 6_490.0, None, 0, &pools);
        assert_eq!(
            text,
            "540 potency · Mind 6,490 · ×1.6 critical · ×1.2 healing"
        );
        let plain = shield_breakdown(&t, t.barrier.as_ref(), true, None, 6_490.0, None, 0, &[]);
        assert_eq!(plain, "540 potency · Mind 6,490 · ×1.6 critical");
    }

    #[test]
    fn breakdown_reads_the_barrier_the_cast_applied_not_the_types() {
        // A form replaces the barrier: the caption follows the form's value.
        let t = ty(Barrier::potency(300.0));
        let form_barrier = Barrier::potency(648.0);
        let text = shield_breakdown(&t, Some(&form_barrier), false, None, 6_490.0, None, 0, &[]);
        assert_eq!(text, "648 potency · Mind 6,490");
        // No barrier in that form: nothing to caption.
        assert_eq!(
            shield_breakdown(&t, None, false, None, 6_490.0, None, 0, &[]),
            ""
        );
    }

    #[test]
    fn breakdown_uses_the_value_sized_by_elapsed_time() {
        let t = ty(Barrier::max_hp_pct(5.0).scaled_by_elapsed(3.0, &[5.0, 6.0, 7.0, 8.0, 10.0]));
        let text = shield_breakdown(
            &t,
            t.barrier.as_ref(),
            false,
            Some(8.0),
            6_490.0,
            None,
            0,
            &[],
        );
        assert_eq!(text, "8% of the recipient's max HP");
    }

    #[test]
    fn breakdown_of_a_strength_sized_tank_barrier_names_the_strength() {
        let t = ty(Barrier::max_hp_pct(15.0)
            .from_caster()
            .with_tank_potency(1_000.0));
        let pools = [seeded(52_080.0, 1.0)];
        let text = shield_breakdown(
            &t,
            t.barrier.as_ref(),
            false,
            None,
            6_490.0,
            Some(6_127.0),
            0,
            &pools,
        );
        assert_eq!(text, "1000 potency · Strength 6,127 · ×0.0085");
        // Without a Strength the percent stand-in is what was applied.
        let text = shield_breakdown(
            &t,
            t.barrier.as_ref(),
            false,
            None,
            6_490.0,
            None,
            0,
            &pools,
        );
        assert_eq!(text, "15% of the caster's max HP");
        // A Strength on a barrier without potency changes nothing.
        let plain = ty(Barrier::max_hp_pct(10.0).from_caster());
        let text = shield_breakdown(
            &plain,
            plain.barrier.as_ref(),
            false,
            None,
            6_490.0,
            Some(6_127.0),
            0,
            &[],
        );
        assert_eq!(text, "10% of the caster's max HP");
    }
}
