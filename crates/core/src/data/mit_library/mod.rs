//! The bundled mitigation library (21 jobs). Static data -- never deserialized
//! from files and not user-editable; users only place **instances**.
//!
//! Each job file exposes `mits() -> Vec<MitigationType>`. The aggregated list is
//! validated once, lazily, by [`validate_library`]; an invalid bundled library
//! is a programmer error and panics on first access.

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::domain::types::{
    Barrier, BarrierBasis, BarrierKind, HealDirection, Job, MitAffects, MitigationType,
    ResourceDef, Role,
};

pub mod ast;
pub mod blm;
pub mod brd;
pub mod dnc;
pub mod drg;
pub mod drk;
pub mod gnb;
pub mod mch;
pub mod mnk;
pub mod nin;
pub mod pct;
pub mod pld;
pub mod rdm;
pub mod rpr;
mod rules;
pub mod sam;
pub mod sch;
pub mod sge;
pub mod smn;
pub mod statuses;
pub mod vpr;
pub mod war;
pub mod whm;

/// Every library entry, in library order (PLD, WAR, DRK, GNB, WHM,
/// SCH, AST, SGE, MNK, DRG, NIN, SAM, RPR, VPR, BRD, MCH, DNC, BLM, SMN, RDM, PCT).
fn build_library() -> Vec<MitigationType> {
    [
        pld::mits(),
        war::mits(),
        drk::mits(),
        gnb::mits(),
        whm::mits(),
        sch::mits(),
        ast::mits(),
        sge::mits(),
        mnk::mits(),
        drg::mits(),
        nin::mits(),
        sam::mits(),
        rpr::mits(),
        vpr::mits(),
        brd::mits(),
        mch::mits(),
        dnc::mits(),
        blm::mits(),
        smn::mits(),
        rdm::mits(),
        pct::mits(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

struct Library {
    mits: Vec<MitigationType>,
    /// id -> index into `mits` (a later duplicate id wins).
    by_id: HashMap<String, usize>,
}

static LIBRARY: LazyLock<Library> = LazyLock::new(|| {
    let mits = build_library();
    validate_library(&mits).expect("invalid bundled mitigation library");
    let by_id = index_by_id(&mits);
    Library { mits, by_id }
});

fn index_by_id(mits: &[MitigationType]) -> HashMap<String, usize> {
    mits.iter()
        .enumerate()
        .map(|(i, m)| (m.id.clone(), i))
        .collect()
}

/// Load-time validation against the bundled gauges: every cross-reference must
/// resolve to a real library entry and numeric fields must be sane. Catches
/// typos and the case where a parent entry is removed without auditing its
/// children. Returns the first problem found.
pub fn validate_library(library: &[MitigationType]) -> Result<(), String> {
    let resources: Vec<ResourceDef> = Job::ALL
        .iter()
        .flat_map(|job| {
            crate::data::resources::resources_for_job(*job)
                .iter()
                .cloned()
        })
        .collect();
    validate_library_with(library, &resources)
}

/// [`validate_library`] with the gauge table given, so a test defines its own.
pub fn validate_library_with(
    library: &[MitigationType],
    resources: &[ResourceDef],
) -> Result<(), String> {
    let by_id = index_by_id(library);
    let parents: std::collections::HashSet<&str> = library
        .iter()
        .filter_map(|m| m.gated_by.as_deref())
        .collect();
    for mit in library {
        if let Some(gated_by) = &mit.gated_by {
            if !by_id.contains_key(gated_by) {
                return Err(format!(
                    "mit-library: {} is gated_by \"{}\" but no such entry exists",
                    mit.id, gated_by
                ));
            }
        }
        if let Some(buff) = mit.max_hp_buff_pct {
            if buff <= 0.0 {
                return Err(format!(
                    "mit-library: {} max_hp_buff_pct must be > 0 if present",
                    mit.id
                ));
            }
        }
        if let Some(min) = mit.min_duration_seconds {
            if min <= 0.0 {
                return Err(format!(
                    "mit-library: {} min_duration_seconds must be > 0 if present",
                    mit.id
                ));
            }
            if min >= mit.duration_seconds {
                return Err(format!(
                    "mit-library: {} min_duration_seconds ({}) must be < duration_seconds ({})",
                    mit.id, min, mit.duration_seconds
                ));
            }
        }
        if let Some(tiers) = &mit.tiers {
            for (i, t) in tiers.iter().enumerate() {
                if t.offset_seconds < 0.0 {
                    return Err(format!(
                        "mit-library: {} tiers[{}].offset_seconds must be >= 0",
                        mit.id, i
                    ));
                }
                if t.duration_seconds <= 0.0 {
                    return Err(format!(
                        "mit-library: {} tiers[{}].duration_seconds must be > 0",
                        mit.id, i
                    ));
                }
                if t.offset_seconds + t.duration_seconds > mit.duration_seconds {
                    return Err(format!(
                        "mit-library: {} tiers[{}] extends past parent duration_seconds ({})",
                        mit.id, i, mit.duration_seconds
                    ));
                }
                if !t.mitigation_per_type.has_nonzero_magnitude() {
                    return Err(format!(
                        "mit-library: {} tiers[{}].mitigation_per_type must declare a non-zero reduction",
                        mit.id, i
                    ));
                }
            }
        }
        if let Some(consumes_many) = &mit.consumes_many {
            if mit.consumes.as_deref().is_some_and(|c| !c.is_empty()) {
                return Err(format!(
                    "mit-library: {} sets both consumes and consumes_many — pick one",
                    mit.id
                ));
            }
            if consumes_many.is_empty() {
                return Err(format!(
                    "mit-library: {} consumes_many must be non-empty if present",
                    mit.id
                ));
            }
            for r in consumes_many {
                if !by_id.contains_key(r) {
                    return Err(format!(
                        "mit-library: {} consumes_many references \"{}\" but no such entry exists",
                        mit.id, r
                    ));
                }
            }
        }
        if let Some(bonus) = mit.barrier_bonus_per_dispelled_pct {
            if bonus <= 0.0 {
                return Err(format!(
                    "mit-library: {} barrier_bonus_per_dispelled_pct must be > 0 if present",
                    mit.id
                ));
            }
            if mit.consumes_many.is_none() {
                return Err(format!(
                    "mit-library: {} barrier_bonus_per_dispelled_pct requires consumes_many",
                    mit.id
                ));
            }
            match &mit.barrier {
                None => {
                    return Err(format!(
                        "mit-library: {} barrier_bonus_per_dispelled_pct requires barrier",
                        mit.id
                    ));
                }
                Some(b) if b.kind != BarrierKind::MaxHpPct => {
                    return Err(format!(
                        "mit-library: {} barrier_bonus_per_dispelled_pct requires a max_hp_pct barrier",
                        mit.id
                    ));
                }
                Some(_) => {}
            }
        }
        if let Some(barrier) = &mit.barrier {
            validate_barrier(mit, barrier)?;
        }
        if let Some(h) = &mit.heal_modifier {
            if h.pct <= 0.0 {
                return Err(format!(
                    "mit-library: {} heal_modifier.pct must be > 0",
                    mit.id
                ));
            }
            if h.direction == HealDirection::Received
                && !matches!(
                    mit.affects,
                    MitAffects::Self_
                        | MitAffects::Target
                        | MitAffects::TargetOrSelf
                        | MitAffects::Party
                )
            {
                return Err(format!(
                    "mit-library: {} a received heal_modifier needs affects self, target, target_or_self or party",
                    mit.id
                ));
            }
            if mit
                .barrier
                .as_ref()
                .is_some_and(|b| b.kind == BarrierKind::Potency)
            {
                return Err(format!(
                    "mit-library: {} cannot carry both a heal_modifier and a potency barrier",
                    mit.id
                ));
            }
        }
        if mit.gcd
            && mit.gated_by.is_none()
            && (mit.cooldown_seconds != 2.5 || mit.max_charges != 1)
        {
            return Err(format!(
                "mit-library: {} a gcd entry needs cooldown_seconds 2.5 and max_charges 1",
                mit.id
            ));
        }
        if mit.default_hidden {
            if mit.gated_by.is_some() {
                return Err(format!(
                    "mit-library: {} default_hidden is not allowed on a gated child",
                    mit.id
                ));
            }
            if parents.contains(mit.id.as_str()) {
                return Err(format!(
                    "mit-library: {} default_hidden is not allowed on an entry that has gated children",
                    mit.id
                ));
            }
        }
        if let Some(cb) = &mit.conditional_bonus {
            if cb.requires_active.is_empty() {
                return Err(format!(
                    "mit-library: {} conditional_bonus.requires_active must be non-empty",
                    mit.id
                ));
            }
            for r in &cb.requires_active {
                if !by_id.contains_key(r) {
                    return Err(format!(
                        "mit-library: {} conditional_bonus.requires_active references \"{}\" but no such entry exists",
                        mit.id, r
                    ));
                }
            }
            if !cb.mitigation_per_type.has_nonzero_magnitude() {
                return Err(format!(
                    "mit-library: {} conditional_bonus.mitigation_per_type must declare a non-zero reduction",
                    mit.id
                ));
            }
        }
    }
    rules::validate_cast_data(library, resources)
}

/// True for zero, negative and NaN.
fn not_positive(v: f64) -> bool {
    v.is_nan() || v <= 0.0
}

/// Barrier sanity: positive sizes, potency only on healers, a caster basis only
/// where it means something, a tank potency only on a tank's percent barrier.
fn validate_barrier(mit: &MitigationType, barrier: &Barrier) -> Result<(), String> {
    let id = &mit.id;
    if not_positive(barrier.value) {
        return Err(format!("mit-library: {id} barrier.value must be > 0"));
    }
    if let Some(d) = barrier.duration_seconds {
        if not_positive(d) {
            return Err(format!(
                "mit-library: {id} barrier.duration_seconds must be > 0 if present"
            ));
        }
    }
    if barrier.kind == BarrierKind::Potency && mit.job.role() != Role::Healer {
        return Err(format!(
            "mit-library: {id} a potency barrier requires a healer job"
        ));
    }
    if barrier.basis == BarrierBasis::Caster && barrier.kind != BarrierKind::MaxHpPct {
        return Err(format!(
            "mit-library: {id} a caster basis requires a max_hp_pct barrier"
        ));
    }
    if let Some(potency) = barrier.tank_potency {
        if not_positive(potency) {
            return Err(format!(
                "mit-library: {id} barrier.tank_potency must be > 0"
            ));
        }
        if barrier.kind != BarrierKind::MaxHpPct || mit.job.role() != Role::Tank {
            return Err(format!(
                "mit-library: {id} tank_potency requires a max_hp_pct barrier of a tank job"
            ));
        }
    }
    Ok(())
}

/// The whole bundled library, validated on first access.
pub fn mit_library() -> &'static [MitigationType] {
    &LIBRARY.mits
}

pub fn get_mit_by_id(id: &str) -> Option<&'static MitigationType> {
    LIBRARY.by_id.get(id).map(|&i| &LIBRARY.mits[i])
}

pub fn get_mits_for_job(job: Job) -> Vec<&'static MitigationType> {
    LIBRARY.mits.iter().filter(|m| m.job == job).collect()
}

