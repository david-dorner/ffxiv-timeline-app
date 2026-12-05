//! Self-check rules for the cast-interaction data of library entries: barrier
//! statuses, renewals, critical and elapsed-scale barriers, forms, primes,
//! lockouts, window extensions, death triggers, hit counters, follow-ups, pool
//! actions, secondary effects and gauges.
//!
//! The rules do two jobs. They catch typos and impossible values, and they keep
//! the evaluation acyclic: an entry whose window or effect is only known after
//! another stage ran (a consume check, a damage walk) must not be something an
//! earlier stage depends on.

use std::collections::{HashMap, HashSet};

use crate::domain::types::{
    non_stacking_group, AmountRule, Barrier, BarrierKind, BarrierStatus, DamageType, EffectKind,
    EffectStart, FormBarrier, FormRule, GaugeDisplay, HitTrigger, Job, Mechanic, MitAffects,
    MitPerType, MitigationType, PrimeEffect, ResourceDef, ResourceEffect, ResourceOp,
    SecondaryEffect,
};

use super::{not_positive, validate_barrier};

/// Look-ups over the whole library, built once per validation.
struct Index<'a> {
    by_id: HashMap<&'a str, &'a MitigationType>,
    resources: HashMap<&'a str, &'a ResourceDef>,
    /// Ids that appear in some entry's `locked_out_by`.
    lock_sources: HashSet<&'a str>,
    /// Ids that appear in some entry's `WhileActive` form rule.
    form_triggers: HashSet<&'a str>,
    /// Ids that appear in some entry's `extended_by.triggers`.
    extension_triggers: HashSet<&'a str>,
    /// Ids that appear in some entry's prime `targets`.
    prime_targets: HashSet<&'a str>,
    /// Ids that appear in some entry's `consumes_many`.
    dispelled: HashSet<&'a str>,
    /// Ids that some entry's `conditional_bonus` requires to be active.
    bonus_gates: HashSet<&'a str>,
    /// Ids that some entry names in `gated_by`.
    parents: HashSet<&'a str>,
    /// Parents of a child that ends its parent's window.
    follow_up_parents: HashSet<&'a str>,
    /// Children that sit on an entry with a hit counter.
    hit_counter_followups: HashSet<&'a str>,
    /// (job, status key) of every barrier in the library, default keys included.
    statuses: HashSet<(Job, &'a str)>,
}

impl<'a> Index<'a> {
    fn new(library: &'a [MitigationType], resources: &'a [ResourceDef]) -> Index<'a> {
        let by_id: HashMap<&str, &MitigationType> =
            library.iter().map(|m| (m.id.as_str(), m)).collect();
        let mut index = Index {
            by_id,
            resources: resources.iter().map(|r| (r.id.as_str(), r)).collect(),
            lock_sources: HashSet::new(),
            form_triggers: HashSet::new(),
            extension_triggers: HashSet::new(),
            prime_targets: HashSet::new(),
            dispelled: HashSet::new(),
            bonus_gates: HashSet::new(),
            parents: HashSet::new(),
            follow_up_parents: HashSet::new(),
            hit_counter_followups: HashSet::new(),
            statuses: HashSet::new(),
        };
        for m in library {
            index
                .lock_sources
                .extend(m.locked_out_by.iter().map(String::as_str));
            for form in &m.forms {
                if let FormRule::WhileActive(id) = &form.when {
                    index.form_triggers.insert(id);
                }
            }
            if let Some(ext) = &m.extended_by {
                index
                    .extension_triggers
                    .extend(ext.triggers.iter().map(String::as_str));
            }
            for p in &m.primes {
                index
                    .prime_targets
                    .extend(p.targets.iter().map(String::as_str));
            }
            if let Some(many) = &m.consumes_many {
                index.dispelled.extend(many.iter().map(String::as_str));
            }
            if let Some(bonus) = &m.conditional_bonus {
                index
                    .bonus_gates
                    .extend(bonus.requires_active.iter().map(String::as_str));
            }
            if let Some(parent) = m.gated_by.as_deref() {
                index.parents.insert(parent);
                if m.ends_parent {
                    index.follow_up_parents.insert(parent);
                }
                if index
                    .by_id
                    .get(parent)
                    .is_some_and(|p| p.hit_counter.is_some())
                {
                    index.hit_counter_followups.insert(m.id.as_str());
                }
            }
            for (barrier, _) in barriers_of(m) {
                let key = barrier
                    .status
                    .as_ref()
                    .map_or_else(|| non_stacking_group(m), |s| s.key.as_str());
                index.statuses.insert((m.job, key));
                if let Some(extra) = barrier.crit.as_ref().and_then(|c| c.extra_status.as_ref()) {
                    index.statuses.insert((m.job, extra.key.as_str()));
                }
            }
        }
        index
    }

    /// The entry `id` that `mit` names in `what`, which must exist and belong to
    /// the same job (a cast interaction only ever links two casts of one slot).
    fn linked(&self, mit: &MitigationType, id: &str, what: &str) -> Result<(), String> {
        let Some(other) = self.by_id.get(id) else {
            return Err(format!(
                "mit-library: {} {what} references \"{id}\" but no such entry exists",
                mit.id
            ));
        };
        if other.job != mit.job {
            return Err(format!(
                "mit-library: {} {what} references \"{id}\", which belongs to another job",
                mit.id
            ));
        }
        Ok(())
    }
}

