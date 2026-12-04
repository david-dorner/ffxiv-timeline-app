//! WAR mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Vengeance is omitted — it upgrades to Damnation via trait at L92.
//! Raw Intuition is omitted — it upgrades to Bloodwhetting via trait at L82.
//! Bloodwhetting and Nascent Flash carry tiered % mit (10% / 8s outer + 10% /
//! 0–4s inner via Stem the Flow); their cure-potency heal-on-weaponskill +
//! Stem the Tide barrier are deferred per shielded-mits policy. They also
//! share a single recast in-game (the "war.bloodwhetting_nf" group) — casting
//! one locks the other out for 25s.
//! Shake It Off dispels Thrill of Battle, Damnation, and Bloodwhetting on the
//! caster at cast time (via `consumes_many`); each dispelled effect adds 2pp
//! to the seeded barrier's max-HP fraction (via `barrier_bonus_per_dispelled_pct`).

use crate::domain::types::{
    Barrier, BarrierKind, Job, Mechanic, MitAffects, MitPerType, MitigationType, Tier,
};

pub fn mits() -> Vec<MitigationType> {
    vec![
MitigationType {
id: "war.rampart".into(),
name: "Rampart".into(),
job: Job::WAR,
cooldown_seconds: 90.0,
duration_seconds: 20.0,
mitigation_per_type: MitPerType::with_all(20.0),
affects: MitAffects::Self_,
max_charges: 1,
mechanic: Mechanic::Mit,
wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Rampart".into(),
..MitigationType::base()
},
MitigationType {
id: "war.reprisal".into(),
name: "Reprisal".into(),
job: Job::WAR,
cooldown_seconds: 60.0,
duration_seconds: 15.0,
mitigation_per_type: MitPerType::with_all(10.0),
affects: MitAffects::BossDebuff,
max_charges: 1,
mechanic: Mechanic::Mit,
wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Reprisal".into(),
non_stacking_group: Some("reprisal".into()),
..MitigationType::base()
},
MitigationType {
id: "war.damnation".into(),
name: "Damnation".into(),
job: Job::WAR,
cooldown_seconds: 120.0,
duration_seconds: 15.0,
mitigation_per_type: MitPerType::with_all(40.0),
affects: MitAffects::Self_,
max_charges: 1,
mechanic: Mechanic::Mit,
wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Damnation".into(),
..MitigationType::base()
},
MitigationType {
id: "war.holmgang".into(),
name: "Holmgang".into(),
job: Job::WAR,
cooldown_seconds: 240.0,
duration_seconds: 10.0,
mitigation_per_type: MitPerType::with_all(100.0),
affects: MitAffects::Self_,
max_charges: 1,
mechanic: Mechanic::Invuln,
wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Holmgang".into(),
..MitigationType::base()
},
MitigationType {
id: "war.bloodwhetting".into(),
name: "Bloodwhetting".into(),
job: Job::WAR,
cooldown_seconds: 25.0,
duration_seconds: 8.0,
mitigation_per_type: MitPerType::with_all(10.0),
affects: MitAffects::Self_,
max_charges: 1,
mechanic: Mechanic::Mit,
// 400-potency heal-on-weaponskill + Stem the Tide barrier (cure-potency-based,
// 20s) deferred.
tiers: Some(vec![Tier { offset_seconds: 0.0, duration_seconds: 4.0, mitigation_per_type: MitPerType::with_all(10.0) }]),
shared_recast_group: Some("war.bloodwhetting_nf".into()),
wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Bloodwhetting".into(),
..MitigationType::base()
},
MitigationType {
id: "war.nascent_flash".into(),
name: "Nascent Flash".into(),
job: Job::WAR,
cooldown_seconds: 25.0,
duration_seconds: 8.0,
mitigation_per_type: MitPerType::with_all(10.0),
affects: MitAffects::Target,
max_charges: 1,
mechanic: Mechanic::Mit,
// Heal-on-weaponskill + Stem the Tide barrier components deferred (cure-potency).
tiers: Some(vec![Tier { offset_seconds: 0.0, duration_seconds: 4.0, mitigation_per_type: MitPerType::with_all(10.0) }]),
shared_recast_group: Some("war.bloodwhetting_nf".into()),
wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Nascent_Flash".into(),
..MitigationType::base()
},
MitigationType {
id: "war.thrill_of_battle".into(),
name: "Thrill of Battle".into(),
job: Job::WAR,
cooldown_seconds: 90.0,
duration_seconds: 10.0,
mitigation_per_type: MitPerType::NONE,
affects: MitAffects::Self_,
max_charges: 1,
mechanic: Mechanic::Mit,
max_hp_buff_pct: Some(20.0),
wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Thrill_of_Battle".into(),
..MitigationType::base()
},
MitigationType {
id: "war.shake_it_off".into(),
name: "Shake It Off".into(),
job: Job::WAR,
cooldown_seconds: 90.0,
duration_seconds: 30.0,
mitigation_per_type: MitPerType::NONE,
affects: MitAffects::Party,
max_charges: 1,
mechanic: Mechanic::Mit,
barrier: Some(Barrier { kind: BarrierKind::MaxHpPct, value: 15.0 }),
// Multi-target dispel: ends Thrill of Battle / Damnation / Bloodwhetting
// on the caster slot at this cast's effect_time. Each dispelled type adds
// 2pp to the barrier's max-HP fraction (uniform across party), so the
// seeded barrier is 15/17/19/21% by dispel count.
consumes_many: Some(vec!["war.thrill_of_battle".into(), "war.damnation".into(), "war.bloodwhetting".into()]),
barrier_bonus_per_dispelled_pct: Some(2.0),
wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Shake_It_Off".into(),
reference_notes: Some(vec![
"On cast it ends Thrill of Battle, Damnation, and Bloodwhetting still running on the Warrior (their bars are trimmed). The shield starts at 15% max HP and gains +2 percentage points per effect consumed → 15 / 17 / 19 / 21%.".into(),
]),
..MitigationType::base()
},
    ]
}
