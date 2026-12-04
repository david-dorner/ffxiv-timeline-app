//! AST mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Post-Dawntrail card rework: cards no longer carry damage mit.
//! Aspected Helios excluded — rotational cure-potency.
//! Utility entries (planner anchors, 0% mit): Macrocosmos, Neutral Sect.

use crate::domain::types::{Job, Mechanic, MitAffects, MitPerType, MitigationType};

pub fn mits() -> Vec<MitigationType> {
    vec![
        MitigationType {
            id: "ast.collective_unconscious".into(),
            name: "Collective Unconscious".into(),
            job: Job::AST,
            cooldown_seconds: 60.0,
            duration_seconds: 10.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Collective_Unconscious".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "ast.exaltation".into(),
            name: "Exaltation".into(),
            job: Job::AST,
            cooldown_seconds: 60.0,
            duration_seconds: 8.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::TargetOrSelf,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Exaltation".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "ast.sun_sign".into(),
            name: "Sun Sign".into(),
            job: Job::AST,
            // vestigial — `gated_by` handles placement; CD mirrors the parent's.
            cooldown_seconds: 120.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            gated_by: Some("ast.neutral_sect".into()),
            // 30s execution zone — exceeds Neutral Sect's 20s active by 10s. The
            // Suntouched buff is what gates the cast and outlives its parent.
            execution_zone_seconds: Some(30.0),
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Sun_Sign".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "ast.macrocosmos".into(),
            name: "Macrocosmos".into(),
            job: Job::AST,
            cooldown_seconds: 180.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Macrocosmos".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "ast.neutral_sect".into(),
            name: "Neutral Sect".into(),
            job: Job::AST,
            cooldown_seconds: 120.0,
            duration_seconds: 20.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Neutral_Sect".into(),
            ..MitigationType::base()
        },
    ]
}
