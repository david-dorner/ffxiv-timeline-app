//! Expected data of the healer entries.

use super::*;

const CRIT_NOTE_SCH: &str =
    "Natural critical hits are not modeled; only a forced or marked critical heal counts.";
const CRIT_NOTE_SGE: &str =
    "Natural critical hits are not modeled; only a marked critical heal counts.";

fn gcd_shield(id: &str, name: &str, affects: MitAffects, potency: f64, note: &'static str) -> Row {
    Row {
        gcd: true,
        barrier: B::Potency(potency),
        note: Some(note),
        ..row(id, name, affects, 2.5, 30.0)
    }
}

/// A hidden planner marker that carries its own note.
fn noted_marker(id: &str, name: &str, cooldown: f64, note: &'static str) -> Row {
    Row {
        note: Some(note),
        ..marker(id, name, cooldown, 0.0, 1)
    }
}

/// A visible utility entry with no effect of its own on any number.
fn utility(id: &str, name: &str, affects: MitAffects, cooldown: f64, duration: f64) -> Row {
    Row {
        mechanic: Mechanic::Utility,
        ..row(id, name, affects, cooldown, duration)
    }
}

// The rows are added one by one so each reads as its own entry.
#[allow(clippy::vec_init_then_push)]
pub(super) fn expected_rows() -> Vec<Row> {
    use HealDirection::{Given, Received};
    use MitAffects::{None_, Party, Self_, TargetOrSelf};
    let mut rows: Vec<Row> = Vec::new();

    // WHM.
    rows.push(Row {
        gcd: true,
        note: Some("Heal only. 800 potency."),
        ..utility("whm.afflatus_solace", "Afflatus Solace", None_, 2.5, 0.0)
    });
    rows.push(Row {
        gcd: true,
        note: Some("Heal only. 400 potency."),
        ..utility("whm.afflatus_rapture", "Afflatus Rapture", None_, 2.5, 0.0)
    });
    rows.push(Row {
        heal: Some((Given, 20.0, true)),
        percent: all(10.0),
        ..row("whm.temperance", "Temperance", Party, 120.0, 20.0)
    });
    rows.push(Row {
        barrier: B::Potency(400.0),
        gated_by: Some("whm.temperance"),
        zone: Some(30.0),
        ..row("whm.divine_caress", "Divine Caress", Party, 120.0, 10.0)
    });
    rows.push(Row {
        note: Some(
            "Each hit that takes HP from the White Mage heals 400 potency; the stacks left when it ends or runs out heal 200 potency each. The healing is not modeled.",
        ),
        ..utility("whm.liturgy_of_the_bell", "Liturgy of the Bell", None_, 180.0, 20.0)
    });
    rows.push(Row {
        barrier: B::Potency(500.0),
        charges: 2,
        ..row(
            "whm.divine_benison",
            "Divine Benison",
            TargetOrSelf,
            30.0,
            15.0,
        )
    });
    rows.push(Row {
        heal: Some((Received, 10.0, false)),
        ..row("whm.asylum", "Asylum", Party, 90.0, 24.0)
    });
    rows.push(Row {
        gcd: true,
        note: Some("An attack; it is here for its Blood Lily cost."),
        ..utility("whm.afflatus_misery", "Afflatus Misery", None_, 2.5, 0.0)
    });
    rows.push(marker("whm.tetragrammaton", "Tetragrammaton", 60.0, 0.0, 2));
    rows.push(marker("whm.assize", "Assize", 40.0, 0.0, 1));
    rows.push(marker("whm.benediction", "Benediction", 180.0, 0.0, 1));

    // SCH.
    rows.push(gcd_shield(
        "sch.adloquium",
        "Adloquium",
        TargetOrSelf,
        540.0,
        CRIT_NOTE_SCH,
    ));
    rows.push(gcd_shield(
        "sch.concitation",
        "Concitation",
        Party,
        360.0,
        CRIT_NOTE_SCH,
    ));
    rows.push(Row {
        percent: all(10.0),
        ..row("sch.sacred_soil", "Sacred Soil", Party, 30.0, 15.0)
    });
    rows.push(Row {
        heal: Some((Received, 10.0, true)),
        percent: MitPerType {
            magical: Some(5.0),
            ..MitPerType::NONE
        },
        ..row(
            "sch.fey_illumination",
            "Fey Illumination",
            Party,
            120.0,
            20.0,
        )
    });
    rows.push(Row {
        heal: Some((Received, 10.0, false)),
        ..row("sch.protraction", "Protraction", TargetOrSelf, 60.0, 10.0)
    });
    rows.push(Row {
        note: Some("Heals 800 potency; the healing is not modeled."),
        ..utility("sch.excogitation", "Excogitation", TargetOrSelf, 45.0, 45.0)
    });
    rows.push(utility("sch.recitation", "Recitation", Self_, 60.0, 15.0));
    rows.push(Row {
        note: Some("Casting Seraphism does not reset a running Emergency Tactics recast."),
        ..utility(
            "sch.emergency_tactics",
            "Emergency Tactics",
            Self_,
            15.0,
            15.0,
        )
    });
    rows.push(utility(
        "sch.deployment_tactics",
        "Deployment Tactics",
        TargetOrSelf,
        90.0,
        0.0,
    ));
    rows.push(Row {
        heal: Some((Given, 20.0, true)),
        ..row("sch.dissipation", "Dissipation", Self_, 180.0, 30.0)
    });
    rows.push(utility("sch.seraphism", "Seraphism", None_, 180.0, 20.0));
    rows.push(utility(
        "sch.summon_seraph",
        "Summon Seraph",
        Party,
        120.0,
        22.0,
    ));
    rows.push(Row {
        barrier: B::Potency(162.5),
        charges: 2,
        gated_by: Some("sch.summon_seraph"),
        zone: Some(22.0),
        note: Some("162.5 is the fairy's 250 potency times the 0.65 pet factor."),
        ..row("sch.consolation", "Consolation", Party, 120.0, 30.0)
    });
    rows.push(utility(
        "sch.aetherflow_action",
        "Aetherflow",
        None_,
        60.0,
        0.0,
    ));
    rows.push(Row {
        note: Some("Heal only. 300 potency every 3 s while the Faerie Gauge drains by 10."),
        ..utility("sch.fey_union", "Fey Union", None_, 3.0, 0.0)
    });
    rows.push(marker("sch.indomitability", "Indomitability", 30.0, 0.0, 1));
    rows.push(marker(
        "sch.whispering_dawn",
        "Whispering Dawn",
        60.0,
        21.0,
        1,
    ));
    rows.push(marker("sch.fey_blessing", "Fey Blessing", 60.0, 0.0, 1));
    rows.push(noted_marker(
        "sch.lustrate",
        "Lustrate",
        1.0,
        "Heal only. 600 potency.",
    ));
    rows.push(noted_marker(
        "sch.energy_drain",
        "Energy Drain",
        1.0,
        "An attack; it is here for its Aetherflow cost and Faerie Gauge gain.",
    ));

    // AST.
    rows.push(Row {
        gcd: true,
        ..row(
            "ast.aspected_benefic",
            "Aspected Benefic",
            TargetOrSelf,
            2.5,
            30.0,
        )
    });
    rows.push(Row {
        gcd: true,
        ..row(
            "ast.helios_conjunction",
            "Helios Conjunction",
            Party,
            2.5,
            30.0,
        )
    });
    rows.push(Row {
        heal: Some((Given, 20.0, true)),
        ..row("ast.neutral_sect", "Neutral Sect", Party, 120.0, 20.0)
    });
    rows.push(Row {
        barrier: B::Potency(400.0),
        charges: 2,
        ..row(
            "ast.celestial_intersection",
            "Celestial Intersection",
            TargetOrSelf,
            30.0,
            30.0,
        )
    });
    rows.push(Row {
        percent: all(10.0),
        ..row("ast.the_bole", "The Bole", TargetOrSelf, 1.0, 15.0)
    });
    rows.push(Row {
        barrier: B::Potency(400.0),
        ..row("ast.the_spire", "The Spire", TargetOrSelf, 1.0, 30.0)
    });
    rows.push(Row {
        heal: Some((Received, 10.0, false)),
        ..row("ast.the_arrow", "The Arrow", TargetOrSelf, 1.0, 15.0)
    });
    rows.push(Row {
        note: Some("Regen of 200 potency; the healing is not modeled."),
        ..utility("ast.the_ewer", "The Ewer", TargetOrSelf, 1.0, 15.0)
    });
    rows.push(Row {
        note: Some(
            "Heals 200 potency when it ends or is read, 400 as Horoscope Helios; the healing is not modeled.",
        ),
        ..utility("ast.horoscope", "Horoscope", None_, 60.0, 10.0)
    });
    rows.push(Row {
        note: Some(
            "The detonation heals 540 potency before 10 s and 720 after; the healing is not modeled.",
        ),
        ..utility("ast.earthly_star", "Earthly Star", None_, 60.0, 20.0)
    });
    rows.push(utility("ast.draw", "Draw", None_, 55.0, 0.0));
    rows.push(marker(
        "ast.essential_dignity",
        "Essential Dignity",
        40.0,
        0.0,
        3,
    ));
    rows.push(marker(
        "ast.celestial_opposition",
        "Celestial Opposition",
        60.0,
        15.0,
        1,
    ));
    rows.push(Row {
        gcd: true,
        ..noted_marker(
            "ast.helios",
            "Helios",
            2.5,
            "Heal only. 400 potency. Here it extends a running Horoscope.",
        )
    });

    // SGE.
    rows.push(gcd_shield(
        "sge.eukrasian_diagnosis",
        "Eukrasian Diagnosis",
        TargetOrSelf,
        540.0,
        CRIT_NOTE_SGE,
    ));
    rows.push(gcd_shield(
        "sge.eukrasian_prognosis_ii",
        "Eukrasian Prognosis II",
        Party,
        360.0,
        CRIT_NOTE_SGE,
    ));
    rows.push(Row {
        group: Some("kerachole"),
        percent: all(10.0),
        ..row("sge.kerachole", "Kerachole", Party, 30.0, 15.0)
    });
    rows.push(Row {
        barrier: B::LastingPotency(300.0, 30.0),
        percent: all(10.0),
        ..row("sge.holos", "Holos", Party, 120.0, 20.0)
    });
    rows.push(Row {
        barrier: B::LastingPotency(200.0, 15.0),
        note: Some(
            "Each unused stack heals 100 potency when the effect ends; that healing is not modeled.",
        ),
        ..row("sge.panhaima", "Panhaima", Party, 120.0, 15.0)
    });
    rows.push(Row {
        group: Some("kerachole"),
        percent: all(10.0),
        ..row("sge.taurochole", "Taurochole", TargetOrSelf, 45.0, 15.0)
    });
    rows.push(Row {
        barrier: B::LastingPotency(300.0, 15.0),
        note: Some(
            "Each unused stack heals 150 potency when the effect ends; that healing is not modeled.",
        ),
        ..row("sge.haima", "Haima", TargetOrSelf, 120.0, 15.0)
    });
    rows.push(Row {
        heal: Some((Received, 20.0, false)),
        ..row("sge.krasis", "Krasis", TargetOrSelf, 60.0, 10.0)
    });
    rows.push(Row {
        note: Some(
            "In game the plain Diagnosis and Prognosis also use Zoe up; those casts are not in the library.",
        ),
        ..utility("sge.zoe", "Zoe", Self_, 90.0, 30.0)
    });
    rows.push(Row {
        note: Some(
            "Heals 450 potency for each Eukrasian Diagnosis and 350 for each Eukrasian Prognosis it removes; that healing is not modeled.",
        ),
        ..utility("sge.pepsis", "Pepsis", None_, 30.0, 0.0)
    });
    rows.push(Row {
        heal: Some((Given, 20.0, true)),
        ..row("sge.philosophia", "Philosophia", Self_, 180.0, 20.0)
    });
    rows.push(Row {
        heal: Some((Received, 10.0, false)),
        ..row("sge.physis_ii", "Physis II", Party, 60.0, 15.0)
    });
    rows.push(utility("sge.pneuma", "Pneuma", None_, 120.0, 0.0));
    rows.push(utility("sge.rhizomata", "Rhizomata", None_, 90.0, 0.0));
    rows.push(marker("sge.ixochole", "Ixochole", 30.0, 0.0, 1));
    rows.push(noted_marker(
        "sge.druochole",
        "Druochole",
        1.0,
        "Heal only. 600 potency.",
    ));

    for row in &mut rows {
        row.hidden = HIDDEN_BY_DEFAULT.contains(&row.id.as_str());
    }
    rows
}