/// Library entries that gate `parent_id` (i.e., declare `gated_by: parent_id`).
/// Used by the store for auto-spawn and by the inspector to populate the Children
/// section. Returns `[]` when no entries are gated by `parent_id`.
pub fn get_gated_children_of(parent_id: &str) -> Vec<&'static MitigationType> {
    LIBRARY
        .mits
        .iter()
        .filter(|m| m.gated_by.as_deref() == Some(parent_id))
        .collect()
}

/// Other library entries that share `mit`'s recast group, excluding `mit` itself.
/// Returns `[]` when `mit` has no group.
pub fn get_shared_recast_partners(mit: &MitigationType) -> Vec<&'static MitigationType> {
    let Some(group) = mit.shared_recast_group.as_deref().filter(|g| !g.is_empty()) else {
        return Vec::new();
    };
    LIBRARY
        .mits
        .iter()
        .filter(|m| m.shared_recast_group.as_deref() == Some(group) && m.id != mit.id)
        .collect()
}

#[cfg(test)]
mod rules_tests;
#[cfg(test)]
mod table_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::{
        Barrier, ConditionalBonus, HealModifier, MitAffects, MitPerType, Tier,
    };

    // These exercise the load-time validation and the lookups.

    fn entry(id: &str) -> MitigationType {
        MitigationType {
            id: id.into(),
            name: id.into(),
            duration_seconds: 20.0,
            mitigation_per_type: MitPerType::with_all(10.0),
            ..MitigationType::base()
        }
    }

    fn err_of(lib: &[MitigationType]) -> String {
        validate_library(lib).expect_err("expected a validation error")
    }

    #[test]
    fn bundled_library_is_valid_and_complete() {
        assert_eq!(validate_library(mit_library()), Ok(()));
        for job in Job::ALL {
            assert!(!get_mits_for_job(*job).is_empty(), "no entries for {job:?}");
        }
        let ids: std::collections::HashSet<&str> =
            mit_library().iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids.len(), mit_library().len(), "duplicate ids in library");
        for m in mit_library() {
            assert!(
                m.id.starts_with(&format!("{}.", m.job.as_str().to_lowercase())),
                "{} id prefix does not match job {}",
                m.id,
                m.job.as_str()
            );
        }
    }

    #[test]
    fn lookups_resolve() {
        assert_eq!(
            get_mit_by_id("pld.rampart").map(|m| m.name.as_str()),
            Some("Rampart")
        );
        assert!(get_mit_by_id("nope").is_none());
        assert!(get_mits_for_job(Job::PLD).iter().all(|m| m.job == Job::PLD));
        let kids: Vec<&str> = get_gated_children_of("whm.temperance")
            .iter()
            .map(|m| m.id.as_str())
            .collect();
        assert_eq!(kids, vec!["whm.divine_caress"]);
        assert!(get_gated_children_of("pld.rampart").is_empty());
        let nf = get_mit_by_id("war.nascent_flash");
        let partners: Vec<&str> = nf
            .map(get_shared_recast_partners)
            .unwrap_or_default()
            .iter()
            .map(|m| m.id.as_str())
            .collect();
        assert_eq!(partners, vec!["war.bloodwhetting"]);
        assert!(get_shared_recast_partners(&entry("x.y")).is_empty());
    }

    #[test]
    fn rejects_unknown_gated_by() {
        let mut m = entry("a.child");
        m.gated_by = Some("a.missing".into());
        assert_eq!(
            err_of(&[m]),
            "mit-library: a.child is gated_by \"a.missing\" but no such entry exists"
        );
    }

    #[test]
    fn rejects_non_positive_max_hp_buff() {
        let mut m = entry("a.buff");
        m.max_hp_buff_pct = Some(0.0);
        assert_eq!(
            err_of(&[m]),
            "mit-library: a.buff max_hp_buff_pct must be > 0 if present"
        );
    }

    #[test]
    fn rejects_bad_min_duration() {
        let mut m = entry("a.held");
        m.min_duration_seconds = Some(0.0);
        assert_eq!(
            err_of(&[m.clone()]),
            "mit-library: a.held min_duration_seconds must be > 0 if present"
        );
        m.min_duration_seconds = Some(20.0);
        assert_eq!(
            err_of(&[m]),
            "mit-library: a.held min_duration_seconds (20) must be < duration_seconds (20)"
        );
    }

    #[test]
    fn rejects_bad_tiers() {
        let tier = |offset: f64, dur: f64, pct: f64| Tier {
            offset_seconds: offset,
            duration_seconds: dur,
            mitigation_per_type: MitPerType::with_all(pct),
        };
        let with = |t: Tier| {
            let mut m = entry("a.tier");
            m.tiers = Some(vec![t]);
            m
        };
        assert_eq!(
            err_of(&[with(tier(-1.0, 4.0, 10.0))]),
            "mit-library: a.tier tiers[0].offset_seconds must be >= 0"
        );
        assert_eq!(
            err_of(&[with(tier(0.0, 0.0, 10.0))]),
            "mit-library: a.tier tiers[0].duration_seconds must be > 0"
        );
        assert_eq!(
            err_of(&[with(tier(18.0, 4.0, 10.0))]),
            "mit-library: a.tier tiers[0] extends past parent duration_seconds (20)"
        );
        assert_eq!(
            err_of(&[with(tier(0.0, 4.0, 0.0))]),
            "mit-library: a.tier tiers[0].mitigation_per_type must declare a non-zero reduction"
        );
    }

    #[test]
    fn rejects_bad_consumes_many() {
        let target = entry("a.target");
        let mut m = entry("a.consumer");
        m.consumes = Some("a.target".into());
        m.consumes_many = Some(vec!["a.target".into()]);
        assert_eq!(
            err_of(&[target.clone(), m.clone()]),
            "mit-library: a.consumer sets both consumes and consumes_many — pick one"
        );
        m.consumes = None;
        m.consumes_many = Some(vec![]);
        assert_eq!(
            err_of(&[target.clone(), m.clone()]),
            "mit-library: a.consumer consumes_many must be non-empty if present"
        );
        m.consumes_many = Some(vec!["a.gone".into()]);
        assert_eq!(
            err_of(&[target, m]),
            "mit-library: a.consumer consumes_many references \"a.gone\" but no such entry exists"
        );
    }

    #[test]
    fn rejects_bad_barrier_bonus() {
        let target = entry("a.target");
        let mut m = entry("a.consumer");
        m.barrier_bonus_per_dispelled_pct = Some(0.0);
        assert_eq!(
            err_of(&[target.clone(), m.clone()]),
            "mit-library: a.consumer barrier_bonus_per_dispelled_pct must be > 0 if present"
        );
        m.barrier_bonus_per_dispelled_pct = Some(2.0);
        assert_eq!(
            err_of(&[target.clone(), m.clone()]),
            "mit-library: a.consumer barrier_bonus_per_dispelled_pct requires consumes_many"
        );
        m.consumes_many = Some(vec!["a.target".into()]);
        assert_eq!(
            err_of(&[target.clone(), m.clone()]),
            "mit-library: a.consumer barrier_bonus_per_dispelled_pct requires barrier"
        );
        m.barrier = Some(Barrier::max_hp_pct(15.0));
        assert_eq!(validate_library(&[target, m]), Ok(()));
    }

    #[test]
    fn rejects_bad_conditional_bonus() {
        let target = entry("a.target");
        let mut m = entry("a.cond");
        m.conditional_bonus = Some(ConditionalBonus {
            requires_active: vec![],
            mitigation_per_type: MitPerType::with_all(10.0),
        });
        assert_eq!(
            err_of(&[target.clone(), m.clone()]),
            "mit-library: a.cond conditional_bonus.requires_active must be non-empty"
        );
        m.conditional_bonus = Some(ConditionalBonus {
            requires_active: vec!["a.gone".into()],
            mitigation_per_type: MitPerType::with_all(10.0),
        });
        assert_eq!(
            err_of(&[target.clone(), m.clone()]),
            "mit-library: a.cond conditional_bonus.requires_active references \"a.gone\" but no such entry exists"
        );
        m.conditional_bonus = Some(ConditionalBonus {
            requires_active: vec!["a.target".into()],
            mitigation_per_type: MitPerType::NONE,
        });
        assert_eq!(
            err_of(&[target, m]),
            "mit-library: a.cond conditional_bonus.mitigation_per_type must declare a non-zero reduction"
        );
    }

    fn healer_entry(id: &str) -> MitigationType {
        MitigationType {
            job: Job::SCH,
            ..entry(id)
        }
    }

    fn potency_entry(id: &str) -> MitigationType {
        MitigationType {
            barrier: Some(Barrier::potency(100.0)),
            ..healer_entry(id)
        }
    }

    fn modifier_entry(id: &str, direction: HealDirection, affects: MitAffects) -> MitigationType {
        MitigationType {
            affects,
            heal_modifier: Some(HealModifier {
                direction,
                pct: 10.0,
                gcd_only: false,
            }),
            ..healer_entry(id)
        }
    }

    #[test]
    fn rejects_a_non_positive_barrier_value() {
        for value in [0.0, -5.0, f64::NAN] {
            let m = MitigationType {
                barrier: Some(Barrier::max_hp_pct(value)),
                ..entry("a.shield")
            };
            assert_eq!(
                err_of(&[m]),
                "mit-library: a.shield barrier.value must be > 0"
            );
        }
    }

    #[test]
    fn rejects_a_non_positive_barrier_duration() {
        for d in [0.0, -1.0] {
            let m = MitigationType {
                barrier: Some(Barrier::max_hp_pct(10.0).lasting(d)),
                ..entry("a.shield")
            };
            assert_eq!(
                err_of(&[m]),
                "mit-library: a.shield barrier.duration_seconds must be > 0 if present"
            );
        }
        let ok = MitigationType {
            barrier: Some(Barrier::max_hp_pct(10.0).lasting(30.0)),
            ..entry("a.shield")
        };
        assert_eq!(validate_library(&[ok]), Ok(()));
    }

    #[test]
    fn rejects_a_potency_barrier_on_a_non_healer() {
        let m = MitigationType {
            barrier: Some(Barrier::potency(100.0)),
            ..entry("a.tank_shield")
        };
        assert_eq!(
            err_of(&[m]),
            "mit-library: a.tank_shield a potency barrier requires a healer job"
        );
        assert_eq!(validate_library(&[potency_entry("a.heal")]), Ok(()));
    }

    #[test]
    fn rejects_a_caster_basis_on_a_potency_barrier() {
        let m = MitigationType {
            barrier: Some(Barrier::potency(100.0).from_caster()),
            ..healer_entry("a.shield")
        };
        assert_eq!(
            err_of(&[m]),
            "mit-library: a.shield a caster basis requires a max_hp_pct barrier"
        );
        let ok = MitigationType {
            barrier: Some(Barrier::max_hp_pct(10.0).from_caster()),
            ..entry("a.shield")
        };
        assert_eq!(validate_library(&[ok]), Ok(()));
    }

    #[test]
    fn rejects_a_tank_potency_off_a_tank_percent_barrier() {
        let tank = |barrier| MitigationType {
            job: Job::WAR,
            barrier: Some(barrier),
            ..entry("a.tank_shield")
        };
        assert_eq!(
            err_of(&[MitigationType {
                job: Job::SCH,
                ..tank(Barrier::max_hp_pct(10.0).with_tank_potency(400.0))
            }]),
            "mit-library: a.tank_shield tank_potency requires a max_hp_pct barrier of a tank job"
        );
        let mut potency = Barrier::potency(400.0);
        potency.tank_potency = Some(400.0);
        assert_eq!(
            err_of(&[MitigationType {
                job: Job::SCH,
                barrier: Some(potency),
                ..entry("a.tank_shield")
            }]),
            "mit-library: a.tank_shield tank_potency requires a max_hp_pct barrier of a tank job"
        );
        assert_eq!(
            err_of(&[tank(Barrier::max_hp_pct(10.0).with_tank_potency(0.0))]),
            "mit-library: a.tank_shield barrier.tank_potency must be > 0"
        );
        assert_eq!(
            validate_library(&[tank(Barrier::max_hp_pct(10.0).with_tank_potency(400.0))]),
            Ok(())
        );
    }

    #[test]
    fn rejects_a_dispel_bonus_on_a_potency_barrier() {
        let target = healer_entry("a.target");
        let mut m = potency_entry("a.consumer");
        m.consumes_many = Some(vec!["a.target".into()]);
        m.barrier_bonus_per_dispelled_pct = Some(2.0);
        assert_eq!(
            err_of(&[target, m]),
            "mit-library: a.consumer barrier_bonus_per_dispelled_pct requires a max_hp_pct barrier"
        );
    }

    #[test]
    fn rejects_a_non_positive_heal_modifier() {
        let mut m = modifier_entry("a.mod", HealDirection::Given, MitAffects::Party);
        m.heal_modifier = Some(HealModifier {
            direction: HealDirection::Given,
            pct: 0.0,
            gcd_only: false,
        });
        assert_eq!(
            err_of(&[m]),
            "mit-library: a.mod heal_modifier.pct must be > 0"
        );
    }

    #[test]
    fn a_received_heal_modifier_needs_a_recipient() {
        for affects in [MitAffects::BossDebuff, MitAffects::None_] {
            let m = modifier_entry("a.mod", HealDirection::Received, affects);
            assert_eq!(
                err_of(&[m]),
                "mit-library: a.mod a received heal_modifier needs affects self, target, target_or_self or party"
            );
        }
        for affects in [
            MitAffects::Self_,
            MitAffects::Target,
            MitAffects::TargetOrSelf,
            MitAffects::Party,
        ] {
            let m = modifier_entry("a.mod", HealDirection::Received, affects);
            assert_eq!(validate_library(&[m]), Ok(()), "{affects:?}");
        }
        // A given modifier works for any reach.
        let given = modifier_entry("a.mod", HealDirection::Given, MitAffects::None_);
        assert_eq!(validate_library(&[given]), Ok(()));
    }

    #[test]
    fn rejects_an_entry_with_both_a_heal_modifier_and_a_potency_barrier() {
        let m = MitigationType {
            barrier: Some(Barrier::potency(100.0)),
            ..modifier_entry("a.both", HealDirection::Given, MitAffects::Party)
        };
        assert_eq!(
            err_of(&[m]),
            "mit-library: a.both cannot carry both a heal_modifier and a potency barrier"
        );
        // A max-HP barrier next to a modifier is allowed.
        let ok = MitigationType {
            barrier: Some(Barrier::max_hp_pct(10.0)),
            ..modifier_entry("a.both", HealDirection::Given, MitAffects::Party)
        };
        assert_eq!(validate_library(&[ok]), Ok(()));
    }

    #[test]
    fn a_gcd_entry_needs_no_barrier() {
        let none = MitigationType {
            gcd: true,
            cooldown_seconds: 2.5,
            ..healer_entry("a.gcd")
        };
        assert_eq!(validate_library(&[none]), Ok(()));
        let percent = MitigationType {
            gcd: true,
            cooldown_seconds: 2.5,
            barrier: Some(Barrier::max_hp_pct(10.0)),
            ..healer_entry("a.gcd")
        };
        assert_eq!(validate_library(&[percent]), Ok(()));
    }

    #[test]
    fn a_free_standing_gcd_entry_needs_a_2_5_second_recast_and_one_charge() {
        let gcd = |cooldown_seconds: f64, max_charges: u32| MitigationType {
            gcd: true,
            cooldown_seconds,
            max_charges,
            ..potency_entry("a.gcd")
        };
        let msg = "mit-library: a.gcd a gcd entry needs cooldown_seconds 2.5 and max_charges 1";
        assert_eq!(err_of(&[gcd(0.0, 1)]), msg);
        assert_eq!(err_of(&[gcd(5.0, 1)]), msg);
        assert_eq!(err_of(&[gcd(2.5, 2)]), msg);
        assert_eq!(validate_library(&[gcd(2.5, 1)]), Ok(()));
    }

    #[test]
    fn a_gated_gcd_child_may_have_charges() {
        let parent = healer_entry("a.parent");
        let child = MitigationType {
            gcd: true,
            cooldown_seconds: 180.0,
            max_charges: 2,
            gated_by: Some("a.parent".into()),
            ..potency_entry("a.child")
        };
        assert_eq!(validate_library(&[parent, child]), Ok(()));
    }

    #[test]
    fn rejects_default_hidden_on_a_gated_child() {
        let parent = healer_entry("a.parent");
        let child = MitigationType {
            default_hidden: true,
            gated_by: Some("a.parent".into()),
            ..healer_entry("a.child")
        };
        assert_eq!(
            err_of(&[parent, child]),
            "mit-library: a.child default_hidden is not allowed on a gated child"
        );
    }

    #[test]
    fn rejects_default_hidden_on_an_entry_with_gated_children() {
        let parent = MitigationType {
            default_hidden: true,
            ..healer_entry("a.parent")
        };
        let child = MitigationType {
            gated_by: Some("a.parent".into()),
            ..healer_entry("a.child")
        };
        assert_eq!(
            err_of(&[parent, child]),
            "mit-library: a.parent default_hidden is not allowed on an entry that has gated children"
        );
        let alone = MitigationType {
            default_hidden: true,
            ..healer_entry("a.alone")
        };
        assert_eq!(validate_library(&[alone]), Ok(()));
    }

    /// The ids every earlier release shipped. Removing or renaming one breaks
    /// saved timelines, so this list only ever grows.
    const SHIPPED_IDS: [&str; 82] = [
        "ast.collective_unconscious",
        "ast.exaltation",
        "ast.macrocosmos",
        "ast.neutral_sect",
        "ast.sun_sign",
        "blm.addle",
        "blm.manaward",
        "brd.troubadour",
        "dnc.shield_samba",
        "drg.feint",
        "drk.dark_mind",
        "drk.dark_missionary",
        "drk.living_dead",
        "drk.oblation",
        "drk.rampart",
        "drk.reprisal",
        "drk.shadowed_vigil",
        "drk.the_blackest_night",
        "gnb.camouflage",
        "gnb.great_nebula",
        "gnb.heart_of_corundum",
        "gnb.heart_of_light",
        "gnb.rampart",
        "gnb.reprisal",
        "gnb.superbolide",
        "mch.dismantle",
        "mch.tactician",
        "mnk.feint",
        "mnk.riddle_of_earth",
        "nin.feint",
        "nin.shade_shift",
        "pct.addle",
        "pct.tempera_coat",
        "pct.tempera_grassa",
        "pld.bulwark",
        "pld.divine_veil",
        "pld.guardian",
        "pld.hallowed_ground",
        "pld.holy_sheltron",
        "pld.intervention",
        "pld.passage_of_arms",
        "pld.rampart",
        "pld.reprisal",
        "rdm.addle",
        "rdm.magick_barrier",
        "rpr.arcane_crest",
        "rpr.feint",
        "sam.feint",
        "sam.third_eye",
        "sch.consolation",
        "sch.deployment_tactics",
        "sch.expedient",
        "sch.fey_illumination",
        "sch.protraction",
        "sch.recitation",
        "sch.sacred_soil",
        "sch.summon_seraph",
        "sge.haima",
        "sge.holos",
        "sge.kerachole",
        "sge.panhaima",
        "sge.philosophia",
        "sge.pneuma",
        "sge.taurochole",
        "sge.zoe",
        "smn.addle",
        "smn.radiant_aegis",
        "vpr.feint",
        "war.bloodwhetting",
        "war.damnation",
        "war.holmgang",
        "war.nascent_flash",
        "war.rampart",
        "war.reprisal",
        "war.shake_it_off",
        "war.thrill_of_battle",
        "whm.aquaveil",
        "whm.divine_benison",
        "whm.divine_caress",
        "whm.liturgy_of_the_bell",
        "whm.plenary_indulgence",
        "whm.temperance",
    ];

    #[test]
    fn every_shipped_id_is_still_in_the_library() {
        for id in SHIPPED_IDS {
            assert!(get_mit_by_id(id).is_some(), "{id} was removed or renamed");
        }
    }

    #[test]
    fn the_library_has_145_entries() {
        assert_eq!(mit_library().len(), 145);
        let added = mit_library()
            .iter()
            .filter(|m| !SHIPPED_IDS.contains(&m.id.as_str()))
            .count();
        assert_eq!(added, 63);
    }
}
