//! SGE mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Eukrasian Diagnosis, Eukrasian Prognosis II, Panhaima, Haima and Holos are
//! potency barriers (Haima and Panhaima renew when they break); Philosophia,
//! Krasis and Physis II scale potency barriers. Zoe boosts the next Eukrasian
//! barrier or Pneuma and Pepsis removes the Sage's own Eukrasian barriers.
//! Addersgall is tracked through the resource effects of its spenders. Plain
//! heals and Addersting are not modeled.
//! Utility entries (planner anchors, 0% mit): Zoe, Pepsis, Pneuma and the markers.
//!
//! Entry order is the default sub-lane order: Rhizomata and the Eukrasian casts
//! first, then the party casts, then the single-target casts.

use crate::data::mit_library::statuses;
use crate::domain::types::{
    Barrier, HealDirection, HealModifier, Job, Mechanic, MitAffects, MitPerType, MitigationType,
    Prime, PrimeEffect, RemovesPools, ResourceEffect, ResourceOp,
};

const ADDERSGALL: &str = "sge.addersgall";

const CRIT_NOTE: &str =
    "Natural critical hits are not modeled; only a marked critical heal counts.";

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|id| id.to_string()).collect()
}

fn addersgall(op: ResourceOp) -> Vec<ResourceEffect> {
    vec![ResourceEffect {
        resource: ADDERSGALL.into(),
        op,
        not_during: Vec::new(),
    }]
}

pub fn mits() -> Vec<MitigationType> {
    vec![
        MitigationType {
            id: "sge.rhizomata".into(),
            name: "Rhizomata".into(),
            job: Job::SGE,
            cooldown_seconds: 90.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Rhizomata".into(),
            resource_effects: addersgall(ResourceOp::Gain(1)),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.eukrasian_prognosis_ii".into(),
            name: "Eukrasian Prognosis II".into(),
            job: Job::SGE,
            cooldown_seconds: 2.5,
            duration_seconds: 30.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            gcd: true,
            barrier: Some(
                Barrier::potency(360.0)
                    .with_status(statuses::eukrasian_prognosis())
                    .with_crit(None),
            ),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Eukrasian_Prognosis_II".into(),
            reference_notes: Some(vec![CRIT_NOTE.into()]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.eukrasian_diagnosis".into(),
            name: "Eukrasian Diagnosis".into(),
            job: Job::SGE,
            cooldown_seconds: 2.5,
            duration_seconds: 30.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::TargetOrSelf,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            gcd: true,
            barrier: Some(
                Barrier::potency(540.0)
                    .with_status(statuses::eukrasian_diagnosis())
                    .with_crit(Some(statuses::differential_diagnosis())),
            ),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Eukrasian_Diagnosis".into(),
            reference_notes: Some(vec![CRIT_NOTE.into()]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.pepsis".into(),
            name: "Pepsis".into(),
            job: Job::SGE,
            cooldown_seconds: 30.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Pepsis".into(),
            reference_notes: Some(vec![
                "Heals 450 potency for each Eukrasian Diagnosis and 350 for each Eukrasian Prognosis it removes; that healing is not modeled."
                    .into(),
            ]),
            removes_pools: Some(RemovesPools {
                statuses: ids(&["eukrasian_diagnosis", "eukrasian_prognosis"]),
            }),
            default_hidden: true,
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.physis_ii".into(),
            name: "Physis II".into(),
            job: Job::SGE,
            cooldown_seconds: 60.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Physis_II".into(),
            heal_modifier: Some(HealModifier {
                direction: HealDirection::Received,
                pct: 10.0,
                gcd_only: false,
            }),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.kerachole".into(),
            name: "Kerachole".into(),
            job: Job::SGE,
            cooldown_seconds: 30.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Kerachole".into(),
            non_stacking_group: Some("kerachole".into()),
            resource_effects: addersgall(ResourceOp::Spend(1)),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.holos".into(),
            name: "Holos".into(),
            job: Job::SGE,
            cooldown_seconds: 120.0,
            duration_seconds: 20.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            barrier: Some(
                Barrier::potency(300.0)
                    .lasting(30.0)
                    .with_status(statuses::holosakos()),
            ),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Holos".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.panhaima".into(),
            name: "Panhaima".into(),
            job: Job::SGE,
            cooldown_seconds: 120.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            barrier: Some(
                Barrier::potency(200.0)
                    .lasting(15.0)
                    .renewing(5)
                    .with_status(statuses::panhaima()),
            ),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Panhaima".into(),
            reference_notes: Some(vec![
                "Each unused stack heals 100 potency when the effect ends; that healing is not modeled."
                    .into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.haima".into(),
            name: "Haima".into(),
            job: Job::SGE,
            cooldown_seconds: 120.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::TargetOrSelf,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            barrier: Some(
                Barrier::potency(300.0)
                    .lasting(15.0)
                    .renewing(5)
                    .with_status(statuses::haima()),
            ),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Haima".into(),
            reference_notes: Some(vec![
                "Each unused stack heals 150 potency when the effect ends; that healing is not modeled."
                    .into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.philosophia".into(),
            name: "Philosophia".into(),
            job: Job::SGE,
            cooldown_seconds: 180.0,
            duration_seconds: 20.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Philosophia".into(),
            heal_modifier: Some(HealModifier {
                direction: HealDirection::Given,
                pct: 20.0,
                gcd_only: true,
            }),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.zoe".into(),
            name: "Zoe".into(),
            job: Job::SGE,
            cooldown_seconds: 90.0,
            duration_seconds: 30.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Zoe".into(),
            primes: vec![Prime {
                targets: ids(&[
                    "sge.eukrasian_diagnosis",
                    "sge.eukrasian_prognosis_ii",
                    "sge.pneuma",
                ]),
                effect: PrimeEffect::HealPct(50.0),
                base_form_only: false,
            }],
            reference_notes: Some(vec![
                "In game the plain Diagnosis and Prognosis also use Zoe up; those casts are not in the library."
                    .into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.pneuma".into(),
            name: "Pneuma".into(),
            job: Job::SGE,
            cooldown_seconds: 120.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Pneuma".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.ixochole".into(),
            name: "Ixochole".into(),
            job: Job::SGE,
            cooldown_seconds: 30.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Ixochole".into(),
            reference_notes: Some(vec!["Heal only.".into()]),
            resource_effects: addersgall(ResourceOp::Spend(1)),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.taurochole".into(),
            name: "Taurochole".into(),
            job: Job::SGE,
            cooldown_seconds: 45.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::TargetOrSelf,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Taurochole".into(),
            non_stacking_group: Some("kerachole".into()),
            resource_effects: addersgall(ResourceOp::Spend(1)),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.krasis".into(),
            name: "Krasis".into(),
            job: Job::SGE,
            cooldown_seconds: 60.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::TargetOrSelf,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Krasis".into(),
            heal_modifier: Some(HealModifier {
                direction: HealDirection::Received,
                pct: 20.0,
                gcd_only: false,
            }),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.druochole".into(),
            name: "Druochole".into(),
            job: Job::SGE,
            cooldown_seconds: 1.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Druochole".into(),
            reference_notes: Some(vec!["Heal only. 600 potency.".into()]),
            resource_effects: addersgall(ResourceOp::Spend(1)),
            default_hidden: true,
            ..MitigationType::base()
        },
    ]
}
