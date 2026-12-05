//! One negative test per self-check rule of the cast-interaction data, each
//! asserting the exact message, plus the positive cases that show what a rule
//! still allows. Entries are fixtures of one job (Scholar) so the same-job rule
//! never gets in the way unless a test is about it.

use super::*;
use crate::domain::types::{
    AmountRule, Barrier, BarrierStatus, ConditionalBonus, DeathTrigger, DrawKind, EffectKind,
    EffectStart, FormBarrier, FormRule, GaugeDisplay, GaugeTone, HealDirection, HealModifier,
    HitCounter, HitTrigger, Mechanic, MitAffects, MitForm, MitPerType, Prime, PrimeEffect,
    RemovesPools, ResourceEffect, ResourceOp, ResourceTimer, SecondaryEffect, SpreadsPool,
    WindowExtension,
};

/// A change to an entry, for tables of cases.
type Edit = dyn Fn(&mut MitigationType);

// ─── Fixtures ───────────────────────────────────────────────────────────────

/// A 20 s Scholar utility entry that carries nothing.
fn entry(id: &str) -> MitigationType {
    MitigationType {
        id: id.into(),
        name: id.into(),
        job: Job::SCH,
        duration_seconds: 20.0,
        mechanic: Mechanic::Utility,
        affects: MitAffects::None_,
        ..MitigationType::base()
    }
}

fn status(key: &str, priority: u8) -> BarrierStatus {
    BarrierStatus {
        key: key.into(),
        name: key.into(),
        priority,
        slot: None,
        dominance: 0,
    }
}

fn gauge(id: &str, max: u32) -> ResourceDef {
    ResourceDef {
        id: id.into(),
        job: Job::SCH,
        name: id.into(),
        max,
        start: 0,
        start_alt: None,
        timer: None,
        display: GaugeDisplay::Pips,
        required: false,
        tone: GaugeTone::Default,
        icon: "a_key".into(),
        card_draw: None,
    }
}

/// A gauge drawn as a number, so it may hold more than five.
fn counter(id: &str, max: u32) -> ResourceDef {
    ResourceDef {
        display: GaugeDisplay::Number,
        ..gauge(id, max)
    }
}

fn effect(resource: &str, op: ResourceOp) -> ResourceEffect {
    ResourceEffect {
        resource: resource.into(),
        op,
        not_during: Vec::new(),
    }
}

fn form(when: FormRule) -> MitForm {
    MitForm {
        when,
        name: "Form".into(),
        icon: None,
        barrier: FormBarrier::Keep,
        cooldown_seconds: None,
        resource_effects: None,
        wiki_url: None,
    }
}

fn prime(targets: &[&str], effect: PrimeEffect) -> Prime {
    Prime {
        targets: targets.iter().map(|t| (*t).to_string()).collect(),
        effect,
        base_form_only: false,
    }
}

fn extension(triggers: &[&str]) -> WindowExtension {
    WindowExtension {
        triggers: triggers.iter().map(|t| (*t).to_string()).collect(),
        seconds: 30.0,
        name: "Extended".into(),
    }
}

/// A Scholar potency barrier entry.
fn shield(id: &str) -> MitigationType {
    MitigationType {
        barrier: Some(Barrier::potency(100.0)),
        ..entry(id)
    }
}

fn ok(lib: &[MitigationType], resources: &[ResourceDef]) {
    assert_eq!(validate_library_with(lib, resources), Ok(()));
}

fn err(lib: &[MitigationType]) -> String {
    validate_library_with(lib, &[]).expect_err("expected a validation error")
}

fn err_with(lib: &[MitigationType], resources: &[ResourceDef]) -> String {
    validate_library_with(lib, resources).expect_err("expected a validation error")
}

// ─── Barrier statuses ───────────────────────────────────────────────────────

#[test]
fn a_status_needs_a_key_and_a_name() {
    for (key, name) in [("", "Galvanize"), ("galvanize", "")] {
        let mut s = status("galvanize", 23);
        s.key = key.into();
        s.name = name.into();
        let m = MitigationType {
            barrier: Some(Barrier::potency(100.0).with_status(s)),
            ..entry("a.shield")
        };
        assert_eq!(
            err(&[m]),
            "mit-library: a.shield barrier status needs a key and a name"
        );
    }
    let crit = MitigationType {
        barrier: Some(Barrier::potency(100.0).with_crit(Some(BarrierStatus {
            name: String::new(),
            ..status("catalyze", 25)
        }))),
        ..entry("a.shield")
    };
    assert_eq!(
        err(&[crit]),
        "mit-library: a.shield barrier status needs a key and a name"
    );
}

#[test]
fn two_statuses_with_one_key_must_agree_in_every_field() {
    let with = |id: &str, s: BarrierStatus| MitigationType {
        barrier: Some(Barrier::potency(100.0).with_status(s)),
        ..entry(id)
    };
    let a = with("a.one", status("galvanize", 23));
    let msg = "mit-library: a.two status \"galvanize\" differs from the same status on a.one";
    // Priority, name, slot and dominance each count.
    let mut other_name = status("galvanize", 23);
    other_name.name = "Other".into();
    let mut slotted = status("galvanize", 23);
    slotted.slot = Some("healer_gcd".into());
    let mut dominant = status("galvanize", 23);
    dominant.dominance = 1;
    for different in [status("galvanize", 24), other_name, slotted, dominant] {
        assert_eq!(err(&[a.clone(), with("a.two", different)]), msg);
    }
    ok(&[a.clone(), with("a.two", status("galvanize", 23))], &[]);
    // A critical extra status and a spread status are statuses too.
    let crit = MitigationType {
        barrier: Some(Barrier::potency(100.0).with_crit(Some(status("galvanize", 25)))),
        ..entry("a.two")
    };
    assert_eq!(err(&[a.clone(), crit]), msg);
    let spread = MitigationType {
        affects: MitAffects::Target,
        spreads_pool: Some(SpreadsPool {
            status: status("galvanize", 99),
        }),
        ..entry("a.two")
    };
    assert_eq!(err(&[a, spread]), msg);
}

// ─── Renewals ───────────────────────────────────────────────────────────────

#[test]
fn renewals_need_a_count_and_a_window() {
    let m = MitigationType {
        barrier: Some(Barrier::potency(100.0).renewing(0)),
        ..entry("a.haima")
    };
    assert_eq!(
        err(&[m]),
        "mit-library: a.haima barrier.renewals.count must be >= 1"
    );
    let m = MitigationType {
        barrier: Some(Barrier::potency(100.0).renewing(5)),
        duration_seconds: 0.0,
        ..entry("a.haima")
    };
    assert_eq!(
        err(&[m]),
        "mit-library: a.haima barrier.renewals requires a duration_seconds above 0"
    );
    let ok_entry = MitigationType {
        barrier: Some(Barrier::potency(100.0).renewing(5)),
        ..entry("a.haima")
    };
    ok(&[ok_entry], &[]);
}

// ─── Critical barriers ──────────────────────────────────────────────────────

