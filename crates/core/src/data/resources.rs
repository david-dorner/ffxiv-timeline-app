//! The bundled job gauges. Static data, handed to the evaluation by the caller
//! so the domain never imports it.
//!
//! Healers only: Scholar (Aetherflow, Faerie Gauge), Sage (Addersgall), White
//! Mage (Lilies, Blood Lily) and Astrologian (the four cards of a draw). Which
//! casts move which gauge is declared on the library entries.

use std::sync::LazyLock;

use crate::domain::types::{DrawKind, GaugeDisplay, GaugeTone, Job, ResourceDef, ResourceTimer};

/// The gauges of one job, in display order.
pub fn resources_for_job(job: Job) -> &'static [ResourceDef] {
    match job {
        Job::SCH => &SCHOLAR,
        Job::SGE => &SAGE,
        Job::WHM => &WHITE_MAGE,
        Job::AST => &ASTROLOGIAN,
        _ => &[],
    }
}

fn gauge(
    id: &str,
    job: Job,
    name: &str,
    max: u32,
    start: u32,
    display: GaugeDisplay,
    icon: &str,
) -> ResourceDef {
    ResourceDef {
        id: id.into(),
        job,
        name: name.into(),
        max,
        start,
        start_alt: None,
        timer: None,
        display,
        required: false,
        tone: GaugeTone::Default,
        icon: icon.into(),
        card_draw: None,
    }
}

/// A card: held (1) or not (0), drawn together with the other cards of its group.
/// A cast of a card that is not held does not happen.
fn card(id: &str, name: &str, letter: &str, drawn_by: DrawKind, icon: &str) -> ResourceDef {
    ResourceDef {
        start_alt: (drawn_by == DrawKind::Astral).then_some(1),
        required: true,
        card_draw: Some(drawn_by),
        ..gauge(
            id,
            Job::AST,
            name,
            1,
            0,
            GaugeDisplay::Flag {
                group: CARD_GROUP.into(),
                letter: letter.into(),
            },
            icon,
        )
    }
}

/// The sub-lane the four cards share.
pub const CARD_GROUP: &str = "ast.cards";

/// No stacks at the pull: the action is combat-only and nothing says the gauge starts filled.
static SCHOLAR: LazyLock<Vec<ResourceDef>> = LazyLock::new(|| {
    vec![
        gauge(
            "sch.aetherflow",
            Job::SCH,
            "Aetherflow",
            3,
            0,
            GaugeDisplay::Pips,
            "aetherflow_action",
        ),
        gauge(
            "sch.faerie_gauge",
            Job::SCH,
            "Faerie Gauge",
            100,
            0,
            GaugeDisplay::Number,
            "fey_union",
        ),
    ]
});

/// Starts full and also charges outside combat, one stack every 20 s while below 3.
static SAGE: LazyLock<Vec<ResourceDef>> = LazyLock::new(|| {
    vec![ResourceDef {
        timer: Some(ResourceTimer {
            every_seconds: 20.0,
            amount: 1,
            from_pull_only: false,
        }),
        ..gauge(
            "sge.addersgall",
            Job::SGE,
            "Addersgall",
            3,
            3,
            GaugeDisplay::Pips,
            "rhizomata",
        )
    }]
});

/// Both gauges start full: three Lilies and the Blood Lily in bloom. Lilies are
/// earned in combat only, so time before the pull does not count.
static WHITE_MAGE: LazyLock<Vec<ResourceDef>> = LazyLock::new(|| {
    vec![
        ResourceDef {
            timer: Some(ResourceTimer {
                every_seconds: 20.0,
                amount: 1,
                from_pull_only: true,
            }),
            ..gauge(
                "whm.lily",
                Job::WHM,
                "Lily",
                3,
                3,
                GaugeDisplay::Pips,
                "afflatus_solace",
            )
        },
        ResourceDef {
            tone: GaugeTone::Blood,
            ..gauge(
                "whm.blood_lily",
                Job::WHM,
                "Blood Lily",
                3,
                3,
                GaugeDisplay::Pips,
                "afflatus_misery",
            )
        },
    ]
});

