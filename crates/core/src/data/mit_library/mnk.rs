//! MNK mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.

use crate::domain::types::{
    EffectKind, EffectStart, HealDirection, HealModifier, HitTrigger, Job, Mechanic, MitAffects,
    MitPerType, MitigationType, SecondaryEffect,
};

pub fn mits() -> Vec<MitigationType> {
    vec![
        MitigationType {
            id: "mnk.feint".into(),
            name: "Feint".into(),
            job: Job::MNK,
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
            id: "mnk.riddle_of_earth".into(),
            name: "Riddle of Earth".into(),
            job: Job::MNK,
            cooldown_seconds: 120.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::with_all(20.0),
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            secondary: vec![SecondaryEffect {
                start: EffectStart::OnTrigger {
                    trigger: HitTrigger::HpLoss,
                    else_at_window_end: false,
                },
                ..SecondaryEffect::at_cast("Earth's Resolve", EffectKind::Regen, 0.0, 15.0)
            }],
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Riddle_of_Earth".into(),
            reference_notes: Some(vec![
                "The regeneration is 100 potency; shown, not counted.".into()
            ]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "mnk.mantra".into(),
            name: "Mantra".into(),
            job: Job::MNK,
            cooldown_seconds: 90.0,
            duration_seconds: 15.0,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            heal_modifier: Some(HealModifier {
                direction: HealDirection::Received,
                pct: 10.0,
                gcd_only: false,
            }),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Mantra".into(),
            ..MitigationType::base()
        },
    ]
}
