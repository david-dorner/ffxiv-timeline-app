//! PLD mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Sentinel is omitted — it upgrades to Guardian via trait at L92.
//! Sheltron is omitted — it upgrades to Holy Sheltron via trait at L82.
//! Holy Sheltron and Intervention carry tiered % mit (15% / 15% and 10% / 10%
//! respectively, with the inner tier covering the first 4s); their cure-potency
//! Knight's Benediction regen is shown only (no heal numbers).
//! Intervention also carries a conditional +10% bonus when cast under Rampart
//! or Guardian (cast-time snapshot, applies for the full active window).
//! Passage of Arms is a first-class held ability: the cast applies a 5s effect
//! that refreshes while held, up to a 23s active window (18s max hold + 5s tail).
//! Bulwark's 100% block (deterministic ~20%/hit) is approximated as a flat 20%
//! multiplicative reduction — functionally a second Rampart; see reference note.
//!
//! Entry order is the default sub-lane order: Rampart first, then the personal
//! cooldowns, Reprisal, the party cooldowns, the invulnerability and the limit breaks.

use crate::data::mit_library::statuses;
use crate::domain::types::{
    Barrier, ConditionalBonus, EffectKind, HealDirection, HealModifier, Job, Mechanic, MitAffects,
    MitPerType, MitigationType, SecondaryEffect, Tier,
};

pub fn mits() -> Vec<MitigationType> {
    vec![
        MitigationType {
            id: "pld.rampart".into(),
            name: "Rampart".into(),
            job: Job::PLD,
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
            id: "pld.guardian".into(),
            name: "Guardian".into(),
            job: Job::PLD,
            cooldown_seconds: 120.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::with_all(40.0),
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            // A heal of 1,000 potency scaled by the Paladin's Strength; without one a flat
            // 15% of max HP stands in for it.
            barrier: Some(
                Barrier::max_hp_pct(15.0)
                    .with_tank_potency(1_000.0)
                    .with_status(statuses::guardian()),
            ),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Guardian".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "pld.bulwark".into(),
            name: "Bulwark".into(),
            job: Job::PLD,
            cooldown_seconds: 90.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::with_all(20.0),
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Bulwark".into(),
            reference_notes: Some(vec![
                "Block modeled as a flat 20% multiplicative reduction.".into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "pld.holy_sheltron".into(),
            name: "Holy Sheltron".into(),
            job: Job::PLD,
            cooldown_seconds: 5.0,
            duration_seconds: 8.0,
            mitigation_per_type: MitPerType::with_all(15.0),
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            tiers: Some(vec![Tier {
                offset_seconds: 0.0,
                duration_seconds: 4.0,
                mitigation_per_type: MitPerType::with_all(15.0),
            }]),
            secondary: vec![SecondaryEffect::at_cast(
                "Knight's Benediction",
                EffectKind::Regen,
                0.0,
                12.0,
            )],
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Holy_Sheltron".into(),
            reference_notes: Some(vec![
                "Knight's Benediction restores HP over 12s (250 potency per tick). \
                 Costs 50 Oath Gauge, which the planner does not track."
                    .into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "pld.intervention".into(),
            name: "Intervention".into(),
            job: Job::PLD,
            cooldown_seconds: 10.0,
            duration_seconds: 8.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::Target,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            tiers: Some(vec![Tier {
                offset_seconds: 0.0,
                duration_seconds: 4.0,
                mitigation_per_type: MitPerType::with_all(10.0),
            }]),
            conditional_bonus: Some(ConditionalBonus {
                requires_active: vec!["pld.rampart".into(), "pld.guardian".into()],
                mitigation_per_type: MitPerType::with_all(10.0),
            }),
            secondary: vec![SecondaryEffect::at_cast(
                "Knight's Benediction",
                EffectKind::Regen,
                0.0,
                12.0,
            )],
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Intervention".into(),
            reference_notes: Some(vec![
                "Knight's Benediction restores the target's HP over 12s (250 potency per \
                 tick). Costs 50 Oath Gauge, which the planner does not track."
                    .into(),
                "The extra 10% needs Rampart or Guardian on the Paladin; the game does not \
                 say whether the target's own Rampart or Guardian would count."
                    .into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "pld.reprisal".into(),
            name: "Reprisal".into(),
            job: Job::PLD,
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
            id: "pld.divine_veil".into(),
            name: "Divine Veil".into(),
            job: Job::PLD,
            cooldown_seconds: 90.0,
            duration_seconds: 30.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            // Heal-trigger waived per Trust the timeline.
            barrier: Some(
                Barrier::max_hp_pct(10.0)
                    .from_caster()
                    .with_status(statuses::divine_veil()),
            ),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Divine_Veil".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "pld.passage_of_arms".into(),
            name: "Passage of Arms".into(),
            job: Job::PLD,
            cooldown_seconds: 120.0,
            // Held ability: 5s effect refreshed each tick of hold, up to 23s total
            // (18s max hold + 5s residual after release). User extends via the bar's
            // right-edge resize handle; default at placement is min.
            duration_seconds: 23.0,
            min_duration_seconds: Some(5.0),
            mitigation_per_type: MitPerType::with_all(15.0),
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Passage_of_Arms".into(),
            reference_notes: Some(vec![
                "Held/channeled: starts at the 5s minimum; drag the bar's right edge (or use \
                 the mit inspector) to extend up to 23s. Placing another Paladin mitigation \
                 inside the hold ends the channel early."
                    .into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "pld.hallowed_ground".into(),
            name: "Hallowed Ground".into(),
            job: Job::PLD,
            cooldown_seconds: 420.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::with_all(100.0),
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Invuln,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Hallowed_Ground".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "pld.limit_break_3".into(),
            name: "Tank LB3".into(),
            job: Job::PLD,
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
            id: "pld.limit_break_2".into(),
            name: "Tank LB2".into(),
            job: Job::PLD,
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
            id: "pld.limit_break_1".into(),
            name: "Tank LB1".into(),
            job: Job::PLD,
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
