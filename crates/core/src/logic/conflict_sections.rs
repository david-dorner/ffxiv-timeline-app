//! The headings of the conflicts list: which section each kind of conflict sits in.

use crate::domain::conflicts::Conflict;

/// A section of the conflicts list, in the order the list shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ConflictSection {
    /// A target still has to be picked.
    NeedsTarget,
    /// Something the cast needs is not there: a consumed effect, a parent, a pool to
    /// copy or remove.
    MissingPrerequisite,
    /// Another effect of the same caster forbids the cast, or the card is not in hand.
    LockedOut,
    /// The job no longer matches the slot.
    OrphanMit,
    /// Flagged, but the cast still counts in the damage math.
    StillCounted,
}

impl ConflictSection {
    pub fn title(self) -> &'static str {
        match self {
            ConflictSection::NeedsTarget => "Needs target",
            ConflictSection::MissingPrerequisite => "Missing prerequisite",
            ConflictSection::LockedOut => "Locked out",
            ConflictSection::OrphanMit => "Orphan mit",
            ConflictSection::StillCounted => "Still counted",
        }
    }
}

/// The section `conflict` is listed under.
pub fn section_of(conflict: &Conflict) -> ConflictSection {
    match conflict {
        Conflict::UnsetTargetBossAbility { .. } | Conflict::UnsetTargetMitigation { .. } => {
            ConflictSection::NeedsTarget
        }
        Conflict::MissingConsumedMit { .. }
        | Conflict::OutsideParentWindow { .. }
        | Conflict::NothingToSpread { .. }
        | Conflict::NothingToRemove { .. } => ConflictSection::MissingPrerequisite,
        Conflict::LockedOut { .. } | Conflict::CardNotInHand { .. } => ConflictSection::LockedOut,
        Conflict::OrphanMit { .. } => ConflictSection::OrphanMit,
        Conflict::ResourceShort { .. } => ConflictSection::StillCounted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn each_kind() -> Vec<Conflict> {
        let id = || "m".to_string();
        let message = || "msg".to_string();
        vec![
            Conflict::OrphanMit {
                mit_instance_id: id(),
                message: message(),
            },
            Conflict::UnsetTargetBossAbility {
                boss_instance_id: id(),
                message: message(),
            },
            Conflict::UnsetTargetMitigation {
                mit_instance_id: id(),
                message: message(),
            },
            Conflict::MissingConsumedMit {
                mit_instance_id: id(),
                message: message(),
            },
            Conflict::LockedOut {
                mit_instance_id: id(),
                blocker_instance_id: "b".to_string(),
                message: message(),
            },
            Conflict::OutsideParentWindow {
                mit_instance_id: id(),
                message: message(),
            },
            Conflict::ResourceShort {
                mit_instance_id: id(),
                message: message(),
            },
            Conflict::NothingToSpread {
                mit_instance_id: id(),
                message: message(),
            },
            Conflict::NothingToRemove {
                mit_instance_id: id(),
                message: message(),
            },
            Conflict::CardNotInHand {
                mit_instance_id: id(),
                message: message(),
            },
        ]
    }

    #[test]
    fn every_kind_has_a_section_and_only_the_non_blocking_one_is_still_counted() {
        for c in each_kind() {
            assert_eq!(
                section_of(&c) == ConflictSection::StillCounted,
                !c.is_blocking(),
                "{}",
                c.kind()
            );
        }
    }

    #[test]
    fn kinds_land_in_their_sections() {
        let sections: Vec<&str> = each_kind().iter().map(|c| section_of(c).title()).collect();
        assert_eq!(
            sections,
            [
                "Orphan mit",
                "Needs target",
                "Needs target",
                "Missing prerequisite",
                "Locked out",
                "Missing prerequisite",
                "Still counted",
                "Missing prerequisite",
                "Missing prerequisite",
                "Locked out",
            ]
        );
    }

    #[test]
    fn sections_sort_in_display_order() {
        let mut all = [
            ConflictSection::StillCounted,
            ConflictSection::OrphanMit,
            ConflictSection::LockedOut,
            ConflictSection::MissingPrerequisite,
            ConflictSection::NeedsTarget,
        ];
        all.sort();
        let titles: Vec<&str> = all.iter().map(|s| s.title()).collect();
        assert_eq!(
            titles,
            [
                "Needs target",
                "Missing prerequisite",
                "Locked out",
                "Orphan mit",
                "Still counted"
            ]
        );
    }
}
