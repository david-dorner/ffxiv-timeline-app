//! DRG mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Only the melee role action Feint applies.

use crate::domain::types::{Job, Mechanic, MitAffects, MitPerType, MitigationType};

pub fn mits() -> Vec<MitigationType> {
    vec![MitigationType {
        id: "drg.feint".into(),
        name: "Feint".into(),
        job: Job::DRG,
        cooldown_seconds: 90.0,
        duration_seconds: 15.0,
        mitigation_per_type: MitPerType {
            physical: Some(10.0),
            magical: Some(5.0),
            ..MitPerType::NONE
        },
        affects: MitAffects::BossDebuff,
        max_charges: 1,
        mechanic: Mechanic::Mit,
        wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Feint".into(),
        non_stacking_group: Some("feint".into()),
        ..MitigationType::base()
    }]
}