/// Every barrier of an entry with a label for messages: its own, then the
/// barriers its forms replace it with.
fn barriers_of(mit: &MitigationType) -> Vec<(&Barrier, String)> {
    let mut out = Vec::new();
    if let Some(b) = &mit.barrier {
        out.push((b, "barrier".to_string()));
    }
    for (i, form) in mit.forms.iter().enumerate() {
        if let FormBarrier::Replace(b) = &form.barrier {
            out.push((b.as_ref(), format!("forms[{i}].barrier")));
        }
    }
    out
}

/// Every rule in this file. `library` has already passed the older checks.
pub(super) fn validate_cast_data(
    library: &[MitigationType],
    resources: &[ResourceDef],
) -> Result<(), String> {
    validate_resource_table(resources)?;
    let index = Index::new(library, resources);
    for mit in library {
        for (barrier, at) in barriers_of(mit) {
            if at != "barrier" {
                validate_barrier(mit, barrier)?;
            }
            validate_barrier_extras(mit, barrier, &at)?;
        }
        validate_forms(mit, &index)?;
        validate_primes(mit, &index)?;
        validate_lockouts(mit, &index)?;
        validate_window_data(mit, &index)?;
        validate_child_flags(mit, &index)?;
        validate_pool_actions(mit, &index)?;
        validate_resource_use(mit, &index)?;
        validate_invulnerability(mit)?;
        validate_roles(mit, &index)?;
    }
    validate_status_identity(library)?;
    Ok(())
}

// ─── Statuses and barrier extras ────────────────────────────────────────────

/// Barrier rules beyond the sanity checks every barrier gets: statuses,
/// renewals, critical rules and elapsed scales.
fn validate_barrier_extras(
    mit: &MitigationType,
    barrier: &Barrier,
    at: &str,
) -> Result<(), String> {
    let id = &mit.id;
    for status in [
        barrier.status.as_ref(),
        barrier.crit.as_ref().and_then(|c| c.extra_status.as_ref()),
    ]
    .into_iter()
    .flatten()
    {
        if status.key.is_empty() || status.name.is_empty() {
            return Err(format!(
                "mit-library: {id} {at} status needs a key and a name"
            ));
        }
    }
    if let Some(r) = &barrier.renewals {
        if r.count < 1 {
            return Err(format!(
                "mit-library: {id} {at}.renewals.count must be >= 1"
            ));
        }
        if not_positive(mit.duration_seconds) {
            return Err(format!(
                "mit-library: {id} {at}.renewals requires a duration_seconds above 0"
            ));
        }
    }
    if barrier.crit.is_some() && barrier.kind != BarrierKind::Potency {
        return Err(format!(
            "mit-library: {id} {at}.crit requires a potency barrier"
        ));
    }
    if let Some(scale) = &barrier.elapsed_scale {
        if mit.gated_by.is_none() {
            return Err(format!(
                "mit-library: {id} {at}.elapsed_scale requires a gated child"
            ));
        }
        if barrier.kind != BarrierKind::MaxHpPct {
            return Err(format!(
                "mit-library: {id} {at}.elapsed_scale requires a max_hp_pct barrier"
            ));
        }
        if not_positive(scale.every_seconds) {
            return Err(format!(
                "mit-library: {id} {at}.elapsed_scale.every_seconds must be > 0"
            ));
        }
        if scale.values.len() < 2 {
            return Err(format!(
                "mit-library: {id} {at}.elapsed_scale needs at least two values"
            ));
        }
        if scale.values.iter().any(|v| not_positive(*v)) {
            return Err(format!(
                "mit-library: {id} {at}.elapsed_scale values must all be > 0"
            ));
        }
        if scale.values[0] != barrier.value {
            return Err(format!(
                "mit-library: {id} {at}.elapsed_scale first value ({}) must equal {at}.value ({})",
                scale.values[0], barrier.value
            ));
        }
    }
    Ok(())
}

