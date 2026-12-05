//! WHM mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Divine Benison and Divine Caress are potency barriers. Liturgy of the Bell
//! loses a stack to each hit that takes HP from the White Mage. The Lily and
//! Blood Lily gauges are tracked through the three Afflatus markers. GCD heals
//! are not modeled; the heal-only cooldowns are hidden markers.
//! Utility entries (planner anchors, 0% mit): Liturgy of the Bell and its end,
//! the Afflatus actions and the markers.
//!
//! Entry order is the default sub-lane order: the three Afflatus spells together
//! (hidden), then the shields and party mitigations, then the heal-only markers.

use crate::data::mit_library::statuses;
use crate::domain::types::{
    Barrier, EffectKind, EffectStart, HealDirection, HealModifier, HitCounter, HitTrigger, Job,
    Mechanic, MitAffects, MitPerType, MitigationType, ResourceEffect, ResourceOp, SecondaryEffect,
};

const LILY: &str = "whm.lily";
const BLOOD_LILY: &str = "whm.blood_lily";

fn effect(resource: &str, op: ResourceOp) -> ResourceEffect {
    ResourceEffect {
        resource: resource.into(),
        op,
        not_during: Vec::new(),
    }
}

/// A Lily spell: costs a Lily and feeds the Blood Lily.
fn afflatus(id: &str, name: &str, wiki: &str, potency: u32) -> MitigationType {
    MitigationType {
        id: id.into(),
        name: name.into(),
        job: Job::WHM,
        cooldown_seconds: 2.5,
        duration_seconds: 0.0,
        mitigation_per_type: MitPerType::NONE,
        affects: MitAffects::None_,
        max_charges: 1,
        mechanic: Mechanic::Utility,
        gcd: true,
        default_hidden: true,
        wiki_url: format!("https://ffxiv.consolegameswiki.com/wiki/{wiki}"),
        reference_notes: Some(vec![format!("Heal only. {potency} potency.")]),
        resource_effects: vec![
            effect(LILY, ResourceOp::Spend(1)),
            effect(BLOOD_LILY, ResourceOp::Gain(1)),
        ],
        ..MitigationType::base()
    }
}

