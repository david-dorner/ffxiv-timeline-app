//! WAR mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Vengeance is omitted — it upgrades to Damnation via trait at L92.
//! Raw Intuition is omitted — it upgrades to Bloodwhetting via trait at L82.
//! Bloodwhetting and Nascent Flash carry tiered % mit (10% / 8s outer + 10% /
//! 0–4s inner via Stem the Flow) and a Stem the Tide barrier of 400 potency for
//! 20s: with a Strength on the Warrior's slot it is 400 x Strength x 0.0085, else
//! 6% of the Warrior's max HP stands in (on Nascent Flash the pool is on the
//! target, still sized from the Warrior). Their
//! heal-on-weaponskill is not modelled. They also share a single recast
//! in-game (the "war.bloodwhetting_nf" group) — casting one locks the other
//! out for 25s.
//! Shake It Off dispels Thrill of Battle, Damnation, and Bloodwhetting on the
//! caster at cast time (via `consumes_many`); each dispelled effect adds 2pp
//! to the seeded barrier's max-HP fraction (via `barrier_bonus_per_dispelled_pct`).
//! A Stem the Tide pool applied before the dispel stays: it is a separate status.
//!
//! Entry order is the default sub-lane order: Rampart first, then the personal
//! cooldowns, Reprisal, the party cooldowns, the invulnerability and the limit breaks
//! (the limit breaks run from 1 to 3 here).

use crate::data::mit_library::statuses;
use crate::domain::types::{
    Barrier, EffectKind, EffectStart, HealDirection, HealModifier, HitTrigger, Job, Mechanic,
    MitAffects, MitPerType, MitigationType, SecondaryEffect, Tier,
};

pub fn mits() -> Vec<MitigationType> {
    vec![
        MitigationType {
            id: "war.rampart".into(),
            name: "Rampart".into(),
            job: Job::WAR,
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
            id: "war.damnation".into(),
            name: "Damnation".into(),
            job: Job::WAR,
            cooldown_seconds: 120.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::with_all(40.0),
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            secondary: vec![SecondaryEffect {
                start: EffectStart::OnTrigger {
                    trigger: HitTrigger::HpLoss,
                    else_at_window_end: true,
                },
                ..SecondaryEffect::at_cast("Primeval Impulse", EffectKind::Regen, 0.0, 15.0)
            }],
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Damnation".into(),
            reference_notes: Some(vec![
                "The regeneration is 300 potency per tick; shown, not counted.".into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "war.thrill_of_battle".into(),
            name: "Thrill of Battle".into(),
            job: Job::WAR,
            cooldown_seconds: 90.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            max_hp_buff_pct: Some(20.0),
            heal_modifier: Some(HealModifier {
                direction: HealDirection::Received,
                pct: 20.0,
                gcd_only: false,
            }),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Thrill_of_Battle".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "war.equilibrium".into(),
            name: "Equilibrium".into(),
            job: Job::WAR,
            cooldown_seconds: 60.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Equilibrium".into(),
            reference_notes: Some(vec!["Heal only.".into()]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "war.bloodwhetting".into(),
            name: "Bloodwhetting".into(),
            job: Job::WAR,
            cooldown_seconds: 25.0,
            duration_seconds: 8.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            barrier: Some(
                Barrier::max_hp_pct(6.0)
                    .from_caster()
                    .lasting(20.0)
                    .with_tank_potency(400.0)
                    .with_status(statuses::stem_the_tide()),
            ),
            tiers: Some(vec![Tier {
                offset_seconds: 0.0,
                duration_seconds: 4.0,
                mitigation_per_type: MitPerType::with_all(10.0),
            }]),
            shared_recast_group: Some("war.bloodwhetting_nf".into()),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Bloodwhetting".into(),
            reference_notes: Some(vec![
                "Also restores HP with each weaponskill (400 potency); heals carry no numbers \
                 here."
                    .into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "war.nascent_flash".into(),
            name: "Nascent Flash".into(),
            job: Job::WAR,
            cooldown_seconds: 25.0,
            duration_seconds: 8.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::Target,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            barrier: Some(
                Barrier::max_hp_pct(6.0)
                    .from_caster()
                    .lasting(20.0)
                    .with_tank_potency(400.0)
                    .with_status(statuses::stem_the_tide()),
            ),
            tiers: Some(vec![Tier {
                offset_seconds: 0.0,
                duration_seconds: 4.0,
                mitigation_per_type: MitPerType::with_all(10.0),
            }]),
            shared_recast_group: Some("war.bloodwhetting_nf".into()),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Nascent_Flash".into(),
            reference_notes: Some(vec![
                "The Warrior and the target are both healed (400 potency) by the Warrior's \
                 weaponskills; heals carry no numbers here."
                    .into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "war.reprisal".into(),
            name: "Reprisal".into(),
            job: Job::WAR,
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
            id: "war.shake_it_off".into(),
            name: "Shake It Off".into(),
            job: Job::WAR,
            cooldown_seconds: 90.0,
            duration_seconds: 30.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            barrier: Some(
                Barrier::max_hp_pct(15.0)
                    .from_caster()
                    .with_status(statuses::shake_it_off()),
            ),
            // Multi-target dispel: ends Thrill of Battle / Damnation / Bloodwhetting
            // on the caster slot at this cast's effect_time. Each dispelled type adds
            // 2pp to the barrier's max-HP fraction (uniform across party), so the
            // seeded barrier is 15/17/19/21% by dispel count.
            consumes_many: Some(vec![
                "war.thrill_of_battle".into(),
                "war.damnation".into(),
                "war.bloodwhetting".into(),
            ]),
            barrier_bonus_per_dispelled_pct: Some(2.0),
            secondary: vec![SecondaryEffect::at_cast(
                "Shake It Off regen",
                EffectKind::Regen,
                0.0,
                15.0,
            )],
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Shake_It_Off".into(),
            reference_notes: Some(vec![
                "On cast it ends Thrill of Battle, Damnation, and Bloodwhetting still running \
                 on the Warrior (their bars are trimmed). The shield starts at 15% max HP and \
                 gains +2 percentage points per effect consumed → 15 / 17 / 19 / 21%."
                    .into(),
                "Stem the Tide from Bloodwhetting is a separate status and stays up.".into(),
                "Also restores HP: 300 potency at once and a regen of 100 potency per tick for \
                 15s."
                    .into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "war.holmgang".into(),
            name: "Holmgang".into(),
            job: Job::WAR,
            cooldown_seconds: 240.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::with_all(100.0),
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Invuln,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Holmgang".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "war.limit_break_1".into(),
            name: "Tank LB1".into(),
            job: Job::WAR,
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
            id: "war.limit_break_2".into(),
            name: "Tank LB2".into(),
            job: Job::WAR,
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
            id: "war.limit_break_3".into(),
            name: "Tank LB3".into(),
            job: Job::WAR,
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