/// Two statuses with the same key are the same status: they must agree in every field.
fn validate_status_identity(library: &[MitigationType]) -> Result<(), String> {
    let mut seen: HashMap<&str, (&str, &BarrierStatus)> = HashMap::new();
    for mit in library {
        let mut statuses: Vec<&BarrierStatus> = Vec::new();
        for (barrier, _) in barriers_of(mit) {
            statuses.extend(barrier.status.as_ref());
            statuses.extend(barrier.crit.as_ref().and_then(|c| c.extra_status.as_ref()));
        }
        statuses.extend(mit.spreads_pool.as_ref().map(|s| &s.status));
        for status in statuses {
            match seen.get(status.key.as_str()) {
                Some((first, known)) if *known != status => {
                    return Err(format!(
                        "mit-library: {} status \"{}\" differs from the same status on {first}",
                        mit.id, status.key
                    ));
                }
                Some(_) => {}
                None => {
                    seen.insert(&status.key, (&mit.id, status));
                }
            }
        }
    }
    Ok(())
}

// ─── Forms ──────────────────────────────────────────────────────────────────

fn validate_forms(mit: &MitigationType, index: &Index) -> Result<(), String> {
    let id = &mit.id;
    for (i, form) in mit.forms.iter().enumerate() {
        if form.name.is_empty() {
            return Err(format!(
                "mit-library: {id} forms[{i}].name must not be empty"
            ));
        }
        match &form.when {
            FormRule::WhileActive(trigger) => {
                index.linked(mit, trigger, &format!("forms[{i}] rule"))?;
            }
            FormRule::Alternate if mit.forms.len() > 1 => {
                return Err(format!(
                    "mit-library: {id} an alternating form must be the only form"
                ));
            }
            FormRule::Alternate => {}
        }
        if form.cooldown_seconds.is_some_and(not_positive) {
            return Err(format!(
                "mit-library: {id} forms[{i}].cooldown_seconds must be > 0 if present"
            ));
        }
    }
    Ok(())
}

// ─── Primes ─────────────────────────────────────────────────────────────────

fn validate_primes(mit: &MitigationType, index: &Index) -> Result<(), String> {
    let id = &mit.id;
    if mit.primes.is_empty() {
        return Ok(());
    }
    if not_positive(mit.duration_seconds) {
        return Err(format!(
            "mit-library: {id} a prime needs a duration_seconds above 0"
        ));
    }
    for (i, prime) in mit.primes.iter().enumerate() {
        if prime.targets.is_empty() {
            return Err(format!(
                "mit-library: {id} primes[{i}].targets must be non-empty"
            ));
        }
        for target in &prime.targets {
            index.linked(mit, target, &format!("primes[{i}]"))?;
            let ty = index.by_id[target.as_str()];
            let fits = match prime.effect {
                PrimeEffect::ForceCrit => ty.barrier.as_ref().is_some_and(|b| b.crit.is_some()),
                PrimeEffect::NoBarrier => ty.barrier.is_some(),
                PrimeEffect::FreeCost => spends(ty),
                PrimeEffect::HealPct(_) => true,
            };
            if !fits {
                return Err(format!(
                    "mit-library: {id} primes[{i}] targets \"{target}\", which has nothing for a {} prime to act on",
                    effect_name(prime.effect)
                ));
            }
        }
        if let PrimeEffect::HealPct(pct) = prime.effect {
            if not_positive(pct) {
                return Err(format!(
                    "mit-library: {id} primes[{i}] heal_pct must be > 0"
                ));
            }
        }
    }
    Ok(())
}

fn effect_name(effect: PrimeEffect) -> &'static str {
    match effect {
        PrimeEffect::ForceCrit => "force_crit",
        PrimeEffect::HealPct(_) => "heal_pct",
        PrimeEffect::NoBarrier => "no_barrier",
        PrimeEffect::FreeCost => "free_cost",
    }
}

/// Whether a cast of the type (in any form) spends a gauge.
fn spends(ty: &MitigationType) -> bool {
    effects_of(ty).any(|e| matches!(e.op, ResourceOp::Spend(_) | ResourceOp::SpendAmount))
}

/// Every resource effect of an entry, its forms' included.
fn effects_of(ty: &MitigationType) -> impl Iterator<Item = &ResourceEffect> {
    ty.resource_effects.iter().chain(
        ty.forms
            .iter()
            .filter_map(|f| f.resource_effects.as_deref())
            .flatten(),
    )
}

