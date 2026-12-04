//! BLM mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.

use crate::domain::types::{
    Barrier, BarrierKind, Job, Mechanic, MitAffects, MitPerType, MitigationType,
};

pub fn mits() -> Vec<MitigationType> {
    vec![
        MitigationType {
            id: "blm.addle".into(),
            name: "Addle".into(),
            job: Job::BLM,
            cooldown_seconds: 90.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType {
                physical: Some(5.0),
                magical: Some(10.0),
                ..MitPerType::NONE
            },
            affects: MitAffects::BossDebuff,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Addle".into(),
            non_stacking_group: Some("addle".into()),
            ..MitigationType::base()
        },
        MitigationType {
            id: "blm.manaward".into(),
            name: "Manaward".into(),
            job: Job::BLM,
            cooldown_seconds: 120.0,
            duration_seconds: 20.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            barrier: Some(Barrier {
                kind: BarrierKind::MaxHpPct,
                value: 30.0,
            }),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Manaward".into(),
            ..MitigationType::base()
        },
    ]
}
