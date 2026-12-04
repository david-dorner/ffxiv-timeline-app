//! DRK mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Source of truth: wiki_url on each entry. Re-verify before changing any %.
//! Shadow Wall is omitted — it upgrades to Shadowed Vigil via trait at L92.

use crate::domain::types::{
    Barrier, BarrierKind, Job, Mechanic, MitAffects, MitPerType, MitigationType,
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
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Rampart".into(),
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
            id: "drk.shadowed_vigil".into(),
            name: "Shadowed Vigil".into(),
            job: Job::DRK,
            cooldown_seconds: 120.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::with_all(40.0),
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Shadowed_Vigil".into(),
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
            id: "drk.living_dead".into(),
            name: "Living Dead".into(),
            job: Job::DRK,
            cooldown_seconds: 300.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::with_all(100.0),
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Invuln,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Living_Dead".into(),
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
            barrier: Some(Barrier {
                kind: BarrierKind::MaxHpPct,
                value: 25.0,
            }),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/The_Blackest_Night".into(),
            ..MitigationType::base()
        },
    ]
}