// ─── Lockouts ───────────────────────────────────────────────────────────────

fn validate_lockouts(mit: &MitigationType, index: &Index) -> Result<(), String> {
    for blocker in &mit.locked_out_by {
        index.linked(mit, blocker, "locked_out_by")?;
    }
    Ok(())
}

// ─── Window extension, death trigger, hit counter, secondary effects ──────────────────

fn validate_window_data(mit: &MitigationType, index: &Index) -> Result<(), String> {
    let id = &mit.id;
    if let Some(ext) = &mit.extended_by {
        if ext.triggers.is_empty() {
            return Err(format!(
                "mit-library: {id} extended_by.triggers must be non-empty"
            ));
        }
        for trigger in &ext.triggers {
            index.linked(mit, trigger, "extended_by")?;
        }
        if not_positive(ext.seconds) {
            return Err(format!("mit-library: {id} extended_by.seconds must be > 0"));
        }
        if ext.name.is_empty() {
            return Err(format!(
                "mit-library: {id} extended_by.name must not be empty"
            ));
        }
        if not_positive(mit.duration_seconds) {
            return Err(format!(
                "mit-library: {id} extended_by needs a duration_seconds above 0"
            ));
        }
    }
    if let Some(death) = &mit.death_trigger {
        if not_positive(death.seconds) {
            return Err(format!(
                "mit-library: {id} death_trigger.seconds must be > 0"
            ));
        }
        if death.name.is_empty() {
            return Err(format!(
                "mit-library: {id} death_trigger.name must not be empty"
            ));
        }
        if not_positive(mit.duration_seconds) {
            return Err(format!(
                "mit-library: {id} death_trigger needs a duration_seconds above 0"
            ));
        }
    }
    if let Some(counter) = &mit.hit_counter {
        if counter.stacks < 1 {
            return Err(format!("mit-library: {id} hit_counter.stacks must be >= 1"));
        }
        if !counter.min_interval_seconds.is_finite() || counter.min_interval_seconds < 0.0 {
            return Err(format!(
                "mit-library: {id} hit_counter.min_interval_seconds must be >= 0"
            ));
        }
        if not_positive(mit.duration_seconds) {
            return Err(format!(
                "mit-library: {id} hit_counter needs a duration_seconds above 0"
            ));
        }
    }
    if mit.ends_on.is_some_and(|t| t != HitTrigger::Hit) {
        return Err(format!("mit-library: {id} ends_on must be a hit"));
    }
    for (i, effect) in mit.secondary.iter().enumerate() {
        validate_secondary(mit, i, effect)?;
    }
    Ok(())
}