#[test]
fn a_critical_rule_needs_a_potency_barrier() {
    let m = MitigationType {
        barrier: Some(Barrier::max_hp_pct(10.0).with_crit(None)),
        ..entry("a.shield")
    };
    assert_eq!(
        err(&[m]),
        "mit-library: a.shield barrier.crit requires a potency barrier"
    );
    let ok_entry = MitigationType {
        barrier: Some(Barrier::potency(100.0).with_crit(Some(status("catalyze", 25)))),
        ..entry("a.shield")
    };
    ok(&[ok_entry], &[]);
}

// ─── Elapsed-scale barriers ─────────────────────────────────────────────────

/// A child of `a.parent` whose 5% barrier grows with the time since the parent.
fn scaled_child(barrier: Barrier) -> Vec<MitigationType> {
    vec![
        entry("a.parent"),
        MitigationType {
            gated_by: Some("a.parent".into()),
            barrier: Some(barrier),
            ..entry("a.finish")
        },
    ]
}

#[test]
fn an_elapsed_scale_needs_a_gated_child_and_a_max_hp_barrier() {
    let scale = Barrier::max_hp_pct(5.0).scaled_by_elapsed(3.0, &[5.0, 6.0, 7.0]);
    ok(&scaled_child(scale.clone()), &[]);
    let alone = MitigationType {
        barrier: Some(scale.clone()),
        ..entry("a.finish")
    };
    assert_eq!(
        err(&[alone]),
        "mit-library: a.finish barrier.elapsed_scale requires a gated child"
    );
    let potency = Barrier::potency(5.0).scaled_by_elapsed(3.0, &[5.0, 6.0]);
    assert_eq!(
        err(&scaled_child(potency)),
        "mit-library: a.finish barrier.elapsed_scale requires a max_hp_pct barrier"
    );
}

#[test]
fn an_elapsed_scale_needs_a_step_and_sane_values() {
    let scale =
        |every: f64, values: &[f64]| Barrier::max_hp_pct(5.0).scaled_by_elapsed(every, values);
    assert_eq!(
        err(&scaled_child(scale(0.0, &[5.0, 6.0]))),
        "mit-library: a.finish barrier.elapsed_scale.every_seconds must be > 0"
    );
    assert_eq!(
        err(&scaled_child(scale(3.0, &[5.0]))),
        "mit-library: a.finish barrier.elapsed_scale needs at least two values"
    );
    assert_eq!(
        err(&scaled_child(scale(3.0, &[5.0, 0.0]))),
        "mit-library: a.finish barrier.elapsed_scale values must all be > 0"
    );
    let mut first_differs = scale(3.0, &[5.0, 6.0]);
    first_differs.value = 4.0;
    assert_eq!(
        err(&scaled_child(first_differs)),
        "mit-library: a.finish barrier.elapsed_scale first value (5) must equal barrier.value (4)"
    );
}

// ─── Forms ──────────────────────────────────────────────────────────────────

#[test]
fn a_form_needs_a_name_and_a_resolvable_trigger() {
    let mut nameless = form(FormRule::Alternate);
    nameless.name.clear();
    let m = MitigationType {
        forms: vec![nameless],
        ..entry("a.cast")
    };
    assert_eq!(
        err(&[m]),
        "mit-library: a.cast forms[0].name must not be empty"
    );

    let when = |id: &str| MitigationType {
        forms: vec![form(FormRule::WhileActive(id.into()))],
        ..entry("a.cast")
    };
    assert_eq!(
        err(&[when("a.gone")]),
        "mit-library: a.cast forms[0] rule references \"a.gone\" but no such entry exists"
    );
    let abroad = MitigationType {
        job: Job::WAR,
        ..entry("a.other")
    };
    assert_eq!(
        err(&[when("a.other"), abroad]),
        "mit-library: a.cast forms[0] rule references \"a.other\", which belongs to another job"
    );
    ok(&[when("a.trigger"), entry("a.trigger")], &[]);
}

#[test]
fn an_alternating_form_is_the_only_form() {
    let alternate = MitigationType {
        forms: vec![form(FormRule::Alternate)],
        ..entry("a.draw")
    };
    ok(std::slice::from_ref(&alternate), &[]);
    let two = MitigationType {
        forms: vec![form(FormRule::Alternate), form(FormRule::Alternate)],
        ..entry("a.draw")
    };
    assert_eq!(
        err(&[two]),
        "mit-library: a.draw an alternating form must be the only form"
    );
}

#[test]
fn a_form_recast_must_be_positive() {
    for recast in [0.0, -1.0, f64::NAN] {
        let m = MitigationType {
            forms: vec![MitForm {
                cooldown_seconds: Some(recast),
                ..form(FormRule::Alternate)
            }],
            ..entry("a.cast")
        };
        assert_eq!(
            err(&[m]),
            "mit-library: a.cast forms[0].cooldown_seconds must be > 0 if present"
        );
    }
    let m = MitigationType {
        forms: vec![MitForm {
            cooldown_seconds: Some(1.0),
            ..form(FormRule::Alternate)
        }],
        ..entry("a.cast")
    };
    ok(&[m], &[]);
}

#[test]
fn a_barrier_a_form_brings_gets_the_barrier_checks_too() {
    let replace = |b: Barrier| MitigationType {
        forms: vec![MitForm {
            barrier: FormBarrier::Replace(Box::new(b)),
            ..form(FormRule::Alternate)
        }],
        ..entry("a.cast")
    };
    assert_eq!(
        err(&[replace(Barrier::potency(0.0))]),
        "mit-library: a.cast barrier.value must be > 0"
    );
    assert_eq!(
        err(&[replace(Barrier::potency(100.0).renewing(0))]),
        "mit-library: a.cast forms[0].barrier.renewals.count must be >= 1"
    );
    ok(&[replace(Barrier::potency(100.0))], &[]);
}

#[test]
fn a_gcd_entry_needs_no_barrier() {
    let none = MitigationType {
        gcd: true,
        cooldown_seconds: 2.5,
        ..entry("a.gcd")
    };
    ok(&[none], &[]);
}

#[test]
fn an_entry_may_carry_a_max_hp_increase_and_a_healing_modifier() {
    let m = MitigationType {
        affects: MitAffects::Target,
        max_hp_buff_pct: Some(10.0),
        heal_modifier: Some(HealModifier {
            direction: HealDirection::Received,
            pct: 10.0,
            gcd_only: false,
        }),
        ..entry("a.protraction")
    };
    ok(&[m], &[]);
}

// ─── Primes ─────────────────────────────────────────────────────────────────

fn primed(effect: PrimeEffect, target: MitigationType) -> Vec<MitigationType> {
    let id = target.id.clone();
    vec![
        MitigationType {
            primes: vec![prime(&[&id], effect)],
            ..entry("a.prime")
        },
        target,
    ]
}

