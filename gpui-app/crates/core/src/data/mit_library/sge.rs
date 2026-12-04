//! SGE mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Krasis, Eukrasian Diagnosis, Eukrasian Prognosis excluded — rotational cure-potency / heal-buff.
//! Utility entries (planner anchors, 0% mit): Panhaima, Haima, Philosophia, Pneuma, Zoe.

use crate::domain::types::{Job, Mechanic, MitAffects, MitPerType, MitigationType};

pub fn mits() -> Vec<MitigationType> {
    vec![
        MitigationType {
            id: "sge.kerachole".into(),
            name: "Kerachole".into(),
            job: Job::SGE,
            cooldown_seconds: 30.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Kerachole".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.holos".into(),
            name: "Holos".into(),
            job: Job::SGE,
            cooldown_seconds: 120.0,
            duration_seconds: 20.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Holos".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.taurochole".into(),
            name: "Taurochole".into(),
            job: Job::SGE,
            cooldown_seconds: 45.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            affects: MitAffects::TargetOrSelf,
            max_charges: 1,
            mechanic: Mechanic::Mit,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Taurochole".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.panhaima".into(),
            name: "Panhaima".into(),
            job: Job::SGE,
            cooldown_seconds: 120.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::Party,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Panhaima".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.haima".into(),
            name: "Haima".into(),
            job: Job::SGE,
            cooldown_seconds: 120.0,
            duration_seconds: 15.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::TargetOrSelf,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Haima".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.philosophia".into(),
            name: "Philosophia".into(),
            job: Job::SGE,
            cooldown_seconds: 180.0,
            duration_seconds: 20.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Philosophia".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.pneuma".into(),
            name: "Pneuma".into(),
            job: Job::SGE,
            cooldown_seconds: 120.0,
            duration_seconds: 0.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Pneuma".into(),
            ..MitigationType::base()
        },
        MitigationType {
            id: "sge.zoe".into(),
            name: "Zoe".into(),
            job: Job::SGE,
            cooldown_seconds: 90.0,
            duration_seconds: 30.0,
            mitigation_per_type: MitPerType::NONE,
            affects: MitAffects::None_,
            max_charges: 1,
            mechanic: Mechanic::Utility,
            wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Zoe".into(),
            ..MitigationType::base()
        },
    ]
}
