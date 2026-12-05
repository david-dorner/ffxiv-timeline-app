//! RPR mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.

use super::statuses;
use crate::domain::types::{
    Barrier, EffectKind, EffectStart, HitTrigger, Job, Mechanic, MitAffects, MitPerType,
    MitigationType, SecondaryEffect,
};

pub fn mits() -> Vec<MitigationType> {
    vec![
        MitigationType {
            id: "rpr.feint".into(),
            name: "Feint".into(),
            job: Job::RPR,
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
            id: "rpr.arcane_crest".into(),
            name: "Arcane Crest".into(),
            job: Job::RPR,
            cooldown_seconds: 30.0,
            duration_seconds: 5.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Self_,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            barrier: Some(Barrier::max_hp_pct(10.0).with_status(statuses::arcane_crest())),
            secondary: vec![SecondaryEffect {
                start: EffectStart::OnTrigger {
                    trigger: HitTrigger::BarrierAbsorbed,
                    else_at_window_end: false,
                },
                ..SecondaryEffect::at_cast("Crest of Time Returned", EffectKind::Regen, 0.0, 15.0)
            }],
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Arcane_Crest".into(),
            reference_notes: Some(vec![
                "The reaper and nearby party members regenerate HP (50 potency); shown, not counted.".into(),
            ]),
            ..MitigationType::base()
        },
    ]
}