/// The shape of one secondary effect.
fn validate_secondary(
    mit: &MitigationType,
    i: usize,
    effect: &SecondaryEffect,
) -> Result<(), String> {
    let id = &mit.id;
    if effect.name.is_empty() {
        return Err(format!(
            "mit-library: {id} secondary[{i}].name must not be empty"
        ));
    }
    if not_positive(effect.duration_seconds) || !effect.duration_seconds.is_finite() {
        return Err(format!(
            "mit-library: {id} secondary[{i}].duration_seconds must be > 0"
        ));
    }
    if effect.kind == EffectKind::Barrier {
        return Err(format!(
            "mit-library: {id} secondary[{i}].kind must be regen, pending_heal, window or mitigation"
        ));
    }
    match effect.start {
        EffectStart::AtCast { offset_seconds } => {
            if !offset_seconds.is_finite() || offset_seconds < 0.0 {
                return Err(format!(
                    "mit-library: {id} secondary[{i}].start offset must be >= 0"
                ));
            }
        }
        EffectStart::OnTrigger { trigger, .. } => {
            let percent = match trigger {
                HitTrigger::HpAtOrBelow(p) | HitTrigger::HpBelow(p) => Some(p),
                _ => None,
            };
            if percent.is_some_and(|p| !(p > 0.0 && p < 100.0)) {
                return Err(format!(
                    "mit-library: {id} secondary[{i}] trigger percent must be between 0 and 100"
                ));
            }
            let needs_barrier = matches!(
                trigger,
                HitTrigger::BarrierAbsorbed | HitTrigger::BarrierEnded
            );
            if needs_barrier
                && mit.barrier.is_none()
                && mit
                    .forms
                    .iter()
                    .all(|f| !matches!(f.barrier, FormBarrier::Replace(_)))
            {
                return Err(format!(
                    "mit-library: {id} secondary[{i}] waits for a barrier but the entry has none"
                ));
            }
        }
    }
    if let Some(threshold) = effect.ends_on {
        let percent = match threshold {
            HitTrigger::HpAtOrBelow(p) | HitTrigger::HpBelow(p) => p,
            _ => {
                return Err(format!(
                    "mit-library: {id} secondary[{i}].ends_on must be an HP threshold"
                ));
            }
        };
        if !(percent > 0.0 && percent < 100.0) {
            return Err(format!(
                "mit-library: {id} secondary[{i}].ends_on percent must be between 0 and 100"
            ));
        }
        if effect.start.at_cast_offset().is_none() {
            return Err(format!(
                "mit-library: {id} secondary[{i}] cannot both wait for a trigger and end on a threshold"
            ));
        }
        if !matches!(
            mit.affects,
            MitAffects::Self_ | MitAffects::Target | MitAffects::TargetOrSelf
        ) {
            return Err(format!(
                "mit-library: {id} secondary[{i}].ends_on needs an entry that reaches one slot"
            ));
        }
    }
    let percent_set = effect.mitigation_per_type != MitPerType::NONE;
    if effect.kind == EffectKind::Mitigation {
        let on_hit = matches!(
            effect.start,
            EffectStart::OnTrigger {
                trigger: HitTrigger::Hit,
                else_at_window_end: false,
            }
        );
        if !on_hit || mit.ends_on != Some(HitTrigger::Hit) {
            return Err(format!(
                "mit-library: {id} secondary[{i}] is a percentage, so it must start on a hit and the entry must end on a hit"
            ));
        }
        if !effect.mitigation_per_type.has_nonzero_magnitude()
            || DamageType::ALL.iter().any(|dt| {
                let p = effect.mitigation_per_type.percent_for(*dt);
                !(0.0..=100.0).contains(&p)
            })
        {
            return Err(format!(
                "mit-library: {id} secondary[{i}] percentages must lie in 0..=100 and not all be 0"
            ));
        }
    } else if percent_set {
        return Err(format!(
            "mit-library: {id} secondary[{i}] carries percentages but is not a percentage effect"
        ));
    }
    Ok(())
}

// ─── Follow-ups and child timing ────────────────────────────────────────────

fn validate_child_flags(mit: &MitigationType, index: &Index) -> Result<(), String> {
    let id = &mit.id;
    // The bar's right end holds the hold handle, the add-child badge and the
    // target badge; an entry that needs all three would have them overlap.
    if mit.min_duration_seconds.is_some()
        && index.parents.contains(id.as_str())
        && matches!(mit.affects, MitAffects::Target | MitAffects::TargetOrSelf)
    {
        return Err(format!(
            "mit-library: {id} is held, has a child and takes a target: the three controls would overlap at the end of its bar"
        ));
    }
    let Some(parent) = mit.gated_by.as_deref() else {
        for (set, name) in [
            (mit.ends_parent, "ends_parent"),
            (mit.manual_child, "manual_child"),
            (
                mit.child_default_offset_seconds.is_some(),
                "child_default_offset_seconds",
            ),
        ] {
            if set {
                return Err(format!("mit-library: {id} {name} requires gated_by"));
            }
        }
        return Ok(());
    };
    let Some(offset) = mit.child_default_offset_seconds else {
        return Ok(());
    };
    if mit.manual_child {
        return Err(format!(
            "mit-library: {id} child_default_offset_seconds is for a child that is created automatically, not a manual_child"
        ));
    }
    let zone = mit
        .execution_zone_seconds
        .or_else(|| index.by_id.get(parent).map(|p| p.duration_seconds))
        .unwrap_or(0.0);
    // A follow-up may sit on the zone's last second; an ordinary child stops one short.
    let latest = if mit.ends_parent { zone } else { zone - 1.0 };
    if offset.is_nan() || offset < 1.0 || offset > latest {
        return Err(format!(
            "mit-library: {id} child_default_offset_seconds ({offset}) must lie in [1, {latest}]"
        ));
    }
    Ok(())
}

// ─── Pool actions ───────────────────────────────────────────────────────────

fn validate_pool_actions(mit: &MitigationType, index: &Index) -> Result<(), String> {
    let id = &mit.id;
    if let Some(removes) = &mit.removes_pools {
        if removes.statuses.is_empty() {
            return Err(format!(
                "mit-library: {id} removes_pools.statuses must be non-empty"
            ));
        }
        for key in &removes.statuses {
            if !index.statuses.contains(&(mit.job, key.as_str())) {
                return Err(format!(
                    "mit-library: {id} removes_pools names status \"{key}\" but no barrier of this job carries it"
                ));
            }
        }
    }
    if let Some(spreads) = &mit.spreads_pool {
        if !matches!(mit.affects, MitAffects::Target | MitAffects::TargetOrSelf) {
            return Err(format!(
                "mit-library: {id} spreads_pool needs affects target or target_or_self"
            ));
        }
        if !index
            .statuses
            .contains(&(mit.job, spreads.status.key.as_str()))
        {
            return Err(format!(
                "mit-library: {id} spreads_pool names status \"{}\" but no barrier of this job carries it",
                spreads.status.key
            ));
        }
    }
    Ok(())
}

