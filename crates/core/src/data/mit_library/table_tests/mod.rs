//! The expected library data for every entry that was added or changed,
//! written out independently of the library files so a slip in either shows up.
//!
//! One file per role (`tank`, `healer`, `dps`) holds that role's expected rows
//! and the tests about its entries, so work on one role never touches another's
//! file. This file holds only what the three share.

use super::{get_mit_by_id, mit_library};
use crate::domain::types::{
    BarrierBasis, BarrierKind, EffectStart, HealDirection, HitTrigger, Job, Mechanic, MitAffects,
    MitPerType, MitigationType, Role,
};

mod dps;
mod healer;
mod tank;

/// Expected barrier of a row.
#[derive(Clone, Copy)]
enum B {
    None,
    /// Percent of the caster's max HP.
    CasterPct(f64),
    Potency(f64),
    /// Potency with a pool lifetime of its own (seconds).
    LastingPotency(f64, f64),
    /// Percent of the recipient's max HP.
    RecipientPct(f64),
}

/// How a secondary effect starts, as the tables write it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Start {
    /// This many seconds after the cast.
    At(f64),
    /// On a hit event; with a fallback at the window end or without.
    On(HitTrigger, bool),
}

/// The only secondary effect of `id` is `name`, starting as `start`, lasting
/// `duration` seconds and ending on `ends_on`.
fn check_secondary(id: &str, name: &str, start: Start, duration: f64, ends_on: Option<HitTrigger>) {
    let ty = get_mit_by_id(id).unwrap_or_else(|| panic!("{id} is missing"));
    assert_eq!(ty.secondary.len(), 1, "{id}");
    let effect = &ty.secondary[0];
    let got = match effect.start {
        EffectStart::AtCast { offset_seconds } => Start::At(offset_seconds),
        EffectStart::OnTrigger {
            trigger,
            else_at_window_end,
        } => Start::On(trigger, else_at_window_end),
    };
    assert_eq!(effect.name, name, "{id}: name");
    assert_eq!(got, start, "{id}: start");
    assert_eq!(effect.duration_seconds, duration, "{id}: duration");
    assert_eq!(effect.ends_on, ends_on, "{id}: ends_on");
}

/// Expected healing modifier: direction, percent, GCD only.
type Heal = (HealDirection, f64, bool);

struct Row {
    id: String,
    name: String,
    mechanic: Mechanic,
    affects: MitAffects,
    gcd: bool,
    barrier: B,
    heal: Option<Heal>,
    cooldown: f64,
    duration: f64,
    charges: u32,
    /// `non_stacking_group`.
    group: Option<&'static str>,
    gated_by: Option<&'static str>,
    /// Effective execution zone of a gated child, in seconds.
    zone: Option<f64>,
    hidden: bool,
    percent: MitPerType,
    /// A reference note the entry must carry, word for word.
    note: Option<&'static str>,
}

/// A visible, ungrouped, single-charge `Mit` with no barrier and no modifier.
fn row(id: &str, name: &str, affects: MitAffects, cooldown: f64, duration: f64) -> Row {
    Row {
        id: id.to_string(),
        name: name.to_string(),
        mechanic: Mechanic::Mit,
        affects,
        gcd: false,
        barrier: B::None,
        heal: None,
        cooldown,
        duration,
        charges: 1,
        group: None,
        gated_by: None,
        zone: None,
        hidden: false,
        percent: MitPerType::NONE,
        note: None,
    }
}

/// A hidden-by-default planner marker for a heal-only cooldown.
fn marker(id: &str, name: &str, cooldown: f64, duration: f64, charges: u32) -> Row {
    Row {
        mechanic: Mechanic::Utility,
        hidden: true,
        charges,
        note: Some("Heal only."),
        ..row(id, name, MitAffects::None_, cooldown, duration)
    }
}

fn all(v: f64) -> MitPerType {
    MitPerType::with_all(v)
}

fn check_barrier(ty: &MitigationType, want: B) {
    let id = &ty.id;
    let Some(b) = &ty.barrier else {
        assert!(matches!(want, B::None), "{id}: expected a barrier");
        return;
    };
    assert!(!matches!(want, B::None), "{id}: unexpected barrier {b:?}");
    let (kind, value, basis, duration) = match want {
        B::None => unreachable!(),
        B::CasterPct(v) => (BarrierKind::MaxHpPct, v, BarrierBasis::Caster, None),
        B::Potency(v) => (BarrierKind::Potency, v, BarrierBasis::Recipient, None),
        B::LastingPotency(v, d) => (BarrierKind::Potency, v, BarrierBasis::Recipient, Some(d)),
        B::RecipientPct(v) => (BarrierKind::MaxHpPct, v, BarrierBasis::Recipient, None),
    };
    assert_eq!(b.kind, kind, "{id}: barrier kind");
    assert_eq!(b.value, value, "{id}: barrier value");
    assert_eq!(b.basis, basis, "{id}: barrier basis");
    assert_eq!(b.duration_seconds, duration, "{id}: barrier duration");
}

