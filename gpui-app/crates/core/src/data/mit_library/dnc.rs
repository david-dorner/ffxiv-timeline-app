//! DNC mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Physical ranged DPS have no mit role action; only job-specific entries here.
//! Improvised Finish excluded.

use crate::domain::types::{Job, Mechanic, MitAffects, MitPerType, MitigationType};

pub fn mits() -> Vec<MitigationType> {
    vec![MitigationType {
        id: "dnc.shield_samba".into(),
        name: "Shield Samba".into(),
        job: Job::DNC,
        cooldown_seconds: 90.0,
        duration_seconds: 15.0,
        mitigation_per_type: MitPerType::with_all(15.0),
        affects: MitAffects::Party,
        max_charges: 1,
        mechanic: Mechanic::Mit,
        wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Shield_Samba".into(),
        non_stacking_group: Some("phys_range_mit".into()),
        ..MitigationType::base()
    }]
}