#[test]
fn a_prime_needs_a_window_and_targets_that_resolve() {
    let with = |p: Prime| MitigationType {
        primes: vec![p],
        ..entry("a.prime")
    };
    assert_eq!(
        err(&[with(prime(&[], PrimeEffect::HealPct(50.0)))]),
        "mit-library: a.prime primes[0].targets must be non-empty"
    );
    assert_eq!(
        err(&[with(prime(&["a.gone"], PrimeEffect::HealPct(50.0)))]),
        "mit-library: a.prime primes[0] references \"a.gone\" but no such entry exists"
    );
    let abroad = MitigationType {
        job: Job::WAR,
        ..entry("a.other")
    };
    assert_eq!(
        err(&[
            with(prime(&["a.other"], PrimeEffect::HealPct(50.0))),
            abroad
        ]),
        "mit-library: a.prime primes[0] references \"a.other\", which belongs to another job"
    );
    let instant = MitigationType {
        duration_seconds: 0.0,
        ..with(prime(&["a.target"], PrimeEffect::HealPct(50.0)))
    };
    assert_eq!(
        err(&[instant, entry("a.target")]),
        "mit-library: a.prime a prime needs a duration_seconds above 0"
    );
}

#[test]
fn a_prime_needs_something_to_act_on() {
    let plain = || entry("a.target");
    let crit = shield("a.target");
    let crit = MitigationType {
        barrier: crit.barrier.map(|b| b.with_crit(None)),
        ..crit
    };
    let spender = MitigationType {
        resource_effects: vec![effect("sch.flow", ResourceOp::Spend(1))],
        ..plain()
    };
    let flow = [gauge("sch.flow", 3)];
    for (kind, name, target) in [
        (PrimeEffect::ForceCrit, "force_crit", crit),
        (PrimeEffect::NoBarrier, "no_barrier", shield("a.target")),
        (PrimeEffect::FreeCost, "free_cost", spender),
    ] {
        ok(&primed(kind, target), &flow);
        let msg = format!(
            "mit-library: a.prime primes[0] targets \"a.target\", which has nothing for a {name} prime to act on"
        );
        assert_eq!(err_with(&primed(kind, plain()), &flow), msg);
    }
    // A critical rule is what a forced critical needs, not just any barrier.
    assert_eq!(
        err(&primed(PrimeEffect::ForceCrit, shield("a.target"))),
        "mit-library: a.prime primes[0] targets \"a.target\", which has nothing for a force_crit prime to act on"
    );
}

#[test]
fn a_heal_prime_needs_a_positive_percentage() {
    for pct in [0.0, -5.0, f64::NAN] {
        assert_eq!(
            err(&primed(PrimeEffect::HealPct(pct), shield("a.target"))),
            "mit-library: a.prime primes[0] heal_pct must be > 0"
        );
    }
    ok(&primed(PrimeEffect::HealPct(50.0), shield("a.target")), &[]);
}

// ─── Lockouts ───────────────────────────────────────────────────────────────

#[test]
fn a_lockout_names_an_entry_of_the_same_job() {
    let locked = |id: &str| MitigationType {
        locked_out_by: vec![id.into()],
        ..entry("a.cast")
    };
    assert_eq!(
        err(&[locked("a.gone")]),
        "mit-library: a.cast locked_out_by references \"a.gone\" but no such entry exists"
    );
    let abroad = MitigationType {
        job: Job::WAR,
        ..entry("a.other")
    };
    assert_eq!(
        err(&[locked("a.other"), abroad]),
        "mit-library: a.cast locked_out_by references \"a.other\", which belongs to another job"
    );
    ok(&[locked("a.blocker"), entry("a.blocker")], &[]);
}

// ─── Window extension ───────────────────────────────────────────────────────

#[test]
fn a_window_extension_is_complete() {
    let with = |e: WindowExtension| MitigationType {
        extended_by: Some(e),
        ..entry("a.horoscope")
    };
    let helios = entry("a.helios");
    ok(&[with(extension(&["a.helios"])), helios.clone()], &[]);
    assert_eq!(
        err(&[with(extension(&[]))]),
        "mit-library: a.horoscope extended_by.triggers must be non-empty"
    );
    assert_eq!(
        err(&[with(extension(&["a.gone"]))]),
        "mit-library: a.horoscope extended_by references \"a.gone\" but no such entry exists"
    );
    let mut instant = extension(&["a.helios"]);
    instant.seconds = 0.0;
    assert_eq!(
        err(&[with(instant), helios.clone()]),
        "mit-library: a.horoscope extended_by.seconds must be > 0"
    );
    let mut nameless = extension(&["a.helios"]);
    nameless.name.clear();
    assert_eq!(
        err(&[with(nameless), helios.clone()]),
        "mit-library: a.horoscope extended_by.name must not be empty"
    );
    let no_window = MitigationType {
        duration_seconds: 0.0,
        ..with(extension(&["a.helios"]))
    };
    assert_eq!(
        err(&[no_window, helios]),
        "mit-library: a.horoscope extended_by needs a duration_seconds above 0"
    );
}

#[test]
fn an_extension_trigger_and_a_gauge_exception_belong_to_the_same_job() {
    let abroad = MitigationType {
        job: Job::WAR,
        ..entry("a.other")
    };
    let extended = MitigationType {
        extended_by: Some(extension(&["a.other"])),
        ..entry("a.horoscope")
    };
    assert_eq!(
        err(&[extended, abroad.clone()]),
        "mit-library: a.horoscope extended_by references \"a.other\", which belongs to another job"
    );
    let mut gaining = MitigationType {
        resource_effects: vec![effect("sch.flow", ResourceOp::Gain(1))],
        ..entry("a.cast")
    };
    gaining.resource_effects[0].not_during = vec!["a.other".into()];
    assert_eq!(
        err_with(&[gaining, abroad], &[gauge("sch.flow", 3)]),
        "mit-library: a.cast resource_effects not_during references \"a.other\", which belongs to another job"
    );
}

// ─── Death trigger ──────────────────────────────────────────────────────────

#[test]
fn a_death_trigger_is_complete() {
    let with = |seconds: f64, name: &str| MitigationType {
        death_trigger: Some(DeathTrigger {
            seconds,
            name: name.into(),
        }),
        ..entry("a.living_dead")
    };
    ok(&[with(10.0, "Walking Dead")], &[]);
    assert_eq!(
        err(&[with(0.0, "Walking Dead")]),
        "mit-library: a.living_dead death_trigger.seconds must be > 0"
    );
    assert_eq!(
        err(&[with(10.0, "")]),
        "mit-library: a.living_dead death_trigger.name must not be empty"
    );
    let no_window = MitigationType {
        duration_seconds: 0.0,
        ..with(10.0, "Walking Dead")
    };
    assert_eq!(
        err(&[no_window]),
        "mit-library: a.living_dead death_trigger needs a duration_seconds above 0"
    );
}

