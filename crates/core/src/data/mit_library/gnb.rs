//! GNB mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Nebula is omitted — it upgrades to Great Nebula via trait at L92.
//! Heart of Stone is omitted — it upgrades to Heart of Corundum via trait at L82.
//! Heart of Corundum carries tiered % mit (15% / 8s outer + 15% / 0–4s inner via
//! Clarity of Corundum); its Catharsis of Corundum heal waits for an HP threshold
//! (shown, no heal numbers) and the Brutal Shell transfer is not modelled.
//!
//! Entry order is the default sub-lane order: Rampart first, then the personal
//! cooldowns, Reprisal, the party cooldowns, the invulnerability and the limit breaks
//! (the limit breaks run from 1 to 3 here).

use crate::domain::types::{
    EffectKind, HealDirection, HealModifier, HitTrigger, Job, Mechanic, MitAffects, MitPerType,
    MitigationType, SecondaryEffect, Tier,
};

pub fn mits() -> Vec<MitigationType> {
    vec![
        MitigationType {
            id: "gnb.rampart".into(),
            name: "Rampart".into(),
            job: Job::GNB,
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
            id: "gnb.great_nebula".into(),
            name: "Great Nebula".into(),
            job: Job::GNB,
            cooldown_seconds: 120.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::with_all(40.0),
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            max_hp_buff_pct: Some(20.0),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Great_Nebula".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "gnb.camouflage".into(),
            name: "Camouflage".into(),
            job: Job::GNB,
            cooldown_seconds: 90.0,
            duration_seconds: 20.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Camouflage".into(),
            reference_notes: Some(vec![
                "Only the flat 10% reduction is modeled; the parry-rate bonus isn't.".into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "gnb.heart_of_corundum".into(),
            name: "Heart of Corundum".into(),
            job: Job::GNB,
            cooldown_seconds: 25.0,
            duration_seconds: 8.0,
            mitigation_per_type: MitPerType::with_all(15.0),
            affects: MitAffects::TargetOrSelf,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            tiers: Some(vec![Tier {
                offset_seconds: 0.0,
                duration_seconds: 4.0,
                mitigation_per_type: MitPerType::with_all(15.0),
            }]),
            secondary: vec![SecondaryEffect {
                ends_on: Some(HitTrigger::HpAtOrBelow(50.0)),
                ..SecondaryEffect::at_cast(
                    "Catharsis of Corundum",
                    EffectKind::PendingHeal,
                    0.0,
                    20.0,
                )
            }],
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Heart_of_Corundum".into(),
            reference_notes: Some(vec![
                "The heal is 900 potency; the healing is not modeled.".into()
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "gnb.aurora".into(),
            name: "Aurora".into(),
            job: Job::GNB,
            cooldown_seconds: 60.0,
            duration_seconds: 18.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::TargetOrSelf,
            max_charges: 2,
            mechanic: Mechanic::Utility,
            secondary: vec![SecondaryEffect::at_cast(
                "Aurora regen",
                EffectKind::Regen,
                0.0,
                18.0,
            )],
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Aurora".into(),
            reference_notes: Some(vec![
                "Heal only.".into(),
                "A regen of 300 potency per tick for 18s on the target or on the Gunbreaker."
                    .into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "gnb.reprisal".into(),
            name: "Reprisal".into(),
            job: Job::GNB,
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
            id: "gnb.heart_of_light".into(),
            name: "Heart of Light".into(),
            job: Job::GNB,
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
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Heart_of_Light".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "gnb.superbolide".into(),
            name: "Superbolide".into(),
            job: Job::GNB,
            cooldown_seconds: 360.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::with_all(100.0),
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Invuln,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Superbolide".into(),
            reference_notes: Some(vec![
                "Using it lowers HP to 50% of max HP (nothing if already below); the planner \
                 does not lower HP."
                    .into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "gnb.limit_break_1".into(),
            name: "Tank LB1".into(),
            job: Job::GNB,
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
        MitigationType {
            id: "gnb.limit_break_2".into(),
            name: "Tank LB2".into(),
            job: Job::GNB,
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
            id: "gnb.limit_break_3".into(),
            name: "Tank LB3".into(),
            job: Job::GNB,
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
    ]
}