/// The healer entries that start hidden in the Mit lanes.
const HIDDEN_BY_DEFAULT: [&str; 17] = [
    "whm.afflatus_rapture",
    "whm.afflatus_solace",
    "whm.afflatus_misery",
    "whm.assize",
    "whm.tetragrammaton",
    "sch.energy_drain",
    "sch.indomitability",
    "sch.lustrate",
    "sch.excogitation",
    "sch.whispering_dawn",
    "sch.fey_blessing",
    "sch.fey_union",
    "sch.emergency_tactics",
    "ast.the_ewer",
    "ast.helios",
    "sge.pepsis",
    "sge.druochole",
];

#[test]
fn every_added_or_changed_entry_matches_the_expected_table() {
    let rows = expected_rows();
    assert_eq!(rows.len(), 61, "healer entries added or changed");
    check_rows(&rows);
}

#[test]
fn the_expected_table_has_no_duplicate_ids() {
    assert_no_duplicate_ids(&expected_rows());
}

#[test]
fn only_the_listed_entries_are_hidden_by_default() {
    assert_eq!(check_hidden(&expected_rows(), &[Role::Healer]), 17);
}

// ─── What the shared rows cannot say: forms, primes, locks, follow-ups, gauges ───

mod structure {
    use super::*;
    use crate::data::resources::resources_for_job;
    use crate::domain::types::{
        BarrierKind, FormBarrier, FormRule, MitigationType, PrimeEffect, ResourceOp,
    };