#[test]
fn an_invulnerability_takes_everything_or_has_a_death_trigger() {
    let invuln = |per_type: MitPerType| MitigationType {
        mechanic: Mechanic::Invuln,
        mitigation_per_type: per_type,
        ..entry("a.invuln")
    };
    ok(&[invuln(MitPerType::with_all(100.0))], &[]);
    let msg = "mit-library: a.invuln an invulnerability needs 100% mitigation or a death trigger";
    assert_eq!(err(&[invuln(MitPerType::NONE)]), msg);
    assert_eq!(err(&[invuln(MitPerType::with_all(90.0))]), msg);
    let magic_only = MitPerType {
        magical: Some(100.0),
        ..MitPerType::NONE
    };
    assert_eq!(err(&[invuln(magic_only)]), msg);
    // The per-type values override the shorthand.
    let overridden = MitPerType {
        physical: Some(50.0),
        ..MitPerType::with_all(100.0)
    };
    assert_eq!(err(&[invuln(overridden)]), msg);
    let triggered = MitigationType {
        death_trigger: Some(DeathTrigger {
            seconds: 10.0,
            name: "Walking Dead".into(),
        }),
        ..invuln(MitPerType::NONE)
    };
    ok(&[triggered], &[]);
}

// ─── Hit counter ────────────────────────────────────────────────────────────

#[test]
fn a_hit_counter_is_complete() {
    let with = |stacks: u8, interval: f64| MitigationType {
        hit_counter: Some(HitCounter {
            stacks,
            min_interval_seconds: interval,
        }),
        ..entry("a.bell")
    };
    ok(&[with(5, 1.0)], &[]);
    ok(&[with(1, 0.0)], &[]);
    assert_eq!(
        err(&[with(0, 1.0)]),
        "mit-library: a.bell hit_counter.stacks must be >= 1"
    );
    for interval in [-1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(
            err(&[with(5, interval)]),
            "mit-library: a.bell hit_counter.min_interval_seconds must be >= 0"
        );
    }
    let no_window = MitigationType {
        duration_seconds: 0.0,
        ..with(5, 1.0)
    };
    assert_eq!(
        err(&[no_window]),
        "mit-library: a.bell hit_counter needs a duration_seconds above 0"
    );
}

// ─── Secondary effects ──────────────────────────────────────────────────────

#[test]
fn a_secondary_effect_has_a_name_a_start_and_a_length() {
    let with = |name: &str, start: f64, duration: f64| MitigationType {
        secondary: vec![SecondaryEffect::at_cast(
            name,
            EffectKind::PendingHeal,
            start,
            duration,
        )],
        ..entry("a.vigil")
    };
    // An effect may run past the entry's own window.
    ok(&[with("Vigilant", 0.0, 25.0)], &[]);
    assert_eq!(
        err(&[with("", 0.0, 20.0)]),
        "mit-library: a.vigil secondary[0].name must not be empty"
    );
    for start in [-1.0, f64::NAN] {
        assert_eq!(
            err(&[with("Vigilant", start, 20.0)]),
            "mit-library: a.vigil secondary[0].start offset must be >= 0"
        );
    }
    for duration in [0.0, -3.0, f64::NAN, f64::INFINITY] {
        assert_eq!(
            err(&[with("Vigilant", 0.0, duration)]),
            "mit-library: a.vigil secondary[0].duration_seconds must be > 0"
        );
    }
}

fn on_trigger(trigger: HitTrigger) -> SecondaryEffect {
    SecondaryEffect {
        start: EffectStart::OnTrigger {
            trigger,
            else_at_window_end: false,
        },
        ..SecondaryEffect::at_cast("Regen", EffectKind::Regen, 0.0, 15.0)
    }
}

#[test]
fn an_effect_that_starts_on_a_trigger_needs_what_the_trigger_reads() {
    let with = |trigger: HitTrigger| MitigationType {
        secondary: vec![on_trigger(trigger)],
        ..entry("a.earth")
    };
    ok(&[with(HitTrigger::HpLoss)], &[]);
    ok(&[with(HitTrigger::Hit)], &[]);
    ok(&[with(HitTrigger::HpBelow(50.0))], &[]);
    for percent in [0.0, 100.0, -5.0, f64::NAN] {
        assert_eq!(
            err(&[with(HitTrigger::HpAtOrBelow(percent))]),
            "mit-library: a.earth secondary[0] trigger percent must be between 0 and 100"
        );
    }
    for trigger in [HitTrigger::BarrierAbsorbed, HitTrigger::BarrierEnded] {
        assert_eq!(
            err(&[with(trigger)]),
            "mit-library: a.earth secondary[0] waits for a barrier but the entry has none"
        );
        let shielded = MitigationType {
            barrier: Some(Barrier::max_hp_pct(10.0)),
            ..with(trigger)
        };
        ok(&[shielded], &[]);
    }
}

#[test]
fn a_threshold_a_pending_heal_ends_on_must_be_a_percentage_of_one_slot() {
    let with = |ends_on: HitTrigger, affects: MitAffects| MitigationType {
        affects,
        secondary: vec![SecondaryEffect {
            ends_on: Some(ends_on),
            ..SecondaryEffect::at_cast("Heal", EffectKind::PendingHeal, 0.0, 45.0)
        }],
        ..entry("a.excog")
    };
    ok(
        &[with(HitTrigger::HpAtOrBelow(50.0), MitAffects::Target)],
        &[],
    );
    ok(&[with(HitTrigger::HpBelow(50.0), MitAffects::Self_)], &[]);
    assert_eq!(
        err(&[with(HitTrigger::Hit, MitAffects::Target)]),
        "mit-library: a.excog secondary[0].ends_on must be an HP threshold"
    );
    assert_eq!(
        err(&[with(HitTrigger::HpBelow(100.0), MitAffects::Target)]),
        "mit-library: a.excog secondary[0].ends_on percent must be between 0 and 100"
    );
    assert_eq!(
        err(&[with(HitTrigger::HpBelow(50.0), MitAffects::Party)]),
        "mit-library: a.excog secondary[0].ends_on needs an entry that reaches one slot"
    );
    let waiting = MitigationType {
        affects: MitAffects::Self_,
        secondary: vec![SecondaryEffect {
            ends_on: Some(HitTrigger::HpBelow(50.0)),
            ..on_trigger(HitTrigger::Hit)
        }],
        ..entry("a.excog")
    };
    assert_eq!(
        err(&[waiting]),
        "mit-library: a.excog secondary[0] cannot both wait for a trigger and end on a threshold"
    );
}

fn tengentsu() -> MitigationType {
    MitigationType {
        affects: MitAffects::Self_,
        ends_on: Some(HitTrigger::Hit),
        secondary: vec![SecondaryEffect {
            kind: EffectKind::Mitigation,
            mitigation_per_type: MitPerType::with_all(10.0),
            ..on_trigger(HitTrigger::Hit)
        }],
        duration_seconds: 4.0,
        mitigation_per_type: MitPerType::with_all(10.0),
        mechanic: Mechanic::Mit,
        ..entry("a.tengentsu")
    }
}