/// No cards before the first draw; with an Umbral first draw the Astral cards
/// (the Arrow and the Spire) are already held at the start.
static ASTROLOGIAN: LazyLock<Vec<ResourceDef>> = LazyLock::new(|| {
    vec![
        card(
            "ast.card_arrow",
            "The Arrow",
            "A",
            DrawKind::Astral,
            "the_arrow",
        ),
        card(
            "ast.card_spire",
            "The Spire",
            "S",
            DrawKind::Astral,
            "the_spire",
        ),
        card(
            "ast.card_bole",
            "The Bole",
            "B",
            DrawKind::Umbral,
            "the_bole",
        ),
        card(
            "ast.card_ewer",
            "The Ewer",
            "E",
            DrawKind::Umbral,
            "the_ewer",
        ),
    ]
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_four_healers_have_gauges() {
        for job in Job::ALL {
            let healer = matches!(job, Job::SCH | Job::SGE | Job::WHM | Job::AST);
            assert_eq!(!resources_for_job(*job).is_empty(), healer, "{job:?}");
            for r in resources_for_job(*job) {
                assert_eq!(r.job, *job, "{}", r.id);
            }
        }
    }

    fn only(job: Job, id: &str) -> &'static ResourceDef {
        resources_for_job(job)
            .iter()
            .find(|r| r.id == id)
            .unwrap_or_else(|| panic!("{id} is missing"))
    }

    #[test]
    fn scholar_gauges_start_empty_and_have_no_timer() {
        let af = only(Job::SCH, "sch.aetherflow");
        assert_eq!((af.max, af.start, af.start_alt), (3, 0, None));
        assert!(af.timer.is_none());
        assert_eq!(af.display, GaugeDisplay::Pips);
        let faerie = only(Job::SCH, "sch.faerie_gauge");
        assert_eq!((faerie.max, faerie.start), (100, 0));
        assert!(faerie.timer.is_none());
        assert_eq!(faerie.display, GaugeDisplay::Number);
    }

    #[test]
    fn addersgall_starts_full_and_recharges_before_the_pull() {
        let a = only(Job::SGE, "sge.addersgall");
        assert_eq!((a.max, a.start), (3, 3));
        assert_eq!(
            a.timer,
            Some(ResourceTimer {
                every_seconds: 20.0,
                amount: 1,
                from_pull_only: false
            })
        );
    }

    #[test]
    fn lilies_start_full_and_count_only_time_after_the_pull() {
        let lily = only(Job::WHM, "whm.lily");
        assert_eq!((lily.max, lily.start), (3, 3));
        assert_eq!(
            lily.timer,
            Some(ResourceTimer {
                every_seconds: 20.0,
                amount: 1,
                from_pull_only: true
            })
        );
        let blood = only(Job::WHM, "whm.blood_lily");
        assert_eq!((blood.max, blood.start), (3, 3));
        assert!(blood.timer.is_none());
    }

    #[test]
    fn the_four_cards_share_one_group_and_start_empty() {
        let cards = resources_for_job(Job::AST);
        let flags: Vec<(&str, Option<u32>, String, String)> = cards
            .iter()
            .map(|c| {
                assert_eq!((c.max, c.start), (1, 0), "{}", c.id);
                assert!(c.timer.is_none(), "{}", c.id);
                let GaugeDisplay::Flag { group, letter } = &c.display else {
                    panic!("{} is not a flag", c.id);
                };
                (c.id.as_str(), c.start_alt, group.clone(), letter.clone())
            })
            .collect();
        assert_eq!(
            flags,
            [
                (
                    "ast.card_arrow",
                    Some(1),
                    "ast.cards".to_string(),
                    "A".to_string()
                ),
                (
                    "ast.card_spire",
                    Some(1),
                    "ast.cards".to_string(),
                    "S".to_string()
                ),
                (
                    "ast.card_bole",
                    None,
                    "ast.cards".to_string(),
                    "B".to_string()
                ),
                (
                    "ast.card_ewer",
                    None,
                    "ast.cards".to_string(),
                    "E".to_string()
                ),
            ]
        );
    }
}