/// Checks every row against the library entry of its id.
fn check_rows(rows: &[Row]) {
    for r in rows {
        let ty = get_mit_by_id(&r.id).unwrap_or_else(|| panic!("{} is missing", r.id));
        let id = &r.id;
        assert_eq!(ty.name, r.name, "{id}: name");
        assert_eq!(ty.mechanic, r.mechanic, "{id}: mechanic");
        assert_eq!(ty.affects, r.affects, "{id}: affects");
        assert_eq!(ty.gcd, r.gcd, "{id}: gcd");
        check_barrier(ty, r.barrier);
        let heal = ty.heal_modifier.map(|h| (h.direction, h.pct, h.gcd_only));
        assert_eq!(heal, r.heal, "{id}: heal_modifier");
        assert_eq!(ty.cooldown_seconds, r.cooldown, "{id}: cooldown");
        assert_eq!(ty.duration_seconds, r.duration, "{id}: duration");
        assert_eq!(ty.max_charges, r.charges, "{id}: charges");
        assert_eq!(ty.non_stacking_group.as_deref(), r.group, "{id}: group");
        assert_eq!(ty.gated_by.as_deref(), r.gated_by, "{id}: gated_by");
        assert_eq!(ty.default_hidden, r.hidden, "{id}: default_hidden");
        assert_eq!(
            ty.mitigation_per_type, r.percent,
            "{id}: percent mitigation"
        );
        if let Some(parent) = r.gated_by {
            let parent = get_mit_by_id(parent).expect("parent exists");
            let zone = ty.execution_zone_seconds.unwrap_or(parent.duration_seconds);
            assert_eq!(Some(zone), r.zone, "{id}: execution zone");
        }
        if let Some(note) = r.note {
            let notes = ty.reference_notes.as_deref().unwrap_or_default();
            assert!(
                notes.iter().any(|n| n == note),
                "{id}: missing note {note:?}, has {notes:?}"
            );
        }
        let prefix = format!("{}.", ty.job.as_str().to_lowercase());
        assert!(ty.id.starts_with(&prefix), "{id}: job {:?}", ty.job);
        assert!(
            ty.wiki_url
                .starts_with("https://ffxiv.consolegameswiki.com/wiki/"),
            "{id}: wiki_url {}",
            ty.wiki_url
        );
        if !r.name.starts_with("Tank LB") {
            assert!(
                ty.wiki_url.contains(&r.name.replace(' ', "_")),
                "{id}: wiki_url {} does not name {}",
                ty.wiki_url,
                r.name
            );
        }
    }
}

fn assert_no_duplicate_ids(rows: &[Row]) {
    let mut ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), rows.len());
}

/// The library entries of jobs in `roles` that are hidden by default are exactly
/// the hidden rows; returns how many there are.
fn check_hidden(rows: &[Row], roles: &[Role]) -> usize {
    let mut hidden: Vec<&str> = mit_library()
        .iter()
        .filter(|m| roles.contains(&m.job.role()) && m.default_hidden)
        .map(|m| m.id.as_str())
        .collect();
    hidden.sort_unstable();
    let mut want: Vec<&str> = rows
        .iter()
        .filter(|r| r.hidden)
        .map(|r| r.id.as_str())
        .collect();
    want.sort_unstable();
    assert_eq!(hidden, want);
    hidden.len()
}

#[test]
fn no_id_is_in_two_role_tables() {
    let rows: Vec<Row> = [
        tank::expected_rows(),
        healer::expected_rows(),
        dps::expected_rows(),
    ]
    .into_iter()
    .flatten()
    .collect();
    assert_no_duplicate_ids(&rows);
}

#[test]
fn healers_are_the_only_jobs_with_potency_barriers() {
    for m in mit_library() {
        let potency = m
            .barrier
            .as_ref()
            .is_some_and(|b| b.kind == BarrierKind::Potency);
        if potency {
            assert_eq!(m.job.role(), Role::Healer, "{}", m.id);
        }
    }
    assert!(matches!(
        get_mit_by_id("sch.adloquium").map(|m| m.job),
        Some(Job::SCH)
    ));
}