// ─── Invulnerabilities ──────────────────────────────────────────────────────

/// An invulnerability takes 100% of every damage type, or is one only through
/// its death trigger.
fn validate_invulnerability(mit: &MitigationType) -> Result<(), String> {
    if mit.mechanic != Mechanic::Invuln || mit.death_trigger.is_some() {
        return Ok(());
    }
    let full = DamageType::ALL
        .iter()
        .all(|dt| mit.mitigation_per_type.percent_for(*dt) == 100.0);
    if full {
        Ok(())
    } else {
        Err(format!(
            "mit-library: {} an invulnerability needs 100% mitigation or a death trigger",
            mit.id
        ))
    }
}

// ─── Evaluation order ───────────────────────────────────────────────────────

/// A part an entry plays for other entries.
#[derive(Clone, Copy, PartialEq)]
enum Role {
    PrimeSource,
    PrimeTarget,
    FormTrigger,
    LockSource,
    ExtensionTrigger,
    ExtensionTarget,
    FollowUp,
    Parent,
    FollowUpParent,
    BonusGate,
    Dispelled,
}

impl Role {
    fn name(self) -> &'static str {
        match self {
            Role::PrimeSource => "a prime source",
            Role::PrimeTarget => "a prime target",
            Role::FormTrigger => "a form trigger",
            Role::LockSource => "a lock source",
            Role::ExtensionTrigger => "an extension trigger",
            Role::ExtensionTarget => "an extension target",
            Role::FollowUp => "a follow-up",
            Role::Parent => "a parent of gated children",
            Role::FollowUpParent => "the parent of a follow-up",
            Role::BonusGate => "the gate of a conditional bonus",
            Role::Dispelled => "dispelled by a consumes_many entry",
        }
    }
}

/// The roles one entry plays.
struct Roles(Vec<Role>);

impl Roles {
    fn of(mit: &MitigationType, index: &Index) -> Roles {
        let id = mit.id.as_str();
        let played = [
            (!mit.primes.is_empty(), Role::PrimeSource),
            (index.prime_targets.contains(id), Role::PrimeTarget),
            (index.form_triggers.contains(id), Role::FormTrigger),
            (index.lock_sources.contains(id), Role::LockSource),
            (
                index.extension_triggers.contains(id),
                Role::ExtensionTrigger,
            ),
            (mit.extended_by.is_some(), Role::ExtensionTarget),
            (mit.ends_parent, Role::FollowUp),
            (index.parents.contains(id), Role::Parent),
            (index.follow_up_parents.contains(id), Role::FollowUpParent),
            (index.bonus_gates.contains(id), Role::BonusGate),
            (index.dispelled.contains(id), Role::Dispelled),
        ];
        Roles(
            played
                .into_iter()
                .filter_map(|(on, role)| on.then_some(role))
                .collect(),
        )
    }

    /// The name of the first of `among` that the entry plays.
    fn first_of(&self, among: &[Role]) -> Option<&'static str> {
        among
            .iter()
            .find(|role| self.0.contains(role))
            .map(|role| role.name())
    }
}