#[test]
fn a_window_that_ends_on_a_hit_and_a_percentage_that_starts_on_one_go_together() {
    ok(&[tengentsu()], &[]);
    let ends_on = |t| MitigationType {
        ends_on: Some(t),
        ..tengentsu()
    };
    assert_eq!(
        err(&[ends_on(HitTrigger::HpLoss)]),
        "mit-library: a.tengentsu ends_on must be a hit"
    );
    let no_end = MitigationType {
        ends_on: None,
        ..tengentsu()
    };
    assert_eq!(
        err(&[no_end]),
        "mit-library: a.tengentsu secondary[0] is a percentage, so it must start on a hit and the entry must end on a hit"
    );
    let mut on_hp_loss = tengentsu();
    on_hp_loss.secondary[0].start = EffectStart::OnTrigger {
        trigger: HitTrigger::HpLoss,
        else_at_window_end: false,
    };
    assert_eq!(
        err(&[on_hp_loss]),
        "mit-library: a.tengentsu secondary[0] is a percentage, so it must start on a hit and the entry must end on a hit"
    );
    let mut empty = tengentsu();
    empty.secondary[0].mitigation_per_type = MitPerType::NONE;
    assert_eq!(
        err(&[empty]),
        "mit-library: a.tengentsu secondary[0] percentages must lie in 0..=100 and not all be 0"
    );
    let mut too_much = tengentsu();
    too_much.secondary[0].mitigation_per_type = MitPerType::with_all(120.0);
    assert_eq!(
        err(&[too_much]),
        "mit-library: a.tengentsu secondary[0] percentages must lie in 0..=100 and not all be 0"
    );
    let mut stray = entry("a.stray");
    stray.secondary = vec![SecondaryEffect {
        mitigation_per_type: MitPerType::with_all(5.0),
        ..SecondaryEffect::at_cast("Regen", EffectKind::Regen, 0.0, 15.0)
    }];
    assert_eq!(
        err(&[stray]),
        "mit-library: a.stray secondary[0] carries percentages but is not a percentage effect"
    );
    let barrier_kind = MitigationType {
        secondary: vec![SecondaryEffect::at_cast(
            "Shield",
            EffectKind::Barrier,
            0.0,
            10.0,
        )],
        ..entry("a.kind")
    };
    assert_eq!(
        err(&[barrier_kind]),
        "mit-library: a.kind secondary[0].kind must be regen, pending_heal, window or mitigation"
    );
}

#[test]
fn a_hit_driven_window_must_not_feed_an_earlier_stage() {
    // Affects only its caster.
    for affects in [MitAffects::Party, MitAffects::Target] {
        let party = MitigationType {
            affects,
            ..tengentsu()
        };
        assert_eq!(
            err(&[party]),
            "mit-library: a.tengentsu ends its window on a hit, so it must affect only its caster"
        );
    }
    for (name, edit, role) in [
        (
            "heal modifier",
            Box::new(|m: &mut MitigationType| {
                m.heal_modifier = Some(HealModifier {
                    direction: HealDirection::Received,
                    pct: 10.0,
                    gcd_only: false,
                })
            }) as Box<Edit>,
            "a healing modifier or a max-HP increase",
        ),
        (
            "max HP",
            Box::new(|m: &mut MitigationType| m.max_hp_buff_pct = Some(10.0)),
            "a healing modifier or a max-HP increase",
        ),
    ] {
        let mut m = tengentsu();
        edit(&mut m);
        assert_eq!(
            err(&[m]),
            format!("mit-library: a.tengentsu ends its window in the damage walk, so it cannot have {role}"),
            "{name}"
        );
    }
    // Another entry reads its window.
    let other = |edit: &dyn Fn(&mut MitigationType)| {
        let mut o = entry("a.other");
        edit(&mut o);
        o
    };
    let cases: [(&str, Box<Edit>); 5] = [
        (
            "a form trigger",
            Box::new(|o| {
                o.forms = vec![form(FormRule::WhileActive("a.tengentsu".into()))];
            }),
        ),
        (
            "a lock source",
            Box::new(|o| o.locked_out_by = vec!["a.tengentsu".into()]),
        ),
        (
            "a parent of gated children",
            Box::new(|o| o.gated_by = Some("a.tengentsu".into())),
        ),
        (
            "dispelled by a consumes_many entry",
            Box::new(|o| o.consumes_many = Some(vec!["a.tengentsu".into()])),
        ),
        (
            "the gate of a conditional bonus",
            Box::new(|o| {
                o.conditional_bonus = Some(ConditionalBonus {
                    requires_active: vec!["a.tengentsu".into()],
                    mitigation_per_type: MitPerType::with_all(5.0),
                });
            }),
        ),
    ];
    for (role, edit) in &cases {
        assert_eq!(
            err(&[tengentsu(), other(edit.as_ref())]),
            format!("mit-library: a.tengentsu ends its window in the damage walk, so it cannot be {role}"),
            "{role}"
        );
    }
    // The entry that carries the extension is the extension target.
    let extended = MitigationType {
        extended_by: Some(WindowExtension {
            triggers: vec!["a.other".into()],
            seconds: 5.0,
            name: "More".into(),
        }),
        ..tengentsu()
    };
    assert_eq!(
        err(&[extended, entry("a.other")]),
        "mit-library: a.tengentsu ends its window in the damage walk, so it cannot be an extension target"
    );
}

// ─── Follow-ups and child timing ────────────────────────────────────────────

#[test]
fn the_child_flags_need_a_parent() {
    for (name, flagged) in [
        (
            "ends_parent",
            MitigationType {
                ends_parent: true,
                ..entry("a.child")
            },
        ),
        (
            "manual_child",
            MitigationType {
                manual_child: true,
                ..entry("a.child")
            },
        ),
        (
            "child_default_offset_seconds",
            MitigationType {
                child_default_offset_seconds: Some(5.0),
                ..entry("a.child")
            },
        ),
    ] {
        assert_eq!(
            err(&[flagged]),
            format!("mit-library: a.child {name} requires gated_by")
        );
    }
}

#[test]
fn a_default_child_offset_lies_inside_the_zone() {
    let child = |offset: f64, ends_parent: bool, manual: bool| {
        vec![
            entry("a.parent"),
            MitigationType {
                gated_by: Some("a.parent".into()),
                child_default_offset_seconds: Some(offset),
                ends_parent,
                manual_child: manual,
                ..entry("a.child")
            },
        ]
    };
    // The zone is the parent's 20 s: an ordinary child may sit up to 19 s in,
    // a follow-up up to 20 s.
    ok(&child(1.0, false, false), &[]);
    ok(&child(19.0, false, false), &[]);
    ok(&child(20.0, true, false), &[]);
    assert_eq!(
        err(&child(0.5, false, false)),
        "mit-library: a.child child_default_offset_seconds (0.5) must lie in [1, 19]"
    );
    assert_eq!(
        err(&child(20.0, false, false)),
        "mit-library: a.child child_default_offset_seconds (20) must lie in [1, 19]"
    );
    assert_eq!(
        err(&child(21.0, true, false)),
        "mit-library: a.child child_default_offset_seconds (21) must lie in [1, 20]"
    );
    assert_eq!(
        err(&child(5.0, false, true)),
        "mit-library: a.child child_default_offset_seconds is for a child that is created automatically, not a manual_child"
    );
    // An execution zone of the child's own is what counts.
    let mut short = child(5.0, false, false);
    short[1].execution_zone_seconds = Some(5.0);
    assert_eq!(
        err(&short),
        "mit-library: a.child child_default_offset_seconds (5) must lie in [1, 4]"
    );
}

// ─── Pool actions ───────────────────────────────────────────────────────────

