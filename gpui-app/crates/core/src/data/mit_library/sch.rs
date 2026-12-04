//! SCH mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Adloquium, Succor, Concitation, Seraphic Veil excluded — rotational cure-potency.
//! Fey Illumination also grants +10% healing magic potency; only the mit component is modeled.
//! Protraction's +10% received-healing component is dropped per shielded-mits / heal-buff policy;
//! the +10% max-HP buff is first-class.
//! Utility entries (planner anchors, 0% mit): Recitation, Deployment Tactics, Summon Seraph, Consolation.

use crate::domain::types::{Job, Mechanic, MitAffects, MitPerType, MitigationType};

pub fn mits() -> Vec<MitigationType> {
    vec![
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
            id: "sch.protraction".into(),
            name: "Protraction".into(),
            job: Job::SCH,
            cooldown_seconds: 60.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::TargetOrSelf,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            // +10% max HP for 10s. The in-game +10% received-healing component is
            // dropped per shielded-mits / heal-buff policy.
            max_hp_buff_pct: Some(10.0),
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
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.deployment_tactics".into(),
            name: "Deployment Tactics".into(),
            job: Job::SCH,
            cooldown_seconds: 90.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Deployment_Tactics".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sch.summon_seraph".into(),
            name: "Summon Seraph".into(),
            job: Job::SCH,
            cooldown_seconds: 120.0,
            duration_seconds: 22.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Summon_Seraph".into(),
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
            mechanic: Mechanic::Utility,
            gated_by: Some("sch.summon_seraph".into()),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Consolation".into(),
            ..MitigationType::base()
        },
    ]
}
