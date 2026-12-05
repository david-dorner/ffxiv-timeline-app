//! Expected data of the damage dealers' entries.

use super::*;
use crate::domain::types::{child_auto_spawns, EffectKind};

// The rows are added one by one so each reads as its own entry.
#[allow(clippy::vec_init_then_push)]
pub(super) fn expected_rows() -> Vec<Row> {
    use HealDirection::Received;
    use MitAffects::{Party, Self_};
    let mut rows: Vec<Row> = Vec::new();

    // Others.
    rows.push(Row {
        heal: Some((Received, 10.0, false)),
        ..row("mnk.mantra", "Mantra", Party, 90.0, 15.0)
    });
    rows.push(Row {
        heal: Some((Received, 15.0, false)),
        ..row("brd.natures_minne", "Nature's Minne", Party, 120.0, 15.0)
    });
    rows.push(Row {
        mechanic: Mechanic::Utility,
        ..row("dnc.improvisation", "Improvisation", Party, 120.0, 15.0)
    });
    rows.push(Row {
        barrier: B::RecipientPct(5.0),
        gated_by: Some("dnc.improvisation"),
        zone: Some(15.0),
        ..row(
            "dnc.improvised_finish",
            "Improvised Finish",
            Party,
            0.0,
            30.0,
        )
    });
    rows.push(Row {
        percent: all(10.0),
        ..row("sam.third_eye", "Tengentsu", Self_, 15.0, 4.0)
    });
    rows.push(Row {
        heal: Some((Received, 5.0, false)),
        percent: MitPerType {
            magical: Some(10.0),
            ..MitPerType::NONE
        },
        ..row("rdm.magick_barrier", "Magick Barrier", Party, 120.0, 10.0)
    });
    rows
}

#[test]
fn every_added_or_changed_entry_matches_the_expected_table() {
    let rows = expected_rows();
    assert_eq!(rows.len(), 6, "damage dealer entries added or changed");
    check_rows(&rows);
}

#[test]
fn the_expected_table_has_no_duplicate_ids() {
    assert_no_duplicate_ids(&expected_rows());
}

#[test]
fn only_the_listed_entries_are_hidden_by_default() {
    assert_eq!(
        check_hidden(&expected_rows(), &[Role::Melee, Role::Ranged, Role::Caster]),
        0
    );
}

#[test]
fn untouched_entries_still_carry_their_data() {
    let get = |id: &str| get_mit_by_id(id).unwrap_or_else(|| panic!("{id} is missing"));
    // Riddle of Earth.
    let riddle = get("mnk.riddle_of_earth");
    assert_eq!(riddle.mitigation_per_type, all(20.0));
    assert_eq!(riddle.duration_seconds, 10.0);
    // Troubadour, Tactician and Shield Samba share one non-stacking group.
    let group = get("brd.troubadour").non_stacking_group.clone();
    assert!(group.is_some());
    assert_eq!(get("mch.tactician").non_stacking_group, group);
    assert_eq!(get("dnc.shield_samba").non_stacking_group, group);
}

#[test]
fn every_damage_dealer_barrier_carries_its_status() {
    // (entry, status key, drain priority)
    let expected = [
        ("rpr.arcane_crest", "arcane_crest", 1),
        ("pct.tempera_coat", "tempera_coat", 1),
        ("pct.tempera_grassa", "tempera_grassa", 2),
        ("blm.manaward", "manaward", 11),
        ("nin.shade_shift", "shade_shift", 11),
        ("smn.radiant_aegis", "radiant_aegis", 18),
        ("dnc.improvised_finish", "improvised_finish", 22),
    ];
    let with_barrier: Vec<&str> = mit_library()
        .iter()
        .filter(|m| !matches!(m.job.role(), Role::Tank | Role::Healer) && m.barrier.is_some())
        .map(|m| m.id.as_str())
        .collect();
    assert_eq!(with_barrier.len(), expected.len(), "{with_barrier:?}");
    for (id, key, priority) in expected {
        let status = get_mit_by_id(id)
            .and_then(|m| m.barrier.as_ref())
            .and_then(|b| b.status.as_ref())
            .unwrap_or_else(|| panic!("{id} has no status"));
        assert_eq!(status.key, key, "{id}: key");
        assert_eq!(status.priority, priority, "{id}: priority");
        assert_eq!(status.slot, None, "{id}: slot");
        assert_eq!(status.dominance, 0, "{id}: dominance");
    }
}