#[test]
fn removing_pools_names_statuses_a_barrier_of_the_job_carries() {
    let carrier = MitigationType {
        barrier: Some(Barrier::potency(100.0).with_status(status("diagnosis", 4))),
        ..entry("a.diagnosis")
    };
    let remover = |keys: &[&str]| MitigationType {
        removes_pools: Some(RemovesPools {
            statuses: keys.iter().map(|k| (*k).to_string()).collect(),
        }),
        ..entry("a.pepsis")
    };
    ok(&[carrier.clone(), remover(&["diagnosis"])], &[]);
    assert_eq!(
        err(&[carrier.clone(), remover(&[])]),
        "mit-library: a.pepsis removes_pools.statuses must be non-empty"
    );
    assert_eq!(
        err(&[carrier.clone(), remover(&["gone"])]),
        "mit-library: a.pepsis removes_pools names status \"gone\" but no barrier of this job carries it"
    );
    // A status of another job's barrier does not count.
    let abroad = MitigationType {
        job: Job::WAR,
        barrier: Some(Barrier::max_hp_pct(10.0).with_status(status("diagnosis", 4))),
        ..carrier
    };
    assert_eq!(
        err(&[abroad, remover(&["diagnosis"])]),
        "mit-library: a.pepsis removes_pools names status \"diagnosis\" but no barrier of this job carries it"
    );
    // A type without an explicit status carries its group, else its id.
    let plain = MitigationType {
        barrier: Some(Barrier::potency(100.0)),
        non_stacking_group: Some("grouped".into()),
        ..entry("a.plain")
    };
    ok(&[plain.clone(), remover(&["grouped"])], &[]);
    ok(
        &[
            MitigationType {
                non_stacking_group: None,
                ..plain
            },
            remover(&["a.plain"]),
        ],
        &[],
    );
}

#[test]
fn spreading_a_pool_needs_a_target_and_a_status_the_job_carries() {
    let carrier = MitigationType {
        barrier: Some(Barrier::potency(100.0).with_status(status("galvanize", 23))),
        ..entry("a.adloquium")
    };
    let spreader = |affects: MitAffects, key: &str| MitigationType {
        affects,
        spreads_pool: Some(SpreadsPool {
            status: status(key, 23),
        }),
        ..entry("a.deployment")
    };
    ok(
        &[
            carrier.clone(),
            spreader(MitAffects::TargetOrSelf, "galvanize"),
        ],
        &[],
    );
    ok(
        &[carrier.clone(), spreader(MitAffects::Target, "galvanize")],
        &[],
    );
    assert_eq!(
        err(&[carrier.clone(), spreader(MitAffects::Party, "galvanize")]),
        "mit-library: a.deployment spreads_pool needs affects target or target_or_self"
    );
    assert_eq!(
        err(&[carrier, spreader(MitAffects::Target, "catalyze")]),
        "mit-library: a.deployment spreads_pool names status \"catalyze\" but no barrier of this job carries it"
    );
}

// ─── Evaluation order ───────────────────────────────────────────────────────

/// The entries that make `x` play `role` for another entry.
fn playing(role: &str, x: MitigationType) -> Vec<MitigationType> {
    let id = x.id.clone();
    let partner = entry("a.partner");
    let mut x = x;
    let partner = match role {
        "a prime source" => {
            x.primes = vec![prime(&["a.partner"], PrimeEffect::HealPct(10.0))];
            partner
        }
        "a prime target" => MitigationType {
            primes: vec![prime(&[&id], PrimeEffect::HealPct(10.0))],
            ..partner
        },
        "a form trigger" => MitigationType {
            forms: vec![form(FormRule::WhileActive(id.clone()))],
            ..partner
        },
        "a lock source" => MitigationType {
            locked_out_by: vec![id.clone()],
            ..partner
        },
        "an extension trigger" => MitigationType {
            extended_by: Some(extension(&[&id])),
            ..partner
        },
        "an extension target" => {
            x.extended_by = Some(extension(&["a.partner"]));
            partner
        }
        "a follow-up" => {
            x.gated_by = Some("a.partner".into());
            x.ends_parent = true;
            partner
        }
        "a parent of gated children" => {
            return vec![
                x,
                MitigationType {
                    gated_by: Some(id),
                    ..partner
                },
            ];
        }
        "the parent of a follow-up" => {
            return vec![
                x,
                MitigationType {
                    gated_by: Some(id),
                    ends_parent: true,
                    ..partner
                },
            ];
        }
        other => panic!("unknown role {other}"),
    };
    vec![x, partner]
}

#[test]
fn an_entry_that_consumes_cannot_feed_an_earlier_stage() {
    let consumer = || MitigationType {
        consumes: Some("a.coat".into()),
        ..entry("a.grassa")
    };
    let coat = entry("a.coat");
    let mut lib = vec![consumer(), coat.clone()];
    ok(&lib, &[]);
    for role in [
        "a prime source",
        "a prime target",
        "a form trigger",
        "a lock source",
        "an extension trigger",
        "a follow-up",
        "a parent of gated children",
    ] {
        lib = playing(role, consumer());
        lib.push(coat.clone());
        assert_eq!(
            err(&lib),
            format!("mit-library: a.grassa consumes another entry, so it cannot be {role}"),
            "{role}"
        );
    }
    let mut gaining = consumer();
    gaining.resource_effects = vec![effect("sch.flow", ResourceOp::Gain(1))];
    assert_eq!(
        err_with(&[gaining, coat], &[gauge("sch.flow", 3)]),
        "mit-library: a.grassa consumes another entry, so it cannot have resource effects"
    );
}

/// An entry that acts only after the damage walk, in each of the three ways.
fn late(id: &str) -> Vec<(MitigationType, Vec<MitigationType>)> {
    let carrier = MitigationType {
        barrier: Some(Barrier::potency(100.0).with_status(status("galvanize", 23))),
        ..entry("a.carrier")
    };
    let spreader = MitigationType {
        affects: MitAffects::Target,
        spreads_pool: Some(SpreadsPool {
            status: status("galvanize", 23),
        }),
        ..entry(id)
    };
    let remover = MitigationType {
        removes_pools: Some(RemovesPools {
            statuses: vec!["galvanize".into()],
        }),
        ..entry(id)
    };
    let counter_parent = MitigationType {
        hit_counter: Some(HitCounter {
            stacks: 5,
            min_interval_seconds: 1.0,
        }),
        ..entry("a.bell")
    };
    let follow_up = MitigationType {
        gated_by: Some("a.bell".into()),
        ..entry(id)
    };
    vec![
        (spreader, vec![carrier.clone()]),
        (remover, vec![carrier]),
        (follow_up, vec![counter_parent]),
    ]
}

