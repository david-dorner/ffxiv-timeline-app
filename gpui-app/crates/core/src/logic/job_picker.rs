//! Pure rules of the job picker: header and confirmation texts, what a tile or
//! Clear click does (close / ask first / commit), and the typed-name flush guard. The
//! popover view lives in the app crate.

use crate::domain::types::{Job, JobOrUnset};

/// The change waiting for the "drop mitigations" confirmation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingChange {
    Swap(Job),
    Clear,
}

impl PendingChange {
    /// The job the slot gets when confirmed.
    pub fn target(self) -> JobOrUnset {
        match self {
            PendingChange::Swap(job) => JobOrUnset::Job(job),
            PendingChange::Clear => JobOrUnset::Unset,
        }
    }
}

/// What a click in the picker leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickAction {
    /// Nothing happens (Clear on an unset slot).
    Nothing,
    /// Dismiss the picker (the current job's tile).
    Close,
    /// Show the confirmation first.
    Confirm(PendingChange),
    /// Flush the name, then pick the job.
    Commit(JobOrUnset),
}

/// A click on a job tile.
pub fn pick_job(current: JobOrUnset, mit_count: usize, job: Job) -> PickAction {
    if current == JobOrUnset::Job(job) {
        PickAction::Close
    } else if mit_count > 0 {
        PickAction::Confirm(PendingChange::Swap(job))
    } else {
        PickAction::Commit(JobOrUnset::Job(job))
    }
}

/// A click on Clear.
pub fn clear_slot(current: JobOrUnset, mit_count: usize) -> PickAction {
    if current == JobOrUnset::Unset {
        PickAction::Nothing
    } else if mit_count > 0 {
        PickAction::Confirm(PendingChange::Clear)
    } else {
        PickAction::Commit(JobOrUnset::Unset)
    }
}

/// The header text: `Pick a job` for an unset slot, `Swap job` otherwise.
pub fn header_text(current: JobOrUnset) -> &'static str {
    if current == JobOrUnset::Unset {
        "Pick a job"
    } else {
        "Swap job"
    }
}

/// The header line: `Swap job · slot 3`.
pub fn header_line(current: JobOrUnset, slot_index: usize) -> String {
    format!("{} · slot {}", header_text(current), slot_index + 1)
}

/// The confirmation sentence:
/// `Swap to WAR will drop 2 mitigations placed for PLD. Continue?`.
pub fn confirm_text(pending: PendingChange, mit_count: usize, current: JobOrUnset) -> String {
    let action = match pending {
        PendingChange::Swap(job) => format!("Swap to {}", job.as_str()),
        PendingChange::Clear => "Clear slot".to_string(),
    };
    let plural = if mit_count == 1 { "" } else { "s" };
    format!(
        "{action} will drop {mit_count} mitigation{plural} placed for {}. Continue?",
        current.as_str()
    )
}

/// The confirm button: `Drop and swap` / `Drop and clear`.
pub fn confirm_ok_label(pending: PendingChange) -> &'static str {
    match pending {
        PendingChange::Swap(_) => "Drop and swap",
        PendingChange::Clear => "Drop and clear",
    }
}

/// The typed name is handed to the rename callback at
/// most once per distinct value, from every dismissal path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NameFlush {
    latest: String,
    committed: String,
}

impl NameFlush {
    /// Seeded with the slot's current label (empty when it falls back to the job code).
    pub fn new(current_name: Option<&str>) -> NameFlush {
        let seed = current_name.unwrap_or("").to_string();
        NameFlush {
            latest: seed.clone(),
            committed: seed,
        }
    }

    /// Remember the typed value.
    pub fn typed(&mut self, value: &str) {
        self.latest = value.to_string();
    }

    /// Flush: `Some(value)` when it differs from the last committed value.
    pub fn flush(&mut self) -> Option<String> {
        if self.latest == self.committed {
            return None;
        }
        self.committed = self.latest.clone();
        Some(self.latest.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLD: JobOrUnset = JobOrUnset::Job(Job::PLD);

    #[test]
    fn picking_the_current_job_closes() {
        assert_eq!(pick_job(PLD, 3, Job::PLD), PickAction::Close);
    }

    #[test]
    fn a_swap_with_mitigations_asks_first() {
        assert_eq!(
            pick_job(PLD, 2, Job::WAR),
            PickAction::Confirm(PendingChange::Swap(Job::WAR))
        );
        assert_eq!(
            pick_job(JobOrUnset::Unset, 1, Job::WAR),
            PickAction::Confirm(PendingChange::Swap(Job::WAR))
        );
    }

    #[test]
    fn a_swap_without_mitigations_commits() {
        assert_eq!(
            pick_job(PLD, 0, Job::WAR),
            PickAction::Commit(JobOrUnset::Job(Job::WAR))
        );
    }

    #[test]
    fn clear_rules() {
        assert_eq!(clear_slot(JobOrUnset::Unset, 5), PickAction::Nothing);
        assert_eq!(
            clear_slot(PLD, 1),
            PickAction::Confirm(PendingChange::Clear)
        );
        assert_eq!(clear_slot(PLD, 0), PickAction::Commit(JobOrUnset::Unset));
    }

    #[test]
    fn pending_target() {
        assert_eq!(
            PendingChange::Swap(Job::WAR).target(),
            JobOrUnset::Job(Job::WAR)
        );
        assert_eq!(PendingChange::Clear.target(), JobOrUnset::Unset);
    }

    #[test]
    fn header_texts() {
        assert_eq!(header_line(JobOrUnset::Unset, 0), "Pick a job · slot 1");
        assert_eq!(header_line(PLD, 4), "Swap job · slot 5");
    }

    #[test]
    fn confirm_sentences() {
        assert_eq!(
            confirm_text(PendingChange::Swap(Job::WAR), 1, PLD),
            "Swap to WAR will drop 1 mitigation placed for PLD. Continue?"
        );
        assert_eq!(
            confirm_text(PendingChange::Clear, 3, PLD),
            "Clear slot will drop 3 mitigations placed for PLD. Continue?"
        );
        assert_eq!(
            confirm_ok_label(PendingChange::Swap(Job::WAR)),
            "Drop and swap"
        );
        assert_eq!(confirm_ok_label(PendingChange::Clear), "Drop and clear");
    }

    #[test]
    fn the_name_is_flushed_once_per_distinct_value() {
        let mut n = NameFlush::new(Some("Tank"));
        assert_eq!(n.flush(), None);
        n.typed("Tank 2");
        assert_eq!(n.flush(), Some("Tank 2".to_string()));
        assert_eq!(n.flush(), None);
        n.typed("");
        assert_eq!(n.flush(), Some(String::new()));
        assert_eq!(n.flush(), None);
    }

    #[test]
    fn an_unchanged_seed_never_flushes() {
        let mut n = NameFlush::new(None);
        n.typed("");
        assert_eq!(n.flush(), None);
    }
}
