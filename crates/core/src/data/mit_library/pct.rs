//! PCT mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.

use super::statuses;
use crate::domain::types::{Barrier, Job, Mechanic, MitAffects, MitPerType, MitigationType};

pub fn mits() -> Vec<MitigationType> {
    vec![
MitigationType {
id: "pct.addle".into(),
name: "Addle".into(),
job: Job::PCT,
cooldown_seconds: 90.0,
duration_seconds: 15.0,
mitigation_per_type: MitPerType { physical: Some(5.0), magical: Some(10.0), ..MitPerType::NONE },
affects: MitAffects::BossDebuff,
max_charges: 1,
mechanic: Mechanic::Mit,
wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Addle".into(),
non_stacking_group: Some("addle".into()),
..MitigationType::base()
},
MitigationType {
id: "pct.tempera_coat".into(),
name: "Tempera Coat".into(),
job: Job::PCT,
cooldown_seconds: 120.0,
duration_seconds: 10.0,
mitigation_per_type: MitPerType::NONE,
affects: MitAffects::Self_,
max_charges: 1,
mechanic: Mechanic::Mit,
barrier: Some(Barrier::max_hp_pct(20.0).with_status(statuses::tempera_coat())),
// -60s to self CD when the painter's own shield is fully absorbed by a hit.
cooldown_reduce_on_absorb: Some(60.0),
wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Tempera_Coat".into(),
..MitigationType::base()
},
MitigationType {
id: "pct.tempera_grassa".into(),
name: "Tempera Grassa".into(),
job: Job::PCT,
// vestigial for placement (gated_by handles that); kept equal to the parent's CD.
cooldown_seconds: 120.0,
duration_seconds: 10.0,
mitigation_per_type: MitPerType::NONE,
affects: MitAffects::Party,
max_charges: 1,
mechanic: Mechanic::Mit,
barrier: Some(Barrier::max_hp_pct(10.0).with_status(statuses::tempera_grassa())),
// Dual relationship with Tempera Coat:
//   gated_by — Grassa can only be cast inside Coat's execution zone (default = duration).
//   consumes — casting Grassa drops Coat's barrier pool on the caster.
// Both apply on every Grassa cast; they are independent constraints.
gated_by: Some("pct.tempera_coat".into()),
consumes: Some("pct.tempera_coat".into()),
// -30s to the consumed Coat instance's CD when the painter's own Grassa
// shield is fully absorbed by a hit. Convention: when `consumes` is set,
// the reduction targets the consumed entry, not self.
cooldown_reduce_on_absorb: Some(30.0),
wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Tempera_Grassa".into(),
reference_notes: Some(vec![
"Casting it consumes Tempera Coat — Coat's shield ends and is replaced by this party-wide shield.".into(),
]),
..MitigationType::base()
},
    ]
}
