//! The canonical role grouping for any UI that
//! needs jobs arranged the way a player would expect (tanks first, casters last).
//! Consumed by the setup wizard, the job pickers and the per-job modals.

use crate::domain::types::Job;

/// One role group: its display heading and its jobs in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JobGroup {
    pub role: &'static str,
    pub jobs: &'static [Job],
}

pub const JOBS_BY_ROLE: [JobGroup; 5] = [
    JobGroup {
        role: "Tanks",
        jobs: &[Job::PLD, Job::WAR, Job::DRK, Job::GNB],
    },
    JobGroup {
        role: "Healers",
        jobs: &[Job::WHM, Job::SCH, Job::AST, Job::SGE],
    },
    JobGroup {
        role: "Melee DPS",
        jobs: &[Job::MNK, Job::DRG, Job::NIN, Job::SAM, Job::RPR, Job::VPR],
    },
    JobGroup {
        role: "Phys Ranged",
        jobs: &[Job::BRD, Job::MCH, Job::DNC],
    },
    JobGroup {
        role: "Casters",
        jobs: &[Job::BLM, Job::SMN, Job::RDM, Job::PCT],
    },
];

/// The job the per-job modals preselect (the first job of the first role group, else PLD).
pub const FIRST_JOB: Job = Job::PLD;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::ALL_JOBS;

    #[test]
    fn groups_cover_every_job_exactly_once_in_all_jobs_order() {
        let flat: Vec<Job> = JOBS_BY_ROLE
            .iter()
            .flat_map(|g| g.jobs.iter().copied())
            .collect();
        assert_eq!(flat, ALL_JOBS.to_vec());
        assert_eq!(JOBS_BY_ROLE[0].jobs[0], FIRST_JOB);
    }
}
