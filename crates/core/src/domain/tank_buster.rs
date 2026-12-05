//! Tank busters: boss abilities that land on tanks only. The pure rules -- who a hit
//! reaches, how many slots a placement must pick, where a multi-hit placement puts
//! its follow-up hits.

use super::{
    targeting::TargetingCounts,
    types::{
        derive_role, BossAbilityInstance, BossAbilityType, PlayerSlot, Role, TankBuster,
        TargetPattern,
    },
};

/// Ids of the roster's tank slots, in slot order.
pub fn tank_slot_ids(roster: &[PlayerSlot]) -> Vec<String> {
    roster
        .iter()
        .filter(|s| derive_role(s.job) == Role::Tank)
        .map(|s| s.id.clone())
        .collect()
}

/// The slots a boss hit is aimed at. A tank buster that hits every tank reads them off
/// the roster (so a job change moves the hit with it); any other ability uses the
/// instance's own picks.
pub fn hit_target_ids(
    instance: &BossAbilityInstance,
    ty: &BossAbilityType,
    roster: &[PlayerSlot],
) -> Vec<String> {
    match ty.tank_buster {
        Some(TankBuster {
            all_tanks: true, ..
        }) => tank_slot_ids(roster),
        _ => instance.target_slot_ids.clone(),
    }
}

/// How many slots a placement of this type must / may pick: none for a tank buster that
/// hits every tank, else what its pattern says.
pub fn targeting_counts_for_type(ty: &BossAbilityType) -> TargetingCounts {
    if matches!(
        ty.tank_buster,
        Some(TankBuster {
            all_tanks: true,
            ..
        })
    ) {
        return TargetingCounts {
            min_count: 0,
            max_count: 0,
        };
    }
    super::targeting::targeting_counts_for_pattern(ty.target_pattern)
}

/// Slots the target picker of this type must not offer: a tank buster picks among the
/// tanks only. Empty for every other ability.
pub fn picker_excluded_slot_ids(ty: &BossAbilityType, roster: &[PlayerSlot]) -> Vec<String> {
    if ty.tank_buster.is_none() {
        return Vec::new();
    }
    roster
        .iter()
        .filter(|s| derive_role(s.job) != Role::Tank)
        .map(|s| s.id.clone())
        .collect()
}

/// Effect times of the follow-up hits of a placement at `effect_time` (the first hit's
/// own time not included). Hits after the fight's End are left out.
pub fn follow_up_times(ty: Option<&BossAbilityType>, effect_time: f64, fight_end: f64) -> Vec<f64> {
    let Some(tb) = ty.and_then(|t| t.tank_buster) else {
        return Vec::new();
    };
    let tb = tb.clamped();
    (1..tb.hits)
        .map(|i| effect_time + f64::from(i) * tb.hit_spacing_sec)
        .take_while(|t| *t <= fight_end)
        .collect()
}

/// A one-line summary: `Targeted · both tanks`, `Stack · one tank`, with `· 3 hits` when
/// a placement is several hits.
pub fn tank_buster_summary(ty: &BossAbilityType) -> Option<String> {
    let tb = ty.tank_buster?;
    let pattern = match ty.target_pattern {
        TargetPattern::Stack => "shared",
        _ => "targeted",
    };
    let tanks = if tb.all_tanks {
        "both tanks"
    } else {
        "chosen tank"
    };
    Some(if tb.hits > 1 {
        format!("tank buster · {pattern} · {tanks} · {} hits", tb.hits)
    } else {
        format!("tank buster · {pattern} · {tanks}")
    })
}

