//! SAM mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Third Eye became Tengentsu at level 82; the id keeps its old name. The window
//! ends at the first hit, and that hit starts Tengentsu's Foresight.

use crate::domain::types::{
    EffectKind, EffectStart, HitTrigger, Job, Mechanic, MitAffects, MitPerType, MitigationType,
    SecondaryEffect,
};

pub fn mits() -> Vec<MitigationType> {
    vec![
        MitigationType {
            id: "sam.feint".into(),
            name: "Feint".into(),
            job: Job::SAM,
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
        },
        MitigationType {
            id: "sam.third_eye".into(),
            name: "Tengentsu".into(),
            job: Job::SAM,
            cooldown_seconds: 15.0,
            duration_seconds: 4.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            ends_on: Some(HitTrigger::Hit),
            secondary: vec![SecondaryEffect {
                start: EffectStart::OnTrigger {
                    trigger: HitTrigger::Hit,
                    else_at_window_end: false,
                },
                mitigation_per_type: MitPerType::with_all(10.0),
                ..SecondaryEffect::at_cast(
                    "Tengentsu's Foresight",
                    EffectKind::Mitigation,
                    0.0,
                    9.0,
                )
            }],
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Tengentsu".into(),
            reference_notes: Some(vec![
                "Tengentsu's Foresight also regenerates HP (200 potency); shown, not counted."
                    .into(),
            ]),
            ..MitigationType::base()
        },
    ]
}
