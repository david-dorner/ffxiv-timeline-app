//! BRD mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Physical ranged DPS have no mit role action; only job-specific entries here.

use crate::domain::types::{
    HealDirection, HealModifier, Job, Mechanic, MitAffects, MitPerType, MitigationType,
};

pub fn mits() -> Vec<MitigationType> {
    vec![
        MitigationType {
            id: "brd.troubadour".into(),
            name: "Troubadour".into(),
            job: Job::BRD,
            cooldown_seconds: 90.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::with_all(15.0),
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Troubadour".into(),
            non_stacking_group: Some("phys_range_mit".into()),
            ..MitigationType::base()
        },
        MitigationType {
            id: "brd.natures_minne".into(),
            name: "Nature's Minne".into(),
            job: Job::BRD,
            cooldown_seconds: 120.0,
            duration_seconds: 15.0,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            heal_modifier: Some(HealModifier {
                direction: HealDirection::Received,
                pct: 15.0,
                gcd_only: false,
            }),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Nature's_Minne".into(),
            ..MitigationType::base()
        },
    ]
}