/// The short tag: `tank buster`, or `tank buster · 3 hits` for a multi-hit one.
pub fn tank_buster_tag(ty: &BossAbilityType) -> Option<String> {
    let tb = ty.tank_buster?;
    Some(if tb.hits > 1 {
        format!("tank buster · {} hits", tb.hits)
    } else {
        "tank buster".to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::{DamageType, Job, JobOrUnset};

    fn slot(id: &str, job: Job) -> PlayerSlot {
        PlayerSlot::new(id.to_string(), JobOrUnset::Job(job))
    }

    fn roster() -> Vec<PlayerSlot> {
        vec![
            slot("s0", Job::PLD),
            slot("s1", Job::WAR),
            slot("s2", Job::WHM),
            slot("s3", Job::BLM),
        ]
    }

    fn ty(tank_buster: Option<TankBuster>, pattern: TargetPattern) -> BossAbilityType {
        BossAbilityType {
            id: "t".into(),
            name: "Buster".into(),
            base_damage: 100_000.0,
            damage_type: DamageType::Physical,
            target_pattern: pattern,
            boss_targetable: true,
            tank_buster,
            description: None,
        }
    }

    fn inst(targets: &[&str]) -> BossAbilityInstance {
        BossAbilityInstance {
            id: "i".into(),
            type_id: "t".into(),
            target_slot_ids: targets.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn tank_slots_are_the_tank_jobs_in_order() {
        assert_eq!(tank_slot_ids(&roster()), vec!["s0", "s1"]);
    }

    #[test]
    fn an_all_tanks_buster_hits_the_roster_tanks_whatever_the_instance_holds() {
        let t = ty(Some(TankBuster::DEFAULT), TargetPattern::Targeted);
        assert_eq!(hit_target_ids(&inst(&["s3"]), &t, &roster()), ["s0", "s1"]);
        assert_eq!(targeting_counts_for_type(&t).max_count, 0);
    }

    #[test]
    fn a_picking_buster_and_a_plain_ability_use_the_instance_picks() {
        let picking = TankBuster {
            all_tanks: false,
            ..TankBuster::DEFAULT
        };
        let t = ty(Some(picking), TargetPattern::Targeted);
        assert_eq!(hit_target_ids(&inst(&["s1"]), &t, &roster()), ["s1"]);
        assert_eq!(targeting_counts_for_type(&t).min_count, 1);
        assert_eq!(picker_excluded_slot_ids(&t, &roster()), ["s2", "s3"]);
        let plain = ty(None, TargetPattern::Targeted);
        assert_eq!(hit_target_ids(&inst(&["s3"]), &plain, &roster()), ["s3"]);
        assert!(picker_excluded_slot_ids(&plain, &roster()).is_empty());
    }

    #[test]
    fn follow_up_hits_are_spaced_and_stop_at_the_end() {
        let tb = TankBuster {
            all_tanks: true,
            hits: 4,
            hit_spacing_sec: 3.0,
        };
        let t = ty(Some(tb), TargetPattern::Targeted);
        assert_eq!(follow_up_times(Some(&t), 10.0, 100.0), [13.0, 16.0, 19.0]);
        assert_eq!(follow_up_times(Some(&t), 10.0, 16.0), [13.0, 16.0]);
        assert!(follow_up_times(Some(&ty(None, TargetPattern::Targeted)), 10.0, 100.0).is_empty());
        assert!(follow_up_times(None, 10.0, 100.0).is_empty());
    }

    #[test]
    fn clamping_pulls_hits_and_spacing_into_range() {
        let c = TankBuster {
            all_tanks: false,
            hits: 99,
            hit_spacing_sec: 0.2,
        }
        .clamped();
        assert_eq!((c.hits, c.hit_spacing_sec), (8, 1.0));
        let c = TankBuster {
            all_tanks: false,
            hits: 0,
            hit_spacing_sec: f64::NAN,
        }
        .clamped();
        assert_eq!((c.hits, c.hit_spacing_sec), (1, 2.0));
    }

    #[test]
    fn the_summary_names_the_mode() {
        let tb = TankBuster {
            all_tanks: true,
            hits: 2,
            hit_spacing_sec: 2.0,
        };
        assert_eq!(
            tank_buster_summary(&ty(Some(tb), TargetPattern::Stack)).as_deref(),
            Some("tank buster · shared · both tanks · 2 hits")
        );
        assert_eq!(tank_buster_summary(&ty(None, TargetPattern::Stack)), None);
        assert_eq!(
            tank_buster_tag(&ty(Some(tb), TargetPattern::Stack)).as_deref(),
            Some("tank buster · 2 hits")
        );
        assert_eq!(
            tank_buster_tag(&ty(Some(TankBuster::DEFAULT), TargetPattern::Stack)).as_deref(),
            Some("tank buster")
        );
    }
}
