//! The role tint applied to the player lane, the
//! roster cell and the active portion of a mit bar. Tanks/healers/DPS each get one
//! colour; the three DPS sub-roles (melee/ranged/caster) share a single tint.
//! Colours are `"#rrggbb"` strings.

use crate::domain::types::{derive_role, JobOrUnset, Role};

fn role_color(role: Role) -> &'static str {
    match role {
        Role::Tank => "#2D3A80",
        Role::Healer => "#346624",
        Role::Melee | Role::Ranged | Role::Caster => "#732828",
        Role::Unset => "#2a2a2a",
    }
}

/// The tint for a job.
pub fn job_color(job: JobOrUnset) -> &'static str {
    role_color(derive_role(job))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::Job;

    #[test]
    fn role_tints_match_the_table() {
        assert_eq!(job_color(Job::PLD.into()), "#2D3A80");
        assert_eq!(job_color(Job::WHM.into()), "#346624");
        assert_eq!(job_color(Job::MNK.into()), "#732828");
        assert_eq!(job_color(Job::BRD.into()), "#732828");
        assert_eq!(job_color(Job::BLM.into()), "#732828");
        assert_eq!(job_color(JobOrUnset::Unset), "#2a2a2a");
    }
}