pub fn mits() -> Vec<MitigationType> {
    vec![
        afflatus(
            "whm.afflatus_rapture",
            "Afflatus Rapture",
            "Afflatus_Rapture",
            400,
        ),
        afflatus("whm.afflatus_solace", "Afflatus Solace", "Afflatus_Solace", 800),
        MitigationType {
            id: "whm.afflatus_misery".into(),
            name: "Afflatus Misery".into(),
            job: Job::WHM,
            cooldown_seconds: 2.5,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            gcd: true,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Afflatus_Misery".into(),
            reference_notes: Some(vec![
                "An attack; it is here for its Blood Lily cost.".into(),
            ]),
            resource_effects: vec![effect(BLOOD_LILY, ResourceOp::Spend(3))],
            default_hidden: true,
            ..MitigationType::base()
        },
        MitigationType {
            id: "whm.aquaveil".into(),
            name: "Aquaveil".into(),
            job: Job::WHM,
            cooldown_seconds: 60.0,
            duration_seconds: 8.0,
            mitigation_per_type: MitPerType::with_all(15.0),
            affects: MitAffects::TargetOrSelf,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Aquaveil".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "whm.divine_benison".into(),
            name: "Divine Benison".into(),
            job: Job::WHM,
            cooldown_seconds: 30.0, // per-charge recharge
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::TargetOrSelf,
            max_charges: 2,
            mechanic: Mechanic::Mit,
            barrier: Some(Barrier::potency(500.0).with_status(statuses::divine_benison())),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Divine_Benison".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "whm.plenary_indulgence".into(),
            name: "Plenary Indulgence".into(),
            job: Job::WHM,
            cooldown_seconds: 60.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Plenary_Indulgence".into(),
            reference_notes: Some(vec!["Only the 10% damage reduction is modeled.".into()]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "whm.temperance".into(),
            name: "Temperance".into(),
            job: Job::WHM,
            cooldown_seconds: 120.0,
            duration_seconds: 20.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Temperance_(Ability)".into(),
            heal_modifier: Some(HealModifier {
                direction: HealDirection::Given,
                pct: 20.0,
                gcd_only: true,
            }),
            ..MitigationType::base()
        },
        MitigationType {
            id: "whm.divine_caress".into(),
            name: "Divine Caress".into(),
            job: Job::WHM,
            // vestigial — `gated_by` handles placement; CD mirrors the parent's.
            cooldown_seconds: 120.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            // An ability, not a spell: Temperance's +20% healing does not reach it.
            barrier: Some(Barrier::potency(400.0).with_status(statuses::divine_caress())),
            gated_by: Some("whm.temperance".into()),
            // 30s execution zone — the Divine Grace buff outlives Temperance's 20s
            // active by 10s, so Divine Caress is castable for the full 30s after the
            // Temperance cast (mirrors AST Sun Sign / Suntouched).
            execution_zone_seconds: Some(30.0),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Divine_Caress".into(),
            secondary: vec![SecondaryEffect {
                start: EffectStart::OnTrigger {
                    trigger: HitTrigger::BarrierEnded,
                    else_at_window_end: false,
                },
                ..SecondaryEffect::at_cast("Divine Aura", EffectKind::Regen, 0.0, 15.0)
            }],
            ..MitigationType::base()
        },
        MitigationType {
            id: "whm.liturgy_of_the_bell".into(),
            name: "Liturgy of the Bell".into(),
            job: Job::WHM,
            cooldown_seconds: 180.0,
            duration_seconds: 20.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Liturgy_of_the_Bell".into(),
            reference_notes: Some(vec![
                "Each hit that takes HP from the White Mage heals 400 potency; the stacks left when it ends or runs out heal 200 potency each. The healing is not modeled."
                    .into(),
            ]),
            hit_counter: Some(HitCounter {
                stacks: 5,
                min_interval_seconds: 1.0,
            }),
            ..MitigationType::base()
        },
        MitigationType {
            id: "whm.liturgy_end".into(),
            name: "Liturgy of the Bell (end)".into(),
            job: Job::WHM,
            cooldown_seconds: 1.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            gated_by: Some("whm.liturgy_of_the_bell".into()),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Liturgy_of_the_Bell".into(),
            ends_parent: true,
            manual_child: true,
            ..MitigationType::base()
        },
        MitigationType {
            id: "whm.asylum".into(),
            name: "Asylum".into(),
            job: Job::WHM,
            cooldown_seconds: 90.0,
            duration_seconds: 24.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Asylum".into(),
            heal_modifier: Some(HealModifier {
                direction: HealDirection::Received,
                pct: 10.0,
                gcd_only: false,
            }),
            ..MitigationType::base()
        },
        MitigationType {
            id: "whm.assize".into(),
            name: "Assize".into(),
            job: Job::WHM,
            cooldown_seconds: 40.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Assize".into(),
            reference_notes: Some(vec!["Heal only.".into()]),
            default_hidden: true,
            ..MitigationType::base()
        },
        MitigationType {
            id: "whm.tetragrammaton".into(),
            name: "Tetragrammaton".into(),
            job: Job::WHM,
            cooldown_seconds: 60.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 2,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Tetragrammaton".into(),
            reference_notes: Some(vec!["Heal only.".into()]),
            default_hidden: true,
            ..MitigationType::base()
        },
        MitigationType {
            id: "whm.benediction".into(),
            name: "Benediction".into(),
            job: Job::WHM,
            cooldown_seconds: 180.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Benediction".into(),
            reference_notes: Some(vec!["Heal only.".into()]),
            ..MitigationType::base()
        },
    ]
}
