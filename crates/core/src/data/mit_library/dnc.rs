//! DNC mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Physical ranged DPS have no mit role action; only job-specific entries here.
//! Improvised Finish is a follow-up of Improvisation: placing it ends the dance,
//! and its shield grows with the time danced (Rising Rhythm gains a stack every
//! 3 s, at most 4).

use super::statuses;
use crate::domain::types::{
    Barrier, EffectKind, Job, Mechanic, MitAffects, MitPerType, MitigationType, SecondaryEffect,
};

pub fn mits() -> Vec<MitigationType> {
    vec![
        MitigationType {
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
        },
        MitigationType {
            id: "dnc.improvisation".into(),
            name: "Improvisation".into(),
            job: Job::DNC,
            cooldown_seconds: 120.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            secondary: vec![SecondaryEffect::at_cast(
                "Improvisation regen",
                EffectKind::Regen,
                0.0,
                15.0,
            )],
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Improvisation".into(),
            reference_notes: Some(vec![
                "Regenerates HP for 15s (100 potency); shown, not counted.".into(),
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "dnc.improvised_finish".into(),
            name: "Improvised Finish".into(),
            job: Job::DNC,
            // No recast of its own: the 120s belong to Improvisation.
            cooldown_seconds: 0.0,
            duration_seconds: 30.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            barrier: Some(
                Barrier::max_hp_pct(5.0)
                    .scaled_by_elapsed(3.0, &[5.0, 6.0, 7.0, 8.0, 10.0])
                    .with_status(statuses::improvised_finish()),
            ),
            gated_by: Some("dnc.improvisation".into()),
            ends_parent: true,
            child_default_offset_seconds: Some(15.0),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Improvised_Finish".into(),
            ..MitigationType::base()
        },
    ]
}
