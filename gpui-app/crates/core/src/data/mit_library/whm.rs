//! WHM mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Divine Grace excluded — rotational cure-potency / heal-buff.
//! Utility entries (planner anchors, 0% mit): Divine Benison, Liturgy of the Bell, Divine Caress.

use crate::domain::types::{Job, Mechanic, MitAffects, MitPerType, MitigationType};

pub fn mits() -> Vec<MitigationType> {
    vec![
        MitigationType {
            id: "whm.temperance".into(),
            name: "Temperance".into(),
            job: Job::WHM,
            cooldown_seconds: 120.0,
            duration_seconds: 20.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Temperance_(Ability)".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "whm.aquaveil".into(),
            name: "Aquaveil".into(),
            job: Job::WHM,
            cooldown_seconds: 60.0,
            duration_seconds: 8.0,
            mitigation_per_type: MitPerType::with_all(15.0),
            affects: MitAffects::TargetOrSelf,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Aquaveil".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "whm.plenary_indulgence".into(),
            name: "Plenary Indulgence".into(),
            job: Job::WHM,
            cooldown_seconds: 60.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Plenary_Indulgence".into(),
            reference_notes: Some(vec!["Only the 10% damage reduction is modeled.".into()]),
            ..MitigationType::base()
        },
        MitigationType {
            id: "whm.divine_benison".into(),
            name: "Divine Benison".into(),
            job: Job::WHM,
            cooldown_seconds: 30.0, // per-charge recharge
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Self_,
            max_charges: 2,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Divine_Benison".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "whm.liturgy_of_the_bell".into(),
            name: "Liturgy of the Bell".into(),
            job: Job::WHM,
            cooldown_seconds: 180.0,
            duration_seconds: 20.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Liturgy_of_the_Bell".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "whm.divine_caress".into(),
            name: "Divine Caress".into(),
            job: Job::WHM,
            // vestigial — `gated_by` handles placement; CD mirrors the parent's.
            cooldown_seconds: 120.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            gated_by: Some("whm.temperance".into()),
            // 30s execution zone — the Divine Grace buff outlives Temperance's 20s
            // active by 10s, so Divine Caress is castable for the full 30s after the
            // Temperance cast (mirrors AST Sun Sign / Suntouched).
            execution_zone_seconds: Some(30.0),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Divine_Caress".into(),
            ..MitigationType::base()
        },
    ]
}