    fn ty(id: &str) -> &'static MitigationType {
        get_mit_by_id(id).unwrap_or_else(|| panic!("{id} is missing"))
    }

    fn replaced(form: &crate::domain::types::MitForm) -> &crate::domain::types::Barrier {
        match &form.barrier {
            FormBarrier::Replace(b) => b,
            other => panic!("expected a replacement barrier, got {other:?}"),
        }
    }

    fn status_key(b: &crate::domain::types::Barrier) -> &str {
        b.status.as_ref().map(|s| s.key.as_str()).unwrap_or("")
    }

    fn crit_key(b: &crate::domain::types::Barrier) -> Option<Option<&str>> {
        b.crit
            .as_ref()
            .map(|c| c.extra_status.as_ref().map(|s| s.key.as_str()))
    }

    /// A prime as (target ids, effect, base form only).
    type PrimeRow<'a> = (Vec<&'a str>, PrimeEffect, bool);

    fn effects(m: &MitigationType) -> Vec<(&str, ResourceOp, Vec<&str>)> {
        m.resource_effects
            .iter()
            .map(|e| {
                (
                    e.resource.as_str(),
                    e.op,
                    e.not_during.iter().map(String::as_str).collect(),
                )
            })
            .collect()
    }

    #[test]
    fn seraphism_turns_adloquium_into_manifestation_and_concitation_into_accession() {
        for (id, name, potency, extra) in [
            (
                "sch.adloquium",
                "Manifestation",
                648.0,
                Some(Some("catalyze")),
            ),
            ("sch.concitation", "Accession", 432.0, Some(None)),
        ] {
            let m = ty(id);
            assert_eq!(m.forms.len(), 1, "{id}");
            let form = &m.forms[0];
            assert_eq!(
                form.when,
                FormRule::WhileActive("sch.seraphism".into()),
                "{id}"
            );
            assert_eq!(form.name, name, "{id}");
            let b = replaced(form);
            assert_eq!((b.kind, b.value), (BarrierKind::Potency, potency), "{id}");
            assert_eq!(status_key(b), "galvanize", "{id}");
            assert_eq!(crit_key(b), extra, "{id}");
            assert_eq!(form.cooldown_seconds, None, "{id}: same recast");
            assert!(form.wiki_url.as_deref().is_some_and(|u| u.ends_with(name)));
        }
    }

    #[test]
    fn the_gcd_shields_carry_their_statuses_and_crit_rules() {
        for (id, status, extra) in [
            ("sch.adloquium", "galvanize", Some(Some("catalyze"))),
            ("sch.concitation", "galvanize", Some(None)),
            (
                "sge.eukrasian_diagnosis",
                "eukrasian_diagnosis",
                Some(Some("differential_diagnosis")),
            ),
            (
                "sge.eukrasian_prognosis_ii",
                "eukrasian_prognosis",
                Some(None),
            ),
        ] {
            let b = ty(id).barrier.as_ref().expect("barrier");
            assert_eq!(status_key(b), status, "{id}");
            assert_eq!(crit_key(b), extra, "{id}");
        }
    }

    #[test]
    fn emergency_tactics_recasts_in_one_second_while_seraphism_lasts() {
        let m = ty("sch.emergency_tactics");
        assert_eq!(m.cooldown_seconds, 15.0);
        assert_eq!(m.forms.len(), 1);
        let form = &m.forms[0];
        assert_eq!(form.when, FormRule::WhileActive("sch.seraphism".into()));
        assert_eq!(form.cooldown_seconds, Some(1.0));
        assert_eq!(form.barrier, FormBarrier::Keep);
        assert!(m.barrier.is_none());
    }

    #[test]
    fn the_primes_name_their_targets_and_effects() {
        let want: [(&str, Vec<PrimeRow>); 3] = [
            (
                "sch.recitation",
                vec![
                    (
                        vec!["sch.adloquium", "sch.concitation"],
                        PrimeEffect::ForceCrit,
                        true,
                    ),
                    (
                        vec!["sch.indomitability", "sch.excogitation"],
                        PrimeEffect::FreeCost,
                        false,
                    ),
                ],
            ),
            (
                "sch.emergency_tactics",
                vec![(
                    vec!["sch.adloquium", "sch.concitation"],
                    PrimeEffect::NoBarrier,
                    false,
                )],
            ),
            (
                "sge.zoe",
                vec![(
                    vec![
                        "sge.eukrasian_diagnosis",
                        "sge.eukrasian_prognosis_ii",
                        "sge.pneuma",
                    ],
                    PrimeEffect::HealPct(50.0),
                    false,
                )],
            ),
        ];
        for (id, primes) in want {
            let got: Vec<PrimeRow> = ty(id)
                .primes
                .iter()
                .map(|p| {
                    (
                        p.targets.iter().map(String::as_str).collect(),
                        p.effect,
                        p.base_form_only,
                    )
                })
                .collect();
            assert_eq!(got, primes, "{id}");
        }
        assert!(
            ty("sge.zoe").heal_modifier.is_none(),
            "Zoe is a prime, not a modifier"
        );
    }

    #[test]
    fn dissipation_and_seraphism_lock_each_other_and_the_fairy_actions() {
        let want: [(&str, &[&str]); 8] = [
            ("sch.dissipation", &["sch.seraphism", "sch.summon_seraph"]),
            ("sch.seraphism", &["sch.dissipation"]),
            ("sch.summon_seraph", &["sch.dissipation"]),
            ("sch.fey_illumination", &["sch.dissipation"]),
            ("sch.whispering_dawn", &["sch.dissipation"]),
            (
                "sch.fey_blessing",
                &["sch.dissipation", "sch.summon_seraph"],
            ),
            ("sch.fey_union", &["sch.dissipation", "sch.summon_seraph"]),
            ("sch.adloquium", &[]),
        ];
        for (id, locks) in want {
            let got: Vec<&str> = ty(id).locked_out_by.iter().map(String::as_str).collect();
            assert_eq!(got, locks, "{id}");
        }
    }

    #[test]
    fn deployment_tactics_spreads_galvanize_and_pepsis_removes_the_eukrasian_pools() {
        let spread = ty("sch.deployment_tactics").spreads_pool.as_ref().unwrap();
        assert_eq!(spread.status.key, "galvanize");
        let removes = ty("sge.pepsis").removes_pools.as_ref().unwrap();
        assert_eq!(
            removes.statuses,
            ["eukrasian_diagnosis", "eukrasian_prognosis"]
        );
    }

    #[test]
    fn panhaima_and_haima_renew_five_times_and_holos_does_not() {
        for (id, renews) in [
            ("sge.panhaima", Some(5)),
            ("sge.haima", Some(5)),
            ("sge.holos", None),
        ] {
            let b = ty(id).barrier.as_ref().unwrap();
            assert_eq!(b.renewals.map(|r| r.count), renews, "{id}");
        }
    }

    #[test]
    fn neutral_sect_gives_two_healing_casts_a_barrier_while_it_lasts() {
        for (id, name, potency) in [
            (
                "ast.aspected_benefic",
                "Aspected Benefic (Neutral Sect)",
                625.0,
            ),
            (
                "ast.helios_conjunction",
                "Helios Conjunction (Neutral Sect)",
                312.5,
            ),
        ] {
            let m = ty(id);
            assert!(m.barrier.is_none(), "{id}: no barrier of its own");
            assert!(m.gated_by.is_none(), "{id}");
            assert_eq!(m.forms.len(), 1, "{id}");
            let form = &m.forms[0];
            assert_eq!(form.when, FormRule::WhileActive("ast.neutral_sect".into()));
            assert_eq!(form.name, name);
            let b = replaced(form);
            assert_eq!((b.kind, b.value), (BarrierKind::Potency, potency), "{id}");
            assert_eq!(status_key(b), "neutral_sect", "{id}");
            assert_eq!(b.duration_seconds, None, "{id}: lasts the type's duration");
        }
        let children: Vec<&str> = mit_library()
            .iter()
            .filter(|m| m.gated_by.as_deref() == Some("ast.neutral_sect"))
            .map(|m| m.id.as_str())
            .collect();
        assert_eq!(children, ["ast.sun_sign"]);
    }

    #[test]
    fn the_two_draws_alternate_and_move_the_four_cards() {
        let m = ty("ast.draw");
        assert_eq!(m.name, "Draw");
        assert_eq!(
            effects(m),
            [
                ("ast.card_arrow", ResourceOp::Set(1), vec![]),
                ("ast.card_spire", ResourceOp::Set(1), vec![]),
                ("ast.card_bole", ResourceOp::Set(0), vec![]),
                ("ast.card_ewer", ResourceOp::Set(0), vec![]),
            ]
        );
        assert_eq!(m.forms.len(), 1);
        let form = &m.forms[0];
        assert_eq!(form.when, FormRule::Alternate);
        assert_eq!(form.name, "Umbral Draw");
        let umbral: Vec<(&str, ResourceOp)> = form
            .resource_effects
            .as_ref()
            .unwrap()
            .iter()
            .map(|e| (e.resource.as_str(), e.op))
            .collect();
        assert_eq!(
            umbral,
            [
                ("ast.card_bole", ResourceOp::Set(1)),
                ("ast.card_ewer", ResourceOp::Set(1)),
                ("ast.card_arrow", ResourceOp::Set(0)),
                ("ast.card_spire", ResourceOp::Set(0)),
            ]
        );
    }

    #[test]
    fn each_card_play_spends_its_own_card() {
        for (id, card) in [
            ("ast.the_bole", "ast.card_bole"),
            ("ast.the_spire", "ast.card_spire"),
            ("ast.the_arrow", "ast.card_arrow"),
            ("ast.the_ewer", "ast.card_ewer"),
        ] {
            assert_eq!(
                effects(ty(id)),
                [(card, ResourceOp::Spend(1), vec![])],
                "{id}"
            );
        }
    }

    #[test]
    fn horoscope_is_extended_by_helios_and_helios_conjunction() {
        let ext = ty("ast.horoscope").extended_by.as_ref().unwrap();
        assert_eq!(ext.triggers, ["ast.helios_conjunction", "ast.helios"]);
        assert_eq!(ext.seconds, 30.0);
        assert_eq!(ext.name, "Horoscope Helios");
    }

    #[test]
    fn the_follow_ups_end_their_parents_and_are_left_to_the_user() {
        let want = [
            ("ast.microcosmos", "Microcosmos", "ast.macrocosmos", 1.0),
            (
                "ast.horoscope_activate",
                "Horoscope (activate)",
                "ast.horoscope",
                1.0,
            ),
            (
                "ast.stellar_detonation",
                "Stellar Detonation",
                "ast.earthly_star",
                3.0,
            ),
            (
                "whm.liturgy_end",
                "Liturgy of the Bell (end)",
                "whm.liturgy_of_the_bell",
                1.0,
            ),
        ];
        for (id, name, parent, cooldown) in want {
            let m = ty(id);
            assert_eq!(m.name, name, "{id}");
            assert_eq!(m.gated_by.as_deref(), Some(parent), "{id}");
            assert_eq!(m.cooldown_seconds, cooldown, "{id}");
            assert_eq!(m.duration_seconds, 0.0, "{id}");
            assert_eq!(m.mechanic, Mechanic::Utility, "{id}");
            assert_eq!(m.affects, MitAffects::None_, "{id}");
            assert!(m.ends_parent && m.manual_child, "{id}");
            assert!(!m.default_hidden, "{id}");
            assert!(m.barrier.is_none() && m.resource_effects.is_empty(), "{id}");
        }
        assert_eq!(
            ty("ast.horoscope_activate").wiki_url,
            "https://ffxiv.consolegameswiki.com/wiki/Horoscope_(2)"
        );
    }

    #[test]
    fn liturgy_of_the_bell_counts_five_hits_a_second_apart() {
        let counter = ty("whm.liturgy_of_the_bell").hit_counter.unwrap();
        assert_eq!(counter.stacks, 5);
        assert_eq!(counter.min_interval_seconds, 1.0);
    }

    #[test]
    fn the_secondary_effects_start_and_end_where_the_effects_do() {
        let want: [(&str, &str, Start, f64, Option<HitTrigger>); 6] = [
            (
                "sch.sacred_soil",
                "Sacred Soil regen",
                Start::At(0.0),
                15.0,
                None,
            ),
            (
                "sch.seraphism",
                "Seraphism regen",
                Start::At(0.0),
                20.0,
                None,
            ),
            ("ast.the_ewer", "The Ewer regen", Start::At(0.0), 15.0, None),
            (
                "ast.earthly_star",
                "Giant Dominance",
                Start::At(10.0),
                10.0,
                None,
            ),
            (
                "whm.divine_caress",
                "Divine Aura",
                Start::On(HitTrigger::BarrierEnded, false),
                15.0,
                None,
            ),
            (
                "sch.excogitation",
                "Excogitation",
                Start::At(0.0),
                45.0,
                Some(HitTrigger::HpAtOrBelow(50.0)),
            ),
        ];
        for (id, name, start, duration, ends_on) in want {
            check_secondary(id, name, start, duration, ends_on);
        }
    }

    #[test]
    fn scholar_actions_move_aetherflow_and_the_faerie_gauge() {
        let af = |op| ("sch.aetherflow", op, vec![]);
        let spend_and_fill = vec![
            af(ResourceOp::Spend(1)),
            (
                "sch.faerie_gauge",
                ResourceOp::Gain(10),
                vec!["sch.dissipation"],
            ),
        ];
        for id in [
            "sch.sacred_soil",
            "sch.excogitation",
            "sch.indomitability",
            "sch.lustrate",
            "sch.energy_drain",
        ] {
            assert_eq!(effects(ty(id)), spend_and_fill, "{id}");
        }
        assert_eq!(effects(ty("sch.dissipation")), [af(ResourceOp::Set(3))]);
        assert_eq!(
            effects(ty("sch.aetherflow_action")),
            [af(ResourceOp::Set(3))]
        );
        assert_eq!(
            effects(ty("sch.fey_union")),
            [("sch.faerie_gauge", ResourceOp::SpendAmount, vec![])]
        );
        let rule = ty("sch.fey_union").amount.unwrap();
        assert_eq!(
            (rule.step, rule.min, rule.max, rule.default),
            (10, 10, 100, 10)
        );
    }

    #[test]
    fn sage_actions_move_addersgall() {
        let spend = [("sge.addersgall", ResourceOp::Spend(1), vec![])];
        for id in [
            "sge.kerachole",
            "sge.taurochole",
            "sge.ixochole",
            "sge.druochole",
        ] {
            assert_eq!(effects(ty(id)), spend, "{id}");
        }
        assert_eq!(
            effects(ty("sge.rhizomata")),
            [("sge.addersgall", ResourceOp::Gain(1), vec![])]
        );
        assert_eq!(
            ty("sge.kerachole").non_stacking_group,
            ty("sge.taurochole").non_stacking_group
        );
    }

    #[test]
    fn white_mage_lily_actions_spend_a_lily_and_feed_the_blood_lily() {
        for id in ["whm.afflatus_solace", "whm.afflatus_rapture"] {
            assert_eq!(
                effects(ty(id)),
                [
                    ("whm.lily", ResourceOp::Spend(1), vec![]),
                    ("whm.blood_lily", ResourceOp::Gain(1), vec![]),
                ],
                "{id}"
            );
        }
        assert_eq!(
            effects(ty("whm.afflatus_misery")),
            [("whm.blood_lily", ResourceOp::Spend(3), vec![])]
        );
    }

    #[test]
    fn divine_caress_is_an_ability_and_keeps_its_zone() {
        let m = ty("whm.divine_caress");
        assert!(
            !m.gcd,
            "Temperance's healing bonus does not reach an ability"
        );
        assert_eq!(m.gated_by.as_deref(), Some("whm.temperance"));
        assert_eq!(m.execution_zone_seconds, Some(30.0));
        assert_eq!(status_key(m.barrier.as_ref().unwrap()), "divine_caress");
    }

    #[test]
    fn protraction_raises_max_hp_and_received_healing() {
        let m = ty("sch.protraction");
        assert_eq!(m.max_hp_buff_pct, Some(10.0));
        assert_eq!(
            m.heal_modifier.map(|h| (h.pct, h.gcd_only)),
            Some((10.0, false))
        );
    }

    #[test]
    fn every_reference_in_a_healer_entry_resolves() {
        let healers: Vec<&MitigationType> = mit_library()
            .iter()
            .filter(|m| m.job.role() == Role::Healer)
            .collect();
        let known = |id: &String| get_mit_by_id(id).is_some();
        for m in &healers {
            let id = &m.id;
            assert!(m.locked_out_by.iter().all(known), "{id}: locked_out_by");
            for p in &m.primes {
                assert!(p.targets.iter().all(known), "{id}: prime targets");
            }
            if let Some(e) = &m.extended_by {
                assert!(e.triggers.iter().all(known), "{id}: extension triggers");
            }
            for f in &m.forms {
                if let FormRule::WhileActive(trigger) = &f.when {
                    assert!(known(trigger), "{id}: form trigger {trigger}");
                }
            }
            let mut all_effects: Vec<&crate::domain::types::ResourceEffect> =
                m.resource_effects.iter().collect();
            for f in &m.forms {
                all_effects.extend(f.resource_effects.iter().flatten());
            }
            for e in all_effects {
                let def = resources_for_job(m.job)
                    .iter()
                    .find(|r| r.id == e.resource)
                    .unwrap_or_else(|| panic!("{id}: gauge {} is not defined", e.resource));
                assert_eq!(def.job, m.job, "{id}");
                assert!(e.not_during.iter().all(known), "{id}: not_during");
            }
            if let Some(r) = &m.removes_pools {
                for key in &r.statuses {
                    let carried = healers.iter().any(|o| {
                        o.barrier
                            .as_ref()
                            .and_then(|b| b.status.as_ref())
                            .is_some_and(|s| &s.key == key)
                    });
                    assert!(carried, "{id}: no healer barrier carries {key}");
                }
            }
        }
    }
}

#[test]
fn the_combat_only_and_field_length_notes_of_the_scholar_are_authored() {
    let notes = |id: &str| {
        get_mit_by_id(id)
            .and_then(|m| m.reference_notes.clone())
            .unwrap_or_default()
    };
    for id in ["sch.aetherflow_action", "sch.dissipation", "sch.seraphism"] {
        assert!(
            notes(id)
                .iter()
                .any(|n| n.starts_with("Can only be used in combat")),
            "{id}"
        );
    }
    assert!(notes("sch.sacred_soil")
        .iter()
        .any(|n| n.contains("outlasts the 15s field by about 3s")));
}
