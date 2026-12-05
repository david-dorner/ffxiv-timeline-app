//! SCH mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Adloquium, Concitation and Consolation are potency barriers; under Seraphism
//! the same two casts take the shape of Manifestation and Accession. Recitation
//! and Emergency Tactics prime the next Adloquium or Concitation; Deployment
//! Tactics copies the target's Galvanize to the other slots. Fey Illumination
//! also scales received potency barriers. Aetherflow and the Faerie Gauge are
//! tracked through the resource effects of the spending entries. Succor and
//! Seraphic Veil are not modeled.
//! Utility entries (planner anchors, 0% mit): Seraphism, Recitation, Emergency
//! Tactics, Deployment Tactics, Summon Seraph and the markers.
//!
//! Entry order is the default sub-lane order: Energy Drain and Aetherflow first,
//! then the shields, the heal-only markers and the fairy's casts, then Seraphism,
//! the buffs and the tactics.

use crate::data::mit_library::statuses;
use crate::domain::barrier_size::PET_POTENCY_FACTOR;
use crate::domain::types::{
    AmountRule, Barrier, EffectKind, FormBarrier, FormRule, HealDirection, HealModifier,
    HitTrigger, Job, Mechanic, MitAffects, MitForm, MitPerType, MitigationType, Prime, PrimeEffect,
    ResourceEffect, ResourceOp, SecondaryEffect, SpreadsPool,
};

const SERAPHISM: &str = "sch.seraphism";
const DISSIPATION: &str = "sch.dissipation";

/// Shown on the entries the game only lets a Scholar use in combat.
const COMBAT_ONLY_NOTE: &str =
    "Can only be used in combat; the planner does not stop a cast before the pull.";
const SUMMON_SERAPH: &str = "sch.summon_seraph";
const AETHERFLOW: &str = "sch.aetherflow";
const FAERIE_GAUGE: &str = "sch.faerie_gauge";

const CRIT_NOTE: &str =
    "Natural critical hits are not modeled; only a forced or marked critical heal counts.";

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|id| id.to_string()).collect()
}

fn effect(resource: &str, op: ResourceOp, not_during: &[&str]) -> ResourceEffect {
    ResourceEffect {
        resource: resource.into(),
        op,
        not_during: ids(not_during),
    }
}

/// An Aetherflow action: costs one stack and fills the Faerie Gauge by 10 while
/// the faerie is out (not during Dissipation).
fn aetherflow_action_effects() -> Vec<ResourceEffect> {
    vec![
        effect(AETHERFLOW, ResourceOp::Spend(1), &[]),
        effect(FAERIE_GAUGE, ResourceOp::Gain(10), &[DISSIPATION]),
    ]
}

/// The shape a Galvanize cast takes under Seraphism: a larger barrier with the
/// same status; a critical heal is possible only when the cast is marked.
fn seraphism_form(name: &str, wiki: &str, barrier: Barrier) -> MitForm {
    MitForm {
        when: FormRule::WhileActive(SERAPHISM.into()),
        name: name.into(),
        icon: None,
        barrier: FormBarrier::Replace(Box::new(barrier)),
        cooldown_seconds: None,
        resource_effects: None,
        wiki_url: Some(format!("https://ffxiv.consolegameswiki.com/wiki/{wiki}")),
    }
}