#[test]
fn improvised_finish_is_sized_by_rising_rhythm_and_follows_improvisation() {
    let finish = get_mit_by_id("dnc.improvised_finish").expect("exists");
    let scale = finish
        .barrier
        .as_ref()
        .and_then(|b| b.elapsed_scale.as_ref())
        .expect("scaled by elapsed time");
    assert_eq!(scale.every_seconds, 3.0);
    assert_eq!(scale.values, vec![5.0, 6.0, 7.0, 8.0, 10.0]);
    assert_eq!(finish.barrier.as_ref().map(|b| b.value), Some(5.0));
    assert!(finish.ends_parent);
    assert!(!finish.manual_child);
    assert_eq!(finish.child_default_offset_seconds, Some(15.0));
    assert!(child_auto_spawns(finish));
    assert_eq!(finish.max_charges, 1);
    // The 120 s recast belongs to Improvisation alone.
    assert_eq!(finish.cooldown_seconds, 0.0);
    let improvisation = get_mit_by_id("dnc.improvisation").expect("exists");
    assert_eq!(improvisation.barrier, None);
    assert!(!improvisation.default_hidden);
}

#[test]
fn secondary_effects_of_the_damage_dealers() {
    use HitTrigger::{BarrierAbsorbed, HpLoss};
    // (entry, effect name, start, duration)
    let expected = [
        (
            "dnc.improvisation",
            "Improvisation regen",
            Start::At(0.0),
            15.0,
        ),
        (
            "rpr.arcane_crest",
            "Crest of Time Returned",
            Start::On(BarrierAbsorbed, false),
            15.0,
        ),
        (
            "mnk.riddle_of_earth",
            "Earth's Resolve",
            Start::On(HpLoss, false),
            15.0,
        ),
    ];
    for (id, name, start, duration) in expected {
        check_secondary(id, name, start, duration, None);
    }
    // Tengentsu is the one percentage that starts on a hit: the window ends on
    // the first hit and that hit starts the Foresight.
    let tengentsu = get_mit_by_id("sam.third_eye").expect("exists");
    assert_eq!(tengentsu.ends_on, Some(HitTrigger::Hit));
    let foresight = &tengentsu.secondary[0];
    assert_eq!(
        (
            foresight.kind,
            foresight.name.as_str(),
            foresight.duration_seconds,
            foresight.mitigation_per_type
        ),
        (
            EffectKind::Mitigation,
            "Tengentsu's Foresight",
            9.0,
            MitPerType::with_all(10.0)
        )
    );
    assert_eq!(
        foresight.start,
        EffectStart::OnTrigger {
            trigger: HitTrigger::Hit,
            else_at_window_end: false
        }
    );
    let with_secondary = mit_library()
        .iter()
        .filter(|m| !matches!(m.job.role(), Role::Tank | Role::Healer) && !m.secondary.is_empty())
        .count();
    assert_eq!(with_secondary, expected.len() + 1);
}

#[test]
fn tengentsu_keeps_the_third_eye_id() {
    let ty = get_mit_by_id("sam.third_eye").expect("the id is kept");
    assert_eq!(ty.name, "Tengentsu");
    let notes = ty.reference_notes.as_deref().unwrap_or_default();
    assert!(notes.iter().any(|n| n.contains("Foresight")), "{notes:?}");
    assert!(mit_library().iter().all(|m| m.name != "Third Eye"));
}

#[test]
fn default_lane_order_puts_the_boss_debuff_first_and_personal_cooldowns_last() {
    let order = |job: Job| -> Vec<&'static str> {
        mit_library()
            .iter()
            .filter(|m| m.job == job && m.gated_by.is_none())
            .map(|m| m.id.as_str())
            .collect()
    };
    assert_eq!(
        order(Job::MNK),
        ["mnk.feint", "mnk.riddle_of_earth", "mnk.mantra"]
    );
    assert_eq!(order(Job::MCH), ["mch.tactician", "mch.dismantle"]);
    assert_eq!(order(Job::BRD), ["brd.troubadour", "brd.natures_minne"]);
    assert_eq!(order(Job::DNC), ["dnc.shield_samba", "dnc.improvisation"]);
    assert_eq!(order(Job::SAM), ["sam.feint", "sam.third_eye"]);
    assert_eq!(order(Job::RPR), ["rpr.feint", "rpr.arcane_crest"]);
    assert_eq!(order(Job::NIN), ["nin.feint", "nin.shade_shift"]);
    assert_eq!(order(Job::BLM), ["blm.addle", "blm.manaward"]);
    assert_eq!(order(Job::SMN), ["smn.addle", "smn.radiant_aegis"]);
    assert_eq!(order(Job::RDM), ["rdm.addle", "rdm.magick_barrier"]);
    assert_eq!(order(Job::PCT), ["pct.addle", "pct.tempera_coat"]);
    assert_eq!(order(Job::DRG), ["drg.feint"]);
    assert_eq!(order(Job::VPR), ["vpr.feint"]);
}

#[test]
fn tengentsu_notes_the_game_regen_potency() {
    let notes = get_mit_by_id("sam.third_eye")
        .and_then(|m| m.reference_notes.clone())
        .unwrap_or_default();
    assert!(
        notes.iter().any(|n| n.contains("(200 potency)")),
        "{notes:?}"
    );
}
