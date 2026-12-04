//! The bundled mitigation library (21 jobs). Static data -- never deserialized
//! from files and not user-editable; users only place **instances**.
//!
//! Each job file exposes `mits() -> Vec<MitigationType>`. The aggregated list is
//! validated once, lazily, by [`validate_library`]; an invalid bundled library
//! is a programmer error and panics on first access.

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::domain::types::{Job, MitigationType};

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
pub mod sam;
pub mod sch;
pub mod sge;
pub mod smn;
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

/// Load-time validation: every cross-reference must resolve to a real library
/// entry and numeric fields must be sane. Catches typos and the case where a
/// parent entry is removed without auditing its children. Returns the first
/// problem found.
pub fn validate_library(library: &[MitigationType]) -> Result<(), String> {
    let by_id = index_by_id(library);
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
            if mit.barrier.is_none() {
                return Err(format!(
                    "mit-library: {} barrier_bonus_per_dispelled_pct requires barrier",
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
mod tests {
    use super::*;
    use crate::domain::types::{Barrier, BarrierKind, ConditionalBonus, MitPerType, Tier};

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
        m.barrier = Some(Barrier {
            kind: BarrierKind::MaxHpPct,
            value: 15.0,
        });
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
}
