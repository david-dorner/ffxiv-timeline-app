//! Shared fixtures for the unit tests (compiled only under `cfg(test)`).

use super::types::{Job, JobOrUnset, PlayerSlot, Roster};

/// Roster with ids `s0..s7` and the given jobs.
pub fn roster_of(jobs: [JobOrUnset; 8]) -> Roster {
    let mut i = 0;
    jobs.map(|job| {
        let slot = PlayerSlot::new(format!("s{i}"), job);
        i += 1;
        slot
    })
}

/// The roster most tests use: two tanks (s0 DRK, s1 WAR) so Tank Mastery is
/// exercised, plus SCH, WHM, MNK, DRG, BLM, RDM.
pub fn standard_roster() -> Roster {
    roster_of([
        Job::DRK.into(),
        Job::WAR.into(),
        Job::SCH.into(),
        Job::WHM.into(),
        Job::MNK.into(),
        Job::DRG.into(),
        Job::BLM.into(),
        Job::RDM.into(),
    ])
}

/// Copy of `roster` with slot `idx` replaced by `{ id: "s{idx}", job }`.
pub fn with_slot_job(roster: &Roster, idx: usize, job: JobOrUnset) -> Roster {
    let mut next = roster.clone();
    next[idx] = PlayerSlot::new(format!("s{idx}"), job);
    next
}

/// A lookup closure resolving ids against a fixed list of types. A macro (not a
/// fn returning `impl Fn`) because `MitTypeLookup` is invariant in its lifetime:
/// an opaque return type would pin the borrow of `types` to the closure's own
/// scope, while a concrete closure type stays covariant in what it captures.
macro_rules! lookup_in {
    ($types:expr) => {{
        let types: &[$crate::domain::types::MitigationType] = $types;
        move |id: &str| types.iter().find(|t| t.id == id)
    }};
}
pub(crate) use lookup_in;