#[test]
fn an_entry_that_acts_after_the_walk_has_no_numbers_of_its_own() {
    for (x, rest) in late("a.late") {
        let with = |f: &Edit| {
            let mut x = x.clone();
            f(&mut x);
            let mut lib = vec![x];
            lib.extend(rest.clone());
            lib
        };
        ok(&with(&|_| {}), &[]);
        let cases: [(&str, &Edit); 6] = [
            ("a barrier", &|m| m.barrier = Some(Barrier::potency(100.0))),
            ("percentage mitigation", &|m| {
                m.mitigation_per_type = MitPerType::with_all(10.0);
            }),
            ("percentage mitigation", &|m| m.tiers = Some(Vec::new())),
            ("a healing modifier", &|m| {
                m.heal_modifier = Some(HealModifier {
                    direction: HealDirection::Given,
                    pct: 10.0,
                    gcd_only: false,
                });
            }),
            ("a max-HP increase", &|m| m.max_hp_buff_pct = Some(10.0)),
            ("resource effects", &|m| {
                m.resource_effects = vec![effect("sch.flow", ResourceOp::Gain(1))];
            }),
        ];
        for (what, set) in cases {
            assert_eq!(
                err_with(&with(set), &[gauge("sch.flow", 3)]),
                format!(
                    "mit-library: a.late acts only after the damage walk, so it cannot have {what}"
                )
            );
        }
    }
}

#[test]
fn an_entry_that_acts_after_the_walk_feeds_no_earlier_stage() {
    for role in [
        "a prime source",
        "a form trigger",
        "a lock source",
        "an extension trigger",
    ] {
        for (x, rest) in late("a.late") {
            let mut lib = playing(role, x);
            lib.extend(rest);
            assert_eq!(
                err(&lib),
                format!(
                    "mit-library: a.late acts only after the damage walk, so it cannot be {role}"
                ),
                "{role}"
            );
        }
    }
}

#[test]
fn an_entry_that_ends_in_the_walk_feeds_no_earlier_stage() {
    let counter = || MitigationType {
        hit_counter: Some(HitCounter {
            stacks: 5,
            min_interval_seconds: 1.0,
        }),
        ..entry("a.bell")
    };
    let trigger = || MitigationType {
        death_trigger: Some(DeathTrigger {
            seconds: 10.0,
            name: "Walking Dead".into(),
        }),
        ..entry("a.bell")
    };
    for (x, what) in [
        (counter as fn() -> MitigationType, "counter"),
        (trigger, "trigger"),
    ] {
        ok(&[x()], &[]);
        for role in [
            "a prime source",
            "a form trigger",
            "a lock source",
            "an extension target",
        ] {
            assert_eq!(
                err(&playing(role, x())),
                format!(
                    "mit-library: a.bell ends its window in the damage walk, so it cannot be {role}"
                ),
                "{what}, {role}"
            );
        }
    }
}

#[test]
fn what_decides_a_window_must_not_be_held_dispelled_grouped_or_shielded() {
    let roles = [
        "a prime source",
        "a form trigger",
        "a lock source",
        "an extension target",
        "the parent of a follow-up",
    ];
    let problems: [(&str, &Edit); 4] = [
        ("be a held ability", &|m| {
            m.min_duration_seconds = Some(5.0);
        }),
        ("have a non_stacking_group", &|m| {
            m.non_stacking_group = Some("group".into());
        }),
        ("have a barrier", &|m| {
            m.barrier = Some(Barrier::max_hp_pct(10.0));
        }),
        ("be dispelled by a consumes_many entry", &|_| {}),
    ];
    for role in roles {
        ok(&playing(role, entry("a.x")), &[]);
        for (problem, set) in problems {
            let mut x = entry("a.x");
            set(&mut x);
            let mut lib = playing(role, x);
            if problem.starts_with("be dispelled") {
                lib.push(MitigationType {
                    consumes_many: Some(vec!["a.x".into()]),
                    ..entry("a.dispel")
                });
            }
            assert_eq!(
                err(&lib),
                format!("mit-library: a.x is {role}, so it cannot {problem}"),
                "{role}: {problem}"
            );
        }
    }
}

#[test]
fn an_extension_trigger_may_carry_a_barrier_or_be_held() {
    // Only the extended entry needs a window cast resolution alone decides.
    let mut trigger = shield("a.x");
    trigger.min_duration_seconds = Some(5.0);
    ok(&playing("an extension trigger", trigger), &[]);
}

// ─── Gauges ─────────────────────────────────────────────────────────────────

#[test]
fn a_gauge_table_entry_is_sane() {
    let flag = |max: u32| ResourceDef {
        display: GaugeDisplay::Flag {
            group: "cards".into(),
            letter: "A".into(),
        },
        ..gauge("sch.card", max)
    };
    let cases: Vec<(ResourceDef, &str)> = vec![
        (
            ResourceDef {
                job: Job::WAR,
                ..gauge("sch.flow", 3)
            },
            "mit-library: resource sch.flow id prefix does not match job WAR",
        ),
        (
            ResourceDef {
                name: String::new(),
                ..gauge("sch.flow", 3)
            },
            "mit-library: resource sch.flow name must not be empty",
        ),
        (
            gauge("sch.flow", 0),
            "mit-library: resource sch.flow max must be >= 1",
        ),
        (
            ResourceDef {
                start: 4,
                ..gauge("sch.flow", 3)
            },
            "mit-library: resource sch.flow start values must not exceed max (3)",
        ),
        (
            ResourceDef {
                start_alt: Some(4),
                ..gauge("sch.flow", 3)
            },
            "mit-library: resource sch.flow start values must not exceed max (3)",
        ),
        (
            ResourceDef {
                timer: Some(ResourceTimer {
                    every_seconds: 0.0,
                    amount: 1,
                    from_pull_only: false,
                }),
                ..gauge("sch.flow", 3)
            },
            "mit-library: resource sch.flow timer needs every_seconds > 0 and amount >= 1",
        ),
        (
            ResourceDef {
                timer: Some(ResourceTimer {
                    every_seconds: 20.0,
                    amount: 0,
                    from_pull_only: false,
                }),
                ..gauge("sch.flow", 3)
            },
            "mit-library: resource sch.flow timer needs every_seconds > 0 and amount >= 1",
        ),
        (
            gauge("sch.flow", 6),
            "mit-library: resource sch.flow pips display needs max <= 5",
        ),
        (
            flag(2),
            "mit-library: resource sch.card flag display needs max 1",
        ),
    ];
    for (def, msg) in cases {
        assert_eq!(err_with(&[], &[def]), msg);
    }
    ok(&[], &[gauge("sch.flow", 5), flag(1)]);
    assert_eq!(
        err_with(&[], &[gauge("sch.flow", 3), gauge("sch.flow", 3)]),
        "mit-library: resource sch.flow is defined twice"
    );
}

fn spending(op: ResourceOp) -> MitigationType {
    MitigationType {
        resource_effects: vec![effect("sch.flow", op)],
        ..entry("a.cast")
    }
}

