//! GNB mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Nebula is omitted — it upgrades to Great Nebula via trait at L92.
//! Heart of Stone is omitted — it upgrades to Heart of Corundum via trait at L82.
//! Heart of Corundum carries tiered % mit (15% / 8s outer + 15% / 0–4s inner via
//! Clarity of Corundum); its Catharsis of Corundum cure-potency heal and the
//! Brutal Shell transfer are deferred per shielded-mits policy.

use crate::domain::types::{Job, Mechanic, MitAffects, MitPerType, MitigationType, Tier};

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
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Rampart".into(),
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
            id: "gnb.heart_of_corundum".into(),
            name: "Heart of Corundum".into(),
            job: Job::GNB,
            cooldown_seconds: 25.0,
            duration_seconds: 8.0,
            mitigation_per_type: MitPerType::with_all(15.0),
            affects: MitAffects::TargetOrSelf,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            // Catharsis of Corundum (900-potency heal at <50% HP / expiry) deferred per
            // shielded-mits policy. Brutal Shell transfer not modeled.
            tiers: Some(vec![Tier {
                offset_seconds: 0.0,
                duration_seconds: 4.0,
                mitigation_per_type: MitPerType::with_all(15.0),
            }]),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Heart_of_Corundum".into(),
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
            ..MitigationType::base()
        },
    ]
}
