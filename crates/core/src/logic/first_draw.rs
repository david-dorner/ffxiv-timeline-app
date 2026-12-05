//! The first draw of an Astrologian slot: which pair of cards its first Draw
//! gives, the texts of the choice, and which pair a Draw at a given second gives.
//! The choice itself is saved on the slot (`PlayerSlot.first_draw`); the kind of a
//! later Draw is worked out from it and from the Draws before.

use std::collections::HashSet;

use crate::domain::cast_resolution::CastResolution;
use crate::domain::damage::MitTypeLookup;
use crate::domain::types::{
    DrawKind, FirstDraw, FormRule, Job, JobOrUnset, MitigationInstance, PlayerSlot,
};

/// Whether the slot gets the First draw choice: only an Astrologian draws cards.
pub fn shows_first_draw(slot: &PlayerSlot) -> bool {
    slot.job == JobOrUnset::Job(Job::AST)
}

/// The First draw choice's caption.
pub const FIRST_DRAW_CAPTION: &str = "First draw";

/// The First draw choice's label / `title` (`First draw for slot 5`).
pub fn first_draw_label(slot_index: usize) -> String {
    format!("{FIRST_DRAW_CAPTION} for slot {}", slot_index + 1)
}

/// One option of the First draw choice: the value it stores, its text and its hint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirstDrawOption {
    pub value: Option<FirstDraw>,
    pub text: &'static str,
    pub hint: &'static str,
}

/// The two options, default first. Astral first holds no cards before the first
/// Draw; Umbral first holds The Arrow and The Spire from the start, which is how a
/// pull begins in the game.
pub const FIRST_DRAW_OPTIONS: [FirstDrawOption; 2] = [
    FirstDrawOption {
        value: None,
        text: "Astral",
        hint: "Astral first: the first Draw gives The Arrow and The Spire; nothing in hand at the pull",
    },
    FirstDrawOption {
        value: Some(FirstDraw::Umbral),
        text: "Umbral",
        hint: "Umbral first: you pull holding The Arrow and The Spire, as in the game; the first Draw gives The Bole and The Ewer",
    },
];

/// The kind a new Draw of `slot` at `t` would be: the first draw, turned over once
/// for every Draw of the slot before `t` that is not blocked. A Draw is a cast whose
/// type alternates between two forms.
pub fn draw_kind_at(
    mits: &[MitigationInstance],
    lookup_mit_type: MitTypeLookup<'_>,
    resolution: &CastResolution,
    blocked: &HashSet<String>,
    slot: &PlayerSlot,
    t: f64,
) -> DrawKind {
    let draws = mits
        .iter()
        .filter(|m| m.player_slot_id == slot.id && m.effect_time < t)
        .filter(|m| !blocked.contains(&m.id) && !resolution.is_blocked(&m.id))
        .filter(|m| {
            lookup_mit_type(&m.type_id)
                .is_some_and(|ty| ty.forms.iter().any(|f| f.when == FormRule::Alternate))
        })
        .count();
    let first = DrawKind::of(slot.first_draw);
    if draws % 2 == 0 {
        first
    } else {
        first.other()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::mit_library::get_mit_by_id;
    use crate::domain::cast_resolution::resolve_casts;
    use crate::domain::test_support::{lookup_in, standard_roster, with_slot_job};

    fn slot(job: JobOrUnset) -> PlayerSlot {
        PlayerSlot::new("s", job)
    }

    #[test]
    fn only_an_astrologian_shows_the_first_draw_choice() {
        assert!(shows_first_draw(&slot(JobOrUnset::Job(Job::AST))));
        for other in [
            JobOrUnset::Unset,
            JobOrUnset::Job(Job::WHM),
            JobOrUnset::Job(Job::SCH),
        ] {
            assert!(!shows_first_draw(&slot(other)));
        }
    }

    #[test]
    fn first_draw_texts_and_values() {
        assert_eq!(first_draw_label(4), "First draw for slot 5");
        let [astral, umbral] = FIRST_DRAW_OPTIONS;
        assert_eq!((astral.text, astral.value), ("Astral", None));
        assert_eq!(
            (umbral.text, umbral.value),
            ("Umbral", Some(FirstDraw::Umbral))
        );
        assert_eq!(
            astral.hint,
            "Astral first: the first Draw gives The Arrow and The Spire; nothing in hand at the pull"
        );
        assert_eq!(
            umbral.hint,
            "Umbral first: you pull holding The Arrow and The Spire, as in the game; the first Draw gives The Bole and The Ewer"
        );
    }

    fn draw(id: &str, at: f64) -> MitigationInstance {
        MitigationInstance {
            id: id.into(),
            type_id: "ast.draw".into(),
            player_slot_id: "s3".into(),
            effect_time: at,
            ..Default::default()
        }
    }

    fn kind_at(
        first: Option<FirstDraw>,
        mits: &[MitigationInstance],
        blocked: &[&str],
        t: f64,
    ) -> DrawKind {
        let mut roster = with_slot_job(&standard_roster(), 3, Job::AST.into());
        roster[3].first_draw = first;
        let types = vec![get_mit_by_id("ast.draw").expect("library").clone()];
        let lookup = lookup_in!(&types);
        let blocked: HashSet<String> = blocked.iter().map(|s| s.to_string()).collect();
        let resolution = resolve_casts(mits, &lookup, &roster, &blocked);
        draw_kind_at(mits, &lookup, &resolution, &blocked, &roster[3], t)
    }

    #[test]
    fn c7_a_draw_turns_over_once_per_draw_before_it() {
        let mits = [draw("d1", 0.0), draw("d2", 55.0)];
        assert_eq!(kind_at(None, &mits, &[], -1.0), DrawKind::Astral);
        assert_eq!(kind_at(None, &mits, &[], 10.0), DrawKind::Umbral);
        assert_eq!(kind_at(None, &mits, &[], 60.0), DrawKind::Astral);
    }

    #[test]
    fn the_umbral_first_draw_starts_the_other_way_round() {
        let mits = [draw("d1", 0.0)];
        assert_eq!(
            kind_at(Some(FirstDraw::Umbral), &mits, &[], -1.0),
            DrawKind::Umbral
        );
        assert_eq!(
            kind_at(Some(FirstDraw::Umbral), &mits, &[], 10.0),
            DrawKind::Astral
        );
    }

    #[test]
    fn a_blocked_draw_does_not_turn_the_hand_over() {
        let mits = [draw("d1", 0.0), draw("d2", 55.0)];
        assert_eq!(kind_at(None, &mits, &["d1"], 60.0), DrawKind::Umbral);
    }
}
