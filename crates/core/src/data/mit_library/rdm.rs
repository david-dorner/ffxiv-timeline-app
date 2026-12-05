//! RDM mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Magick Barrier is a flat magical mit despite its name; it also raises the
//! healing received by the party.

use crate::domain::types::{
    HealDirection, HealModifier, Job, Mechanic, MitAffects, MitPerType, MitigationType,
};

pub fn mits() -> Vec<MitigationType> {
    vec![
        MitigationType {
            id: "rdm.addle".into(),
            name: "Addle".into(),
            job: Job::RDM,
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
            id: "rdm.magick_barrier".into(),
            name: "Magick Barrier".into(),
            job: Job::RDM,
            cooldown_seconds: 120.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType {
                magical: Some(10.0),
                ..MitPerType::NONE
            },
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Magick_Barrier".into(),
            heal_modifier: Some(HealModifier {
                direction: HealDirection::Received,
                pct: 5.0,
                gcd_only: false,
            }),
            reference_notes: Some(vec![
                "Despite the name, a flat magical reduction, not a shield.".into(),
            ]),
            ..MitigationType::base()
        },
    ]
}
