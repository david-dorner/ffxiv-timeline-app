//! PLD mitigation kit, FFXIV 7.x (Dawntrail), level 100 values.
//! Sentinel is omitted — it upgrades to Guardian via trait at L92.
//! Sheltron is omitted — it upgrades to Holy Sheltron via trait at L82.
//! Holy Sheltron and Intervention carry tiered % mit (15% / 15% and 10% / 10%
//! respectively, with the inner tier covering the first 4s); their cure-potency
//! Knight's Benediction regen is deferred per shielded-mits policy.
//! Intervention also carries a conditional +10% bonus when cast under Rampart
//! or Guardian (cast-time snapshot, applies for the full active window).
//! Passage of Arms is a first-class held ability: the cast applies a 5s effect
//! that refreshes while held, up to a 23s active window (18s max hold + 5s tail).
//! Bulwark's 100% block (deterministic ~20%/hit) is approximated as a flat 20%
//! multiplicative reduction — functionally a second Rampart; see reference note.

use crate::domain::types::{
    Barrier, BarrierKind, ConditionalBonus, Job, Mechanic, MitAffects, MitPerType, MitigationType,
    Tier,
};

pub fn mits() -> Vec<MitigationType> {
    vec![
MitigationType {
id: "pld.rampart".into(),
name: "Rampart".into(),
job: Job::PLD,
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
id: "pld.reprisal".into(),
name: "Reprisal".into(),
job: Job::PLD,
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
id: "pld.guardian".into(),
name: "Guardian".into(),
job: Job::PLD,
cooldown_seconds: 120.0,
duration_seconds: 15.0,
mitigation_per_type: MitPerType::with_all(40.0),
affects: MitAffects::Self_,
max_charges: 1,
mechanic: Mechanic::Mit,
// Cure-potency barrier approximated as flat 15% max HP — revisit when
// potency shields are properly modeled.
barrier: Some(Barrier { kind: BarrierKind::MaxHpPct, value: 15.0 }),
wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Guardian".into(),
reference_notes: Some(vec![
"Shield is an approximation — a flat 15% of max HP; in-game it scales with cure potency, which the app doesn't model.".into(),
]),
..MitigationType::base()
},
MitigationType {
id: "pld.passage_of_arms".into(),
name: "Passage of Arms".into(),
job: Job::PLD,
cooldown_seconds: 120.0,
// Held ability: 5s effect refreshed each tick of hold, up to 23s total
// (18s max hold + 5s residual after release). User extends via the bar's
// right-edge resize handle; default at placement is min.
duration_seconds: 23.0,
min_duration_seconds: Some(5.0),
mitigation_per_type: MitPerType::with_all(15.0),
affects: MitAffects::Party,
max_charges: 1,
mechanic: Mechanic::Mit,
wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Passage_of_Arms".into(),
reference_notes: Some(vec![
"Held/channeled: starts at the 5s minimum; drag the bar's right edge (or use the mit inspector) to extend up to 23s. Placing another Paladin mitigation inside the hold ends the channel early.".into(),
]),
..MitigationType::base()
},
MitigationType {
id: "pld.holy_sheltron".into(),
name: "Holy Sheltron".into(),
job: Job::PLD,
cooldown_seconds: 5.0,
duration_seconds: 8.0,
mitigation_per_type: MitPerType::with_all(15.0),
affects: MitAffects::Self_,
max_charges: 1,
mechanic: Mechanic::Mit,
// Knight's Benediction (250-potency regen, 12s) deferred per shielded-mits policy.
tiers: Some(vec![Tier { offset_seconds: 0.0, duration_seconds: 4.0, mitigation_per_type: MitPerType::with_all(15.0) }]),
wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Holy_Sheltron".into(),
..MitigationType::base()
},
MitigationType {
id: "pld.intervention".into(),
name: "Intervention".into(),
job: Job::PLD,
cooldown_seconds: 10.0,
duration_seconds: 8.0,
mitigation_per_type: MitPerType::with_all(10.0),
affects: MitAffects::Target,
max_charges: 1,
mechanic: Mechanic::Mit,
// Knight's Benediction regen deferred per shielded-mits policy.
tiers: Some(vec![Tier { offset_seconds: 0.0, duration_seconds: 4.0, mitigation_per_type: MitPerType::with_all(10.0) }]),
conditional_bonus: Some(ConditionalBonus {
requires_active: vec!["pld.rampart".into(), "pld.guardian".into()],
mitigation_per_type: MitPerType::with_all(10.0),
}),
wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Intervention".into(),
..MitigationType::base()
},
MitigationType {
id: "pld.hallowed_ground".into(),
name: "Hallowed Ground".into(),
job: Job::PLD,
cooldown_seconds: 420.0,
duration_seconds: 10.0,
mitigation_per_type: MitPerType::with_all(100.0),
affects: MitAffects::Self_,
max_charges: 1,
mechanic: Mechanic::Invuln,
wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Hallowed_Ground".into(),
..MitigationType::base()
},
MitigationType {
id: "pld.bulwark".into(),
name: "Bulwark".into(),
job: Job::PLD,
cooldown_seconds: 90.0,
duration_seconds: 10.0,
mitigation_per_type: MitPerType::with_all(20.0),
affects: MitAffects::Self_,
max_charges: 1,
mechanic: Mechanic::Mit,
wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Bulwark".into(),
reference_notes: Some(vec!["Block modeled as a flat 20% multiplicative reduction.".into()]),
..MitigationType::base()
},
MitigationType {
id: "pld.divine_veil".into(),
name: "Divine Veil".into(),
job: Job::PLD,
cooldown_seconds: 90.0,
duration_seconds: 30.0,
mitigation_per_type: MitPerType::NONE,
affects: MitAffects::Party,
max_charges: 1,
mechanic: Mechanic::Mit,
// Heal-trigger waived per Trust the timeline.
barrier: Some(Barrier { kind: BarrierKind::MaxHpPct, value: 10.0 }),
wiki_url: "https://ffxiv.consolegameswiki.com/wiki/Divine_Veil".into(),
..MitigationType::base()
},
    ]
}