pub fn mits() -> Vec<MitigationType> {
    vec![
        MitigationType {
            id: "sch.energy_drain".into(),
            name: "Energy Drain".into(),
            job: Job::SCH,
            cooldown_seconds: 1.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Energy_Drain".into(),
            reference_notes: Some(vec![
                "An attack; it is here for its Aetherflow cost and Faerie Gauge gain.".into(),
            ]),
            resource_effects: aetherflow_action_effects(),
            default_hidden: true,
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.aetherflow_action".into(),
            name: "Aetherflow".into(),
            job: Job::SCH,
            cooldown_seconds: 60.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Aetherflow".into(),
            reference_notes: Some(vec![COMBAT_ONLY_NOTE.into()]),
            resource_effects: vec![effect(AETHERFLOW, ResourceOp::Set(3), &[])],
            ..MitigationType::base()
        },
        MitigationType {
            id: DISSIPATION.into(),
            name: "Dissipation".into(),
            job: Job::SCH,
            cooldown_seconds: 180.0,
            duration_seconds: 30.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Dissipation".into(),
            reference_notes: Some(vec![COMBAT_ONLY_NOTE.into()]),
            heal_modifier: Some(HealModifier {
                direction: HealDirection::Given,
                pct: 20.0,
                gcd_only: true,
            }),
            locked_out_by: ids(&[SERAPHISM, SUMMON_SERAPH]),
            resource_effects: vec![effect(AETHERFLOW, ResourceOp::Set(3), &[])],
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.concitation".into(),
            name: "Concitation".into(),
            job: Job::SCH,
            cooldown_seconds: 2.5,
            duration_seconds: 30.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            gcd: true,
            barrier: Some(
                Barrier::potency(360.0)
                    .with_status(statuses::galvanize())
                    .with_crit(None),
            ),
            forms: vec![seraphism_form(
                "Accession",
                "Accession",
                Barrier::potency(432.0)
                    .with_status(statuses::galvanize())
                    .with_crit(None),
            )],
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Concitation".into(),
            reference_notes: Some(vec![CRIT_NOTE.into()]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.adloquium".into(),
            name: "Adloquium".into(),
            job: Job::SCH,
            cooldown_seconds: 2.5,
            duration_seconds: 30.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::TargetOrSelf,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            gcd: true,
            barrier: Some(
                Barrier::potency(540.0)
                    .with_status(statuses::galvanize())
                    .with_crit(Some(statuses::catalyze())),
            ),
            forms: vec![seraphism_form(
                "Manifestation",
                "Manifestation",
                Barrier::potency(648.0)
                    .with_status(statuses::galvanize())
                    .with_crit(Some(statuses::catalyze())),
            )],
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Adloquium".into(),
            reference_notes: Some(vec![CRIT_NOTE.into()]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.sacred_soil".into(),
            name: "Sacred Soil".into(),
            job: Job::SCH,
            cooldown_seconds: 30.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Sacred_Soil".into(),
            reference_notes: Some(vec![
                "In the game the damage reduction typically outlasts the 15s field by about 3s; the planner uses 15s."
                    .into(),
            ]),
            resource_effects: aetherflow_action_effects(),
            secondary: vec![SecondaryEffect::at_cast(
                "Sacred Soil regen",
                EffectKind::Regen,
                0.0,
                15.0,
            )],
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.indomitability".into(),
            name: "Indomitability".into(),
            job: Job::SCH,
            cooldown_seconds: 30.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Indomitability".into(),
            reference_notes: Some(vec!["Heal only.".into()]),
            resource_effects: aetherflow_action_effects(),
            default_hidden: true,
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.lustrate".into(),
            name: "Lustrate".into(),
            job: Job::SCH,
            cooldown_seconds: 1.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Lustrate".into(),
            reference_notes: Some(vec!["Heal only. 600 potency.".into()]),
            resource_effects: aetherflow_action_effects(),
            default_hidden: true,
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.excogitation".into(),
            name: "Excogitation".into(),
            job: Job::SCH,
            cooldown_seconds: 45.0,
            duration_seconds: 45.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::TargetOrSelf,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Excogitation".into(),
            reference_notes: Some(vec!["Heals 800 potency; the healing is not modeled.".into()]),
            secondary: vec![SecondaryEffect {
                ends_on: Some(HitTrigger::HpAtOrBelow(50.0)),
                ..SecondaryEffect::at_cast("Excogitation", EffectKind::PendingHeal, 0.0, 45.0)
            }],
            resource_effects: aetherflow_action_effects(),
            default_hidden: true,
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.whispering_dawn".into(),
            name: "Whispering Dawn".into(),
            job: Job::SCH,
            cooldown_seconds: 60.0,
            duration_seconds: 21.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Whispering_Dawn".into(),
            reference_notes: Some(vec!["Heal only.".into()]),
            locked_out_by: ids(&[DISSIPATION]),
            default_hidden: true,
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.fey_illumination".into(),
            name: "Fey Illumination".into(),
            job: Job::SCH,
            cooldown_seconds: 120.0,
            duration_seconds: 20.0,
            mitigation_per_type: MitPerType {
                magical: Some(5.0),
                ..MitPerType::NONE
            },
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Fey_Illumination".into(),
            heal_modifier: Some(HealModifier {
                direction: HealDirection::Received,
                pct: 10.0,
                gcd_only: true,
            }),
            locked_out_by: ids(&[DISSIPATION]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.fey_blessing".into(),
            name: "Fey Blessing".into(),
            job: Job::SCH,
            cooldown_seconds: 60.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Fey_Blessing".into(),
            reference_notes: Some(vec!["Heal only.".into()]),
            locked_out_by: ids(&[DISSIPATION, SUMMON_SERAPH]),
            default_hidden: true,
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.fey_union".into(),
            name: "Fey Union".into(),
            job: Job::SCH,
            cooldown_seconds: 3.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Fey_Union".into(),
            reference_notes: Some(vec![
                "Heal only. 300 potency every 3 s while the Faerie Gauge drains by 10.".into(),
            ]),
            locked_out_by: ids(&[DISSIPATION, SUMMON_SERAPH]),
            resource_effects: vec![effect(FAERIE_GAUGE, ResourceOp::SpendAmount, &[])],
            amount: Some(AmountRule {
                step: 10,
                min: 10,
                max: 100,
                default: 10,
            }),
            default_hidden: true,
            ..MitigationType::base()
        },
        MitigationType {
            id: SUMMON_SERAPH.into(),
            name: "Summon Seraph".into(),
            job: Job::SCH,
            cooldown_seconds: 120.0,
            duration_seconds: 22.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Summon_Seraph".into(),
            locked_out_by: ids(&[DISSIPATION]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.consolation".into(),
            name: "Consolation".into(),
            job: Job::SCH,
            // vestigial — `gated_by` handles placement; CD mirrors the parent's.
            cooldown_seconds: 120.0,
            duration_seconds: 30.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            max_charges: 2,
            mechanic: Mechanic::Mit,
            barrier: Some(
                Barrier::potency(250.0 * PET_POTENCY_FACTOR).with_status(statuses::seraphic_veil()),
            ),
            gated_by: Some(SUMMON_SERAPH.into()),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Consolation".into(),
            reference_notes: Some(vec![
                "162.5 is the fairy's 250 potency times the 0.65 pet factor.".into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.expedient".into(),
            name: "Expedient".into(),
            job: Job::SCH,
            cooldown_seconds: 120.0,
            duration_seconds: 20.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Expedient".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: SERAPHISM.into(),
            name: "Seraphism".into(),
            job: Job::SCH,
            cooldown_seconds: 180.0,
            duration_seconds: 20.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Seraphism".into(),
            reference_notes: Some(vec![COMBAT_ONLY_NOTE.into()]),
            locked_out_by: ids(&[DISSIPATION]),
            secondary: vec![SecondaryEffect::at_cast(
                "Seraphism regen",
                EffectKind::Regen,
                0.0,
                20.0,
            )],
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.protraction".into(),
            name: "Protraction".into(),
            job: Job::SCH,
            cooldown_seconds: 60.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::TargetOrSelf,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            // +10% max HP for 10s. The HP the game restores with it is not modeled:
            // Carried HP never rises when a max-HP increase starts.
            max_hp_buff_pct: Some(10.0),
            heal_modifier: Some(HealModifier {
                direction: HealDirection::Received,
                pct: 10.0,
                gcd_only: false,
            }),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Protraction".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.recitation".into(),
            name: "Recitation".into(),
            job: Job::SCH,
            cooldown_seconds: 60.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Recitation".into(),
            primes: vec![
                // Manifestation and Accession are neither affected nor use it up.
                Prime {
                    targets: ids(&["sch.adloquium", "sch.concitation"]),
                    effect: PrimeEffect::ForceCrit,
                    base_form_only: true,
                },
                Prime {
                    targets: ids(&["sch.indomitability", "sch.excogitation"]),
                    effect: PrimeEffect::FreeCost,
                    base_form_only: false,
                },
            ],
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.deployment_tactics".into(),
            name: "Deployment Tactics".into(),
            job: Job::SCH,
            cooldown_seconds: 90.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::TargetOrSelf,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Deployment_Tactics".into(),
            spreads_pool: Some(SpreadsPool {
                status: statuses::galvanize(),
            }),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.emergency_tactics".into(),
            name: "Emergency Tactics".into(),
            job: Job::SCH,
            cooldown_seconds: 15.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Emergency_Tactics".into(),
            primes: vec![Prime {
                targets: ids(&["sch.adloquium", "sch.concitation"]),
                effect: PrimeEffect::NoBarrier,
                base_form_only: false,
            }],
            // Seraphism cuts the recast to 1s while it lasts.
            forms: vec![MitForm {
                when: FormRule::WhileActive(SERAPHISM.into()),
                name: "Emergency Tactics (Seraphism)".into(),
                icon: None,
                barrier: FormBarrier::Keep,
                cooldown_seconds: Some(1.0),
                resource_effects: None,
                wiki_url: None,
            }],
            reference_notes: Some(vec![
                "In game the barrier becomes healing of the same size; that healing is not modeled."
                    .into(),
                "Casting Seraphism does not reset a running Emergency Tactics recast.".into(),
            ]),
            default_hidden: true,
            ..MitigationType::base()
        },
    ]
}