#[test]
fn a_gauge_change_names_a_gauge_of_the_job_with_a_sane_amount() {
    let flow = [gauge("sch.flow", 3)];
    for op in [
        ResourceOp::Spend(3),
        ResourceOp::Gain(1),
        ResourceOp::Set(0),
        ResourceOp::Set(3),
    ] {
        ok(&[spending(op)], &flow);
    }
    let gone = MitigationType {
        resource_effects: vec![effect("sch.gone", ResourceOp::Spend(1))],
        ..entry("a.cast")
    };
    assert_eq!(
        err_with(&[gone], &flow),
        "mit-library: a.cast resource_effects references \"sch.gone\" but no such resource exists"
    );
    let abroad = MitigationType {
        job: Job::WAR,
        ..spending(ResourceOp::Spend(1))
    };
    assert_eq!(
        err_with(&[abroad], &flow),
        "mit-library: a.cast resource_effects uses \"sch.flow\", which belongs to another job"
    );
    for (op, n) in [
        (ResourceOp::Spend(0), 0),
        (ResourceOp::Spend(4), 4),
        (ResourceOp::Gain(0), 0),
    ] {
        assert_eq!(
            err_with(&[spending(op)], &flow),
            format!(
                "mit-library: a.cast resource_effects amount ({n}) on \"sch.flow\" must be in 1..=3"
            )
        );
    }
    assert_eq!(
        err_with(&[spending(ResourceOp::Set(4))], &flow),
        "mit-library: a.cast resource_effects sets \"sch.flow\" to 4, above its maximum 3"
    );
    let mut during = spending(ResourceOp::Gain(1));
    during.resource_effects[0].not_during = vec!["a.gone".into()];
    assert_eq!(
        err_with(&[during.clone()], &flow),
        "mit-library: a.cast resource_effects not_during references \"a.gone\" but no such entry exists"
    );
    during.resource_effects[0].not_during = vec!["a.blocker".into()];
    ok(&[during, entry("a.blocker")], &flow);
}

#[test]
fn a_forms_gauge_changes_are_checked_like_the_entrys() {
    let flow = [gauge("sch.flow", 3)];
    let with = |op: ResourceOp| MitigationType {
        forms: vec![MitForm {
            resource_effects: Some(vec![effect("sch.flow", op)]),
            ..form(FormRule::Alternate)
        }],
        ..entry("a.draw")
    };
    ok(&[with(ResourceOp::Set(1))], &flow);
    assert_eq!(
        err_with(&[with(ResourceOp::Set(9))], &flow),
        "mit-library: a.draw forms[0].resource_effects sets \"sch.flow\" to 9, above its maximum 3"
    );
}

#[test]
fn spending_an_amount_needs_an_amount_rule_and_back() {
    let flow = [counter("sch.flow", 100)];
    let rule = AmountRule {
        step: 10,
        min: 10,
        max: 100,
        default: 10,
    };
    let union = |rule: Option<AmountRule>| MitigationType {
        amount: rule,
        ..spending(ResourceOp::SpendAmount)
    };
    ok(&[union(Some(rule))], &flow);
    assert_eq!(
        err_with(&[union(None)], &flow),
        "mit-library: a.cast resource_effects spends an amount but the entry has no amount rule"
    );
    let idle = MitigationType {
        amount: Some(rule),
        ..entry("a.cast")
    };
    assert_eq!(
        err(&[idle]),
        "mit-library: a.cast an amount rule needs a resource effect that spends the amount"
    );
}

#[test]
fn an_amount_rule_is_consistent() {
    let flow = [counter("sch.flow", 100)];
    let with = |step: u32, min: u32, max: u32, default: u32| MitigationType {
        amount: Some(AmountRule {
            step,
            min,
            max,
            default,
        }),
        ..spending(ResourceOp::SpendAmount)
    };
    let cases = [
        (
            with(0, 10, 100, 10),
            "mit-library: a.cast amount.step must be >= 1",
        ),
        (
            with(10, 0, 100, 10),
            "mit-library: a.cast amount needs 1 <= min <= max (min 0, max 100)",
        ),
        (
            with(10, 50, 20, 50),
            "mit-library: a.cast amount needs 1 <= min <= max (min 50, max 20)",
        ),
        (
            with(10, 10, 100, 5),
            "mit-library: a.cast amount.default (5) must lie in [10, 100]",
        ),
        (
            with(10, 10, 100, 110),
            "mit-library: a.cast amount.default (110) must lie in [10, 100]",
        ),
        (
            with(10, 10, 100, 15),
            "mit-library: a.cast amount.min, max and default must be multiples of step (10)",
        ),
        (
            with(10, 15, 100, 20),
            "mit-library: a.cast amount.min, max and default must be multiples of step (10)",
        ),
    ];
    for (m, msg) in cases {
        assert_eq!(err_with(&[m], &flow), msg);
    }
}

#[test]
fn the_bundled_gauges_are_valid() {
    let all: Vec<ResourceDef> = Job::ALL
        .iter()
        .flat_map(|j| {
            crate::data::resources::resources_for_job(*j)
                .iter()
                .cloned()
        })
        .collect();
    ok(&[], &all);
}

#[test]
fn a_gauge_icon_is_an_asset_key() {
    for icon in ["", "Fey Union", "mits/fey_union", "fey_union.png"] {
        let def = ResourceDef {
            icon: icon.into(),
            ..gauge("sch.flow", 3)
        };
        assert_eq!(
            err_with(&[], &[def]),
            "mit-library: resource sch.flow icon must be an asset key of lowercase letters, digits and underscores"
        );
    }
}

#[test]
fn only_a_flag_can_be_required_and_a_draw_needs_a_required_card() {
    let card = |required: bool, draw: Option<DrawKind>, display: GaugeDisplay| ResourceDef {
        required,
        card_draw: draw,
        display,
        ..gauge("sch.card", 1)
    };
    let flag = || GaugeDisplay::Flag {
        group: "cards".into(),
        letter: "A".into(),
    };
    assert_eq!(
        err_with(&[], &[card(true, None, GaugeDisplay::Pips)]),
        "mit-library: resource sch.card can be required only with a flag display"
    );
    assert_eq!(
        err_with(&[], &[card(false, Some(DrawKind::Astral), flag())]),
        "mit-library: resource sch.card names a draw, so it must be required"
    );
    ok(&[], &[card(true, Some(DrawKind::Umbral), flag())]);
    ok(&[], &[card(true, None, flag())]);
}

#[test]
fn an_entry_cannot_be_held_have_a_child_and_take_a_target() {
    let parent = |affects: MitAffects, held: bool| {
        vec![
            MitigationType {
                affects,
                min_duration_seconds: held.then_some(5.0),
                ..entry("a.parent")
            },
            MitigationType {
                gated_by: Some("a.parent".into()),
                ..entry("a.child")
            },
        ]
    };
    assert_eq!(
        err(&parent(MitAffects::Target, true)),
        "mit-library: a.parent is held, has a child and takes a target: the three controls would overlap at the end of its bar"
    );
    assert_eq!(
        err(&parent(MitAffects::TargetOrSelf, true)),
        "mit-library: a.parent is held, has a child and takes a target: the three controls would overlap at the end of its bar"
    );
    // Any one fewer of the three is fine.
    ok(&parent(MitAffects::Party, true), &[]);
    ok(&parent(MitAffects::Target, false), &[]);
    ok(
        &[MitigationType {
            affects: MitAffects::Target,
            min_duration_seconds: Some(5.0),
            ..entry("a.alone")
        }],
        &[],
    );
}
