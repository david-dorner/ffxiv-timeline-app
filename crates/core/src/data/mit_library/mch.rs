//! MCH mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Physical ranged DPS have no mit role action; only job-specific entries here.
//! Tactician comes first, as Troubadour and Shield Samba do on their jobs.

use crate::domain::types::{Job, Mechanic, MitAffects, MitPerType, MitigationType};

pub fn mits() -> Vec<MitigationType> {
    vec![
        MitigationType {
            id: "mch.tactician".into(),
            name: "Tactician".into(),
            job: Job::MCH,
            cooldown_seconds: 90.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::with_all(15.0),
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Tactician".into(),
            non_stacking_group: Some("phys_range_mit".into()),
            ..MitigationType::base()
        },
        MitigationType {
            id: "mch.dismantle".into(),
            name: "Dismantle".into(),
            job: Job::MCH,
            cooldown_seconds: 120.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::BossDebuff,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Dismantle".into(),
            ..MitigationType::base()
        },
    ]
}