/// What an entry may not do, so no stage of the evaluation depends on a later one.
fn validate_roles(mit: &MitigationType, index: &Index) -> Result<(), String> {
    let id = &mit.id;
    let roles = Roles::of(mit, index);

    // A consume can block the cast after cast resolution and the gauges ran.
    if mit.consumes.as_deref().is_some_and(|c| !c.is_empty()) {
        let first = roles.first_of(&[
            Role::PrimeSource,
            Role::PrimeTarget,
            Role::FormTrigger,
            Role::LockSource,
            Role::ExtensionTrigger,
            Role::FollowUp,
            Role::Parent,
        ]);
        if let Some(role) = first {
            return Err(format!(
                "mit-library: {id} consumes another entry, so it cannot be {role}"
            ));
        }
        if effects_of(mit).next().is_some() {
            return Err(format!(
                "mit-library: {id} consumes another entry, so it cannot have resource effects"
            ));
        }
    }

    // A pool action, or the follow-up of a hit counter, can be flagged only after
    // the walk: it must have done nothing the walk could have used.
    let flagged_late = mit.spreads_pool.is_some()
        || mit.removes_pools.is_some()
        || index.hit_counter_followups.contains(id.as_str());
    if flagged_late {
        if let Some(own) = own_effect(mit) {
            return Err(format!(
                "mit-library: {id} acts only after the damage walk, so it cannot have {own}"
            ));
        }
        let first = roles.first_of(&[
            Role::PrimeSource,
            Role::FormTrigger,
            Role::LockSource,
            Role::ExtensionTrigger,
        ]);
        if let Some(role) = first {
            return Err(format!(
                "mit-library: {id} acts only after the damage walk, so it cannot be {role}"
            ));
        }
    }

    // The end of the window is known only after the walk.
    if mit.hit_counter.is_some() || mit.death_trigger.is_some() {
        let first = roles.first_of(&[
            Role::PrimeSource,
            Role::FormTrigger,
            Role::LockSource,
            Role::ExtensionTarget,
        ]);
        if let Some(role) = first {
            return Err(format!(
                "mit-library: {id} ends its window in the damage walk, so it cannot be {role}"
            ));
        }
    }

    // A window that ends on the first hit, or a percentage that starts on one, is
    // known only after the walk: nothing an earlier stage reads may depend on it.
    let hit_driven = mit.ends_on.is_some()
        || mit
            .secondary
            .iter()
            .any(|e| e.kind == EffectKind::Mitigation);
    if hit_driven {
        if mit.affects != MitAffects::Self_ {
            return Err(format!(
                "mit-library: {id} ends its window on a hit, so it must affect only its caster"
            ));
        }
        let first = roles.first_of(&[
            Role::PrimeSource,
            Role::PrimeTarget,
            Role::FormTrigger,
            Role::LockSource,
            Role::ExtensionTrigger,
            Role::ExtensionTarget,
            Role::FollowUp,
            Role::Parent,
            Role::BonusGate,
            Role::Dispelled,
        ]);
        if let Some(role) = first {
            return Err(format!(
                "mit-library: {id} ends its window in the damage walk, so it cannot be {role}"
            ));
        }
        if mit.heal_modifier.is_some() || mit.max_hp_buff_pct.is_some() {
            return Err(format!(
                "mit-library: {id} ends its window in the damage walk, so it cannot have a healing modifier or a max-HP increase"
            ));
        }
    }

    // These must have a window that cast resolution alone decides.
    let first = roles.first_of(&[
        Role::PrimeSource,
        Role::FormTrigger,
        Role::LockSource,
        Role::ExtensionTarget,
        Role::FollowUpParent,
    ]);
    if let Some(role) = first {
        let problem = if mit.min_duration_seconds.is_some() {
            Some("be a held ability")
        } else if index.dispelled.contains(id.as_str()) {
            Some("be dispelled by a consumes_many entry")
        } else if mit.non_stacking_group.is_some() {
            Some("have a non_stacking_group")
        } else if mit.barrier.is_some() {
            Some("have a barrier")
        } else {
            None
        };
        if let Some(problem) = problem {
            return Err(format!(
                "mit-library: {id} is {role}, so it cannot {problem}"
            ));
        }
    }
    Ok(())
}

/// A numeric effect of an entry: a barrier, a percentage, a healing modifier, a
/// max-HP increase or a gauge change.
fn own_effect(mit: &MitigationType) -> Option<&'static str> {
    if mit.barrier.is_some() {
        Some("a barrier")
    } else if mit.mitigation_per_type.has_nonzero_magnitude()
        || mit.tiers.is_some()
        || mit.conditional_bonus.is_some()
    {
        Some("percentage mitigation")
    } else if mit.heal_modifier.is_some() {
        Some("a healing modifier")
    } else if mit.max_hp_buff_pct.is_some() {
        Some("a max-HP increase")
    } else if effects_of(mit).next().is_some() {
        Some("resource effects")
    } else {
        None
    }
}

// ─── Gauges ─────────────────────────────────────────────────────────────────

