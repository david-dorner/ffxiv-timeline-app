//! Roster-building rules of the setup wizard (the selected set and the 8-slot preview
//! roster), as pure functions over `[JobOrUnset; 8]` and an ordered list of selected jobs.

use crate::domain::types::{Job, JobOrUnset};

/// Number of roster slots.
pub const ROSTER_SIZE: usize = 8;

/// A preview roster: 8 slots, filled slots first.
pub type PreviewRoster = [JobOrUnset; ROSTER_SIZE];

pub fn empty_roster() -> PreviewRoster {
    [JobOrUnset::Unset; ROSTER_SIZE]
}

/// Number of filled slots.
pub fn filled_count(roster: &PreviewRoster) -> usize {
    roster
        .iter()
        .filter(|j| !matches!(j, JobOrUnset::Unset))
        .count()
}

/// Open slots: `ROSTER_SIZE` minus the filled count.
pub fn remaining(roster: &PreviewRoster) -> usize {
    ROSTER_SIZE - filled_count(roster)
}

/// Toggle: removes `job` when selected; otherwise appends it unless the
/// selection already fills every open roster slot. Click order is slot order.
pub fn toggle_selected(selected: &mut Vec<Job>, job: Job, remaining: usize) {
    if let Some(pos) = selected.iter().position(|j| *j == job) {
        selected.remove(pos);
    } else if selected.len() < remaining {
        selected.push(job);
    }
}

/// Add to roster: writes the selected jobs, in click order, into the first unset slots.
/// The caller clears the selection afterwards.
pub fn add_to_roster(roster: &mut PreviewRoster, selected: &[Job]) {
    let mut write = 0;
    for job in selected {
        while write < ROSTER_SIZE && !matches!(roster[write], JobOrUnset::Unset) {
            write += 1;
        }
        if write >= ROSTER_SIZE {
            break;
        }
        roster[write] = JobOrUnset::Job(*job);
        write += 1;
    }
}

/// Remove from roster: drops slot `slot_idx` and compacts the filled slots toward the
/// front so `unset` always trails.
pub fn remove_from_roster(roster: &mut PreviewRoster, slot_idx: usize) {
    let mut jobs: Vec<JobOrUnset> = roster
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != slot_idx)
        .map(|(_, j)| *j)
        .collect();
    jobs.push(JobOrUnset::Unset);
    for (slot, job) in roster.iter_mut().zip(jobs) {
        *slot = job;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(j: Job) -> JobOrUnset {
        JobOrUnset::Job(j)
    }

    #[test]
    fn toggle_adds_in_click_order_and_caps_at_remaining() {
        let mut sel = Vec::new();
        toggle_selected(&mut sel, Job::WAR, 2);
        toggle_selected(&mut sel, Job::PLD, 2);
        toggle_selected(&mut sel, Job::WHM, 2);
        assert_eq!(sel, vec![Job::WAR, Job::PLD]);
        toggle_selected(&mut sel, Job::WAR, 2);
        assert_eq!(sel, vec![Job::PLD]);
        toggle_selected(&mut sel, Job::WHM, 2);
        assert_eq!(sel, vec![Job::PLD, Job::WHM]);
    }

    #[test]
    fn add_fills_the_first_unset_slots_in_selection_order() {
        let mut r = empty_roster();
        add_to_roster(&mut r, &[Job::WAR, Job::PLD]);
        assert_eq!(&r[..3], &[job(Job::WAR), job(Job::PLD), JobOrUnset::Unset]);
        add_to_roster(&mut r, &[Job::WHM]);
        assert_eq!(r[2], job(Job::WHM));
        assert_eq!(filled_count(&r), 3);
        assert_eq!(remaining(&r), 5);
    }

    #[test]
    fn add_skips_filled_slots_and_stops_when_full() {
        let mut r = empty_roster();
        r[0] = job(Job::PLD);
        r[2] = job(Job::WHM);
        add_to_roster(&mut r, &[Job::WAR, Job::DRK]);
        assert_eq!(r[1], job(Job::WAR));
        assert_eq!(r[3], job(Job::DRK));
        let mut full = [job(Job::PLD); ROSTER_SIZE];
        add_to_roster(&mut full, &[Job::WAR]);
        assert!(full.iter().all(|j| *j == job(Job::PLD)));
    }

    #[test]
    fn remove_compacts_toward_the_front() {
        let mut r = empty_roster();
        add_to_roster(&mut r, &[Job::PLD, Job::WAR, Job::WHM]);
        remove_from_roster(&mut r, 0);
        assert_eq!(&r[..3], &[job(Job::WAR), job(Job::WHM), JobOrUnset::Unset]);
        remove_from_roster(&mut r, 1);
        assert_eq!(&r[..2], &[job(Job::WAR), JobOrUnset::Unset]);
    }
}
