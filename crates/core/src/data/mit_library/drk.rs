//! DRK mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Source of truth: wiki_url on each entry. Re-verify before changing any %.
//! Shadow Wall is omitted — it upgrades to Shadowed Vigil via trait at L92.
//!
//! Entry order is the default sub-lane order: Rampart first, then the personal
//! cooldowns, Reprisal, the party cooldowns, the invulnerability and the limit breaks.

use crate::data::mit_library::statuses;
use crate::domain::types::{
    Barrier, DeathTrigger, EffectKind, HealDirection, HealModifier, HitTrigger, Job, Mechanic,
    MitAffects, MitPerType, MitigationType, SecondaryEffect,
};

pub fn mits() -> Vec<MitigationType> {
    vec![
        MitigationType {
            id: "drk.rampart".into(),
            name: "Rampart".into(),
            job: Job::DRK,
            cooldown_seconds: 90.0,
            duration_seconds: 20.0,
            mitigation_per_type: MitPerType::with_all(20.0),
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            heal_modifier: Some(HealModifier {
                direction: HealDirection::Received,
                pct: 15.0,
                gcd_only: false,
            }),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Rampart".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "drk.shadowed_vigil".into(),
            name: "Shadowed Vigil".into(),
            job: Job::DRK,
            cooldown_seconds: 120.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::with_all(40.0),
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            secondary: vec![SecondaryEffect {
                ends_on: Some(HitTrigger::HpBelow(50.0)),
                ..SecondaryEffect::at_cast("Vigilant", EffectKind::PendingHeal, 0.0, 20.0)
            }],
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Shadowed_Vigil".into(),
            reference_notes: Some(vec![
                "The 40% reduction is Shadowed Vigil's; the healing it grants when it resolves restores 1,200 potency and reduces no damage, and is not modeled."
                    .into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "drk.dark_mind".into(),
            name: "Dark Mind".into(),
            job: Job::DRK,
            cooldown_seconds: 60.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType {
                physical: Some(10.0),
                magical: Some(20.0),
                ..MitPerType::NONE
            },
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Dark_Mind".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "drk.the_blackest_night".into(),
            name: "The Blackest Night".into(),
            job: Job::DRK,
            cooldown_seconds: 15.0,
            duration_seconds: 7.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::TargetOrSelf,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            barrier: Some(Barrier::max_hp_pct(25.0).with_status(statuses::blackest_night())),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/The_Blackest_Night".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "drk.oblation".into(),
            name: "Oblation".into(),
            job: Job::DRK,
            cooldown_seconds: 60.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::TargetOrSelf,
            max_charges: 2,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Oblation".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "drk.reprisal".into(),
            name: "Reprisal".into(),
            job: Job::DRK,
            cooldown_seconds: 60.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::BossDebuff,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Reprisal".into(),
            non_stacking_group: Some("reprisal".into()),
            ..MitigationType::base()
        },
        MitigationType {
            id: "drk.dark_missionary".into(),
            name: "Dark Missionary".into(),
            job: Job::DRK,
            cooldown_seconds: 90.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType {
                physical: Some(5.0),
                magical: Some(10.0),
                ..MitPerType::NONE
            },
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Dark_Missionary".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "drk.living_dead".into(),
            name: "Living Dead".into(),
            job: Job::DRK,
            cooldown_seconds: 300.0,
            duration_seconds: 10.0,
            // Living Dead protects nothing by itself: only a hit that would kill the
            // Dark Knight inside the window starts Walking Dead.
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Invuln,
            death_trigger: Some(DeathTrigger {
                seconds: 10.0,
                name: "Walking Dead".into(),
            }),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Living_Dead".into(),
            reference_notes: Some(vec![
                "Walking Dead keeps HP at 1. Unless the Dark Knight is healed for their full \
                 max HP before it ends, they die when it ends; the planner does not check \
                 that healing."
                    .into(),
                "Also restores HP with each weaponskill or spell during Living Dead (1,500 \
                 potency); heals carry no numbers here."
                    .into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "drk.limit_break_3".into(),
            name: "Tank LB3".into(),
            job: Job::DRK,
            cooldown_seconds: 0.0,
            duration_seconds: 8.0,
            mitigation_per_type: MitPerType::with_all(80.0),
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            non_stacking_group: Some("tank_limit_break".into()),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Limit_Break".into(),
            reference_notes: Some(vec![
                "Uses the shared limit gauge, which the planner does not track.".into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "drk.limit_break_2".into(),
            name: "Tank LB2".into(),
            job: Job::DRK,
            cooldown_seconds: 0.0,
            duration_seconds: 12.0,
            mitigation_per_type: MitPerType::with_all(40.0),
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            non_stacking_group: Some("tank_limit_break".into()),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Limit_Break".into(),
            reference_notes: Some(vec![
                "Uses the shared limit gauge, which the planner does not track.".into(),
            ]),
            default_hidden: true,
            ..MitigationType::base()
        },
        MitigationType {
            id: "drk.limit_break_1".into(),
            name: "Tank LB1".into(),
            job: Job::DRK,
            cooldown_seconds: 0.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::with_all(20.0),
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            non_stacking_group: Some("tank_limit_break".into()),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Limit_Break".into(),
            reference_notes: Some(vec![
                "Uses the shared limit gauge, which the planner does not track.".into(),
            ]),
            default_hidden: true,
            ..MitigationType::base()
        },
    ]
}