/// An entry's gauge changes and its `amount` rule.
fn validate_resource_use(mit: &MitigationType, index: &Index) -> Result<(), String> {
    let id = &mit.id;
    let lists = std::iter::once((
        mit.resource_effects.as_slice(),
        "resource_effects".to_string(),
    ))
    .chain(mit.forms.iter().enumerate().filter_map(|(i, f)| {
        f.resource_effects
            .as_deref()
            .map(|e| (e, format!("forms[{i}].resource_effects")))
    }));
    for (effects, at) in lists {
        for effect in effects {
            let Some(def) = index.resources.get(effect.resource.as_str()) else {
                return Err(format!(
                    "mit-library: {id} {at} references \"{}\" but no such resource exists",
                    effect.resource
                ));
            };
            if def.job != mit.job {
                return Err(format!(
                    "mit-library: {id} {at} uses \"{}\", which belongs to another job",
                    effect.resource
                ));
            }
            match effect.op {
                ResourceOp::Spend(n) | ResourceOp::Gain(n) if n < 1 || n > def.max => {
                    return Err(format!(
                        "mit-library: {id} {at} amount ({n}) on \"{}\" must be in 1..={}",
                        def.id, def.max
                    ));
                }
                ResourceOp::Set(n) if n > def.max => {
                    return Err(format!(
                        "mit-library: {id} {at} sets \"{}\" to {n}, above its maximum {}",
                        def.id, def.max
                    ));
                }
                ResourceOp::SpendAmount if mit.amount.is_none() => {
                    return Err(format!(
                        "mit-library: {id} {at} spends an amount but the entry has no amount rule"
                    ));
                }
                _ => {}
            }
            for during in &effect.not_during {
                index.linked(mit, during, &format!("{at} not_during"))?;
            }
        }
    }
    if let Some(rule) = &mit.amount {
        validate_amount_rule(id, rule)?;
        if !effects_of(mit).any(|e| e.op == ResourceOp::SpendAmount) {
            return Err(format!(
                "mit-library: {id} an amount rule needs a resource effect that spends the amount"
            ));
        }
    }
    Ok(())
}

fn validate_amount_rule(id: &str, rule: &AmountRule) -> Result<(), String> {
    if rule.step < 1 {
        return Err(format!("mit-library: {id} amount.step must be >= 1"));
    }
    if rule.min < 1 || rule.min > rule.max {
        return Err(format!(
            "mit-library: {id} amount needs 1 <= min <= max (min {}, max {})",
            rule.min, rule.max
        ));
    }
    if rule.default < rule.min || rule.default > rule.max {
        return Err(format!(
            "mit-library: {id} amount.default ({}) must lie in [{}, {}]",
            rule.default, rule.min, rule.max
        ));
    }
    if [rule.min, rule.max, rule.default]
        .iter()
        .any(|v| v % rule.step != 0)
    {
        return Err(format!(
            "mit-library: {id} amount.min, max and default must be multiples of step ({})",
            rule.step
        ));
    }
    Ok(())
}

/// Shape rules of the gauge table itself.
fn validate_resource_table(resources: &[ResourceDef]) -> Result<(), String> {
    let mut seen: HashSet<&str> = HashSet::new();
    for r in resources {
        let id = &r.id;
        if !seen.insert(id) {
            return Err(format!("mit-library: resource {id} is defined twice"));
        }
        if !id.starts_with(&format!("{}.", r.job.as_str().to_lowercase())) {
            return Err(format!(
                "mit-library: resource {id} id prefix does not match job {}",
                r.job.as_str()
            ));
        }
        if r.name.is_empty() {
            return Err(format!("mit-library: resource {id} name must not be empty"));
        }
        if r.max < 1 {
            return Err(format!("mit-library: resource {id} max must be >= 1"));
        }
        if r.start > r.max || r.start_alt.is_some_and(|s| s > r.max) {
            return Err(format!(
                "mit-library: resource {id} start values must not exceed max ({})",
                r.max
            ));
        }
        if let Some(t) = &r.timer {
            if not_positive(t.every_seconds) || t.amount < 1 {
                return Err(format!(
                    "mit-library: resource {id} timer needs every_seconds > 0 and amount >= 1"
                ));
            }
        }
        if r.icon.is_empty()
            || !r
                .icon
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            return Err(format!(
                "mit-library: resource {id} icon must be an asset key of lowercase letters, digits and underscores"
            ));
        }
        if r.required && !matches!(r.display, GaugeDisplay::Flag { .. }) {
            return Err(format!(
                "mit-library: resource {id} can be required only with a flag display"
            ));
        }
        if r.card_draw.is_some() && !r.required {
            return Err(format!(
                "mit-library: resource {id} names a draw, so it must be required"
            ));
        }
        match &r.display {
            GaugeDisplay::Pips if r.max > 5 => {
                return Err(format!(
                    "mit-library: resource {id} pips display needs max <= 5"
                ));
            }
            GaugeDisplay::Flag { .. } if r.max != 1 => {
                return Err(format!(
                    "mit-library: resource {id} flag display needs max 1"
                ));
            }
            _ => {}
        }
    }
    Ok(())
}
