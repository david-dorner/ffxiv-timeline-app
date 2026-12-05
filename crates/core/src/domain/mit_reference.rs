//! The Mitigation Reference sentences for what a library entry does to other casts, to
//! gauges and to pools: statuses, renewals, critical casts, forms, primes, lockouts,
//! extensions, death triggers, hit counters, follow-ups, secondary effects, pool actions and gauge
//! effects. Called from [`super::types::mit_reference_notes`], which adds the
//! authored notes after them. Pure: the names of other entries and of gauges arrive in
//! [`ResolvedMitRefs::names`].

use super::barrier_size::{CRIT_HEAL_MULTIPLIER, TANK_POTENCY_FACTOR};
use super::types::{
    barrier_label, num, Barrier, BarrierKind, EffectKind, EffectStart, FormBarrier, FormRule,
    HitTrigger, MitPerType, MitigationType, PrimeEffect, ResolvedMitRefs, ResourceEffect,
    ResourceOp, SecondaryEffect,
};

/// "the arrow" from "ast.the_arrow": the readable form of an id nobody resolved.
fn words(id: &str) -> String {
    let tail = id.rsplit('.').next().unwrap_or(id);
    let spaced = tail.replace('_', " ");
    let mut out = String::with_capacity(spaced.len());
    let mut start = true;
    for c in spaced.chars() {
        if start {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
        start = c == ' ';
    }
    out
}

/// The name of an entry or gauge: the resolved one, else its id as words.
fn name_of(refs: &ResolvedMitRefs, id: &str) -> String {
    refs.names.get(id).cloned().unwrap_or_else(|| words(id))
}

/// `a`, `a or b`, `a, b or c`.
fn list_or(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} or {last}", init.join(", ")),
    }
}

fn names_of(refs: &ResolvedMitRefs, ids: &[String]) -> Vec<String> {
    ids.iter().map(|id| name_of(refs, id)).collect()
}

/// "10%" or "10% physical / 5% magical".
fn mit_percent_text(m: &MitPerType) -> String {
    if let Some(all) = m.all {
        return format!("{}%", num(all));
    }
    [
        (m.physical, "physical"),
        (m.magical, "magical"),
        (m.unaspected, "unaspected"),
    ]
    .iter()
    .filter_map(|(v, name)| v.map(|v| format!("{}% {name}", num(v))))
    .collect::<Vec<_>>()
    .join(" / ")
}

/// "falls to 50% or below" / "falls below 50%".
fn hp_words(trigger: HitTrigger) -> Option<String> {
    match trigger {
        HitTrigger::HpAtOrBelow(p) => Some(format!("falls to {}% or below", num(p))),
        HitTrigger::HpBelow(p) => Some(format!("falls below {}%", num(p))),
        _ => None,
    }
}

/// The sentences for one secondary effect.
fn secondary_notes(e: &SecondaryEffect, notes: &mut Vec<String>) {
    let (name, secs) = (&e.name, num(e.duration_seconds));
    match e.start {
        EffectStart::AtCast { offset_seconds } => match e.ends_on.and_then(hp_words) {
            Some(when) => {
                notes.push(format!(
                    "{name} resolves when HP {when}, or when it expires after {secs}s."
                ));
                notes.push(
                    "HP is checked only at boss hits: a player enters each hit at full HP unless that hit is marked as not fully healed, and the heal itself is not added to HP. An effect whose threshold is never reached still heals when it expires. Superbolide's drop to 50% HP does not trigger it (since patch 7.2)."
                        .to_string(),
                );
            }
            None => notes.push(format!(
                "{name}: {}s to {}s after the cast (shown, not counted).",
                num(offset_seconds),
                num(offset_seconds + e.duration_seconds)
            )),
        },
        EffectStart::OnTrigger {
            trigger,
            else_at_window_end,
        } => {
            let when = match trigger {
                HitTrigger::Hit => "when a hit lands".to_string(),
                HitTrigger::HpLoss => "when damage is taken (a hit that takes HP)".to_string(),
                HitTrigger::BarrierAbsorbed => "when the barrier is absorbed".to_string(),
                HitTrigger::BarrierEnded => "when the barrier ends".to_string(),
                hp => format!("when HP {}", hp_words(hp).unwrap_or_default()),
            };
            let mut line = format!("{name} starts {when} and lasts {secs}s.");
            if else_at_window_end {
                line.push_str(" Without one it starts when the effect ends.");
            }
            notes.push(line);
        }
    }
}

/// Ids whose names the notes of `mit` need: entries and gauges it refers to. The caller
/// resolves them into [`ResolvedMitRefs::names`].
pub fn referenced_ids(mit: &MitigationType) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for form in &mit.forms {
        if let FormRule::WhileActive(id) = &form.when {
            ids.push(id.clone());
        }
        for effects in form.resource_effects.iter() {
            ids.extend(effect_ids(effects));
        }
    }
    for prime in &mit.primes {
        ids.extend(prime.targets.iter().cloned());
    }
    ids.extend(mit.locked_out_by.iter().cloned());
    if let Some(ext) = &mit.extended_by {
        ids.extend(ext.triggers.iter().cloned());
    }
    ids.extend(effect_ids(&mit.resource_effects));
    ids.sort();
    ids.dedup();
    ids
}

fn effect_ids(effects: &[ResourceEffect]) -> Vec<String> {
    effects
        .iter()
        .flat_map(|e| std::iter::once(e.resource.clone()).chain(e.not_during.iter().cloned()))
        .collect()
}

/// "uses 1 Aetherflow, gives 10 Faerie Gauge (not while Dissipation is active)".
fn effects_text(refs: &ResolvedMitRefs, effects: &[ResourceEffect]) -> String {
    effects
        .iter()
        .map(|e| {
            let res = name_of(refs, &e.resource);
            let what = match e.op {
                ResourceOp::Spend(n) => format!("uses {n} {res}"),
                ResourceOp::SpendAmount => format!("uses the {res} chosen on the cast"),
                ResourceOp::Gain(n) => format!("gives {n} {res}"),
                ResourceOp::Set(v) => format!("sets {res} to {v}"),
            };
            if e.not_during.is_empty() {
                what
            } else {
                let during = list_or(&names_of(refs, &e.not_during));
                format!("{what} (not while {during} is active)")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn status_words(key: &str) -> String {
    key.split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn times(n: u8) -> String {
    match n {
        1 => "once".to_string(),
        2 => "twice".to_string(),
        n => format!("{n} times"),
    }
}

/// The unit a barrier's value is read in.
fn unit(b: &Barrier) -> &'static str {
    match b.kind {
        BarrierKind::MaxHpPct => "% of max HP",
        BarrierKind::Potency => " potency",
    }
}

/// The sentences about the shield beyond its size: its status, renewals, critical
/// cast and elapsed-time sizing.
pub(super) fn barrier_notes(mit: &MitigationType, refs: &ResolvedMitRefs) -> Vec<String> {
    let mut notes = Vec::new();
    let Some(b) = &mit.barrier else {
        return notes;
    };
    if let Some(potency) = b.tank_potency {
        notes.push(format!(
            "With a Strength on the slot: {} potency x Strength x {}. Without: {}% of max HP as an estimate.",
            num(potency),
            num(TANK_POTENCY_FACTOR),
            num(b.value)
        ));
    }
    if let Some(status) = &b.status {
        notes.push(format!(
            "Absorbs damage as {}, drain order {} (the lowest number first).",
            status.name, status.priority
        ));
        match status.slot.as_deref().filter(|s| !s.is_empty()) {
            Some(_) => notes.push(
                "Only one shield of this kind stands on a player: it replaces one of lower precedence, is not applied over one of higher precedence, and against an equal one only a larger shield replaces it."
                    .to_string(),
            ),
            None if mit.non_stacking_group.as_deref().is_none_or(str::is_empty) => notes.push(
                format!(
                    "A newer {} shield replaces the earlier one on the same player.",
                    status.name
                ),
            ),
            None => {}
        }
    }
    if let Some(r) = &b.renewals {
        notes.push(format!(
            "The shield comes back {} after it breaks while the effect lasts, at the size it had when cast.",
            times(r.count)
        ));
    }
    if let Some(crit) = &b.crit {
        let extra = crit.extra_status.as_ref().map_or(String::new(), |s| {
            format!(
                " and a second {} shield of the same size is added on a single target",
                s.name
            )
        });
        notes.push(format!(
            "When the cast is a critical heal (assumed in the inspector, or forced by another cast) the shield is {}x its size{extra}.",
            num(CRIT_HEAL_MULTIPLIER)
        ));
    }
    if let Some(scale) = &b.elapsed_scale {
        let since = refs
            .parent_name
            .as_deref()
            .unwrap_or("the cast it belongs to");
        let steps: Vec<String> = scale.values.iter().map(|v| num(*v)).collect();
        notes.push(format!(
            "Size steps with the time since {since}, every {}s: {}{}.",
            num(scale.every_seconds),
            steps.join(" / "),
            unit(b)
        ));
    }
    notes
}

/// The sentences about everything else the entry does to other casts, gauges and pools.
pub(super) fn interaction_notes(mit: &MitigationType, refs: &ResolvedMitRefs) -> Vec<String> {
    let mut notes = Vec::new();
    let parent = refs.parent_name.as_deref().unwrap_or("its parent");
    for form in &mit.forms {
        let mut detail = String::new();
        match &form.barrier {
            FormBarrier::Keep => {}
            FormBarrier::Remove => detail.push_str(", with no shield"),
            FormBarrier::Replace(b) => detail.push_str(&format!(", with a {}", barrier_label(b))),
        }
        if let Some(cd) = form.cooldown_seconds {
            detail.push_str(&format!(", {}s recast", num(cd)));
        }
        notes.push(match &form.when {
            FormRule::WhileActive(id) => format!(
                "While {} is active it becomes {}{detail}.",
                name_of(refs, id),
                form.name
            ),
            FormRule::Alternate => {
                format!("Every second cast becomes {}{detail}.", form.name)
            }
        });
    }
    for prime in &mit.primes {
        let targets = list_or(&names_of(refs, &prime.targets));
        let effect = match prime.effect {
            PrimeEffect::ForceCrit => "is a critical heal".to_string(),
            PrimeEffect::HealPct(p) => format!("heals {}% more", num(p)),
            PrimeEffect::NoBarrier => "creates no shield (it heals instead)".to_string(),
            PrimeEffect::FreeCost => "costs no gauge".to_string(),
        };
        let within = if mit.duration_seconds > 0.0 {
            format!("Within {}s, the", num(mit.duration_seconds))
        } else {
            "The".to_string()
        };
        let form = if prime.base_form_only {
            " (a cast that takes another form is not affected)"
        } else {
            ""
        };
        notes.push(format!(
            "{within} next {targets} {effect}{form}; that cast uses this up."
        ));
    }
    if !mit.locked_out_by.is_empty() {
        notes.push(format!(
            "Cannot be cast while {} is active.",
            list_or(&names_of(refs, &mit.locked_out_by))
        ));
    }
    if let Some(ext) = &mit.extended_by {
        notes.push(format!(
            "A cast of {} while it is active moves its end to {}s after that cast ({}).",
            list_or(&names_of(refs, &ext.triggers)),
            num(ext.seconds),
            ext.name
        ));
    }
    if let Some(d) = &mit.death_trigger {
        notes.push(format!(
            "A hit that would kill the caster during the effect starts {}: {}s in which the caster cannot die.",
            d.name,
            num(d.seconds)
        ));
    }
    if let Some(h) = &mit.hit_counter {
        let spacing = if h.min_interval_seconds > 0.0 {
            format!(
                " (a hit within {}s of the previous one does not count)",
                num(h.min_interval_seconds)
            )
        } else {
            String::new()
        };
        notes.push(format!(
            "{} stacks: each hit that takes HP from the caster uses one{spacing}, and the effect ends with the last.",
            h.stacks
        ));
    }
    if mit.ends_parent {
        notes.push(format!("Cast inside the effect, it ends {parent} at once."));
    }
    if mit.manual_child {
        notes.push(format!(
            "Added by hand; it is not created together with {parent}."
        ));
    }
    if let Some(offset) = mit.child_default_offset_seconds {
        notes.push(format!("Created {}s after {parent}.", num(offset)));
    }
    let authored = mit.reference_notes.as_deref().unwrap_or_default();
    if mit.ends_on == Some(HitTrigger::Hit) {
        for e in mit
            .secondary
            .iter()
            .filter(|e| e.kind == EffectKind::Mitigation)
        {
            notes.push(format!(
                "Applies to the next hit; that hit starts {}: {} for {}s.",
                e.name,
                mit_percent_text(&e.mitigation_per_type),
                num(e.duration_seconds)
            ));
        }
    }
    for e in mit
        .secondary
        .iter()
        .filter(|e| !authored.iter().any(|n| n.contains(&e.name)))
        .filter(|e| e.kind != EffectKind::Mitigation)
    {
        secondary_notes(e, &mut notes);
    }
    if let Some(r) = &mit.removes_pools {
        let kinds: Vec<String> = r.statuses.iter().map(|s| status_words(s)).collect();
        notes.push(format!(
            "Ends the caster's own {} shields on every player; it does nothing when there is none.",
            list_or(&kinds)
        ));
    }
    if let Some(s) = &mit.spreads_pool {
        notes.push(format!(
            "Takes the target's own {} shield over (what is left of it, for the time it has left) and puts it on every player; it does nothing if the target has none.",
            s.status.name
        ));
    }
    if !mit.resource_effects.is_empty() {
        notes.push(format!(
            "Gauge: {}.",
            effects_text(refs, &mit.resource_effects)
        ));
    }
    for form in &mit.forms {
        if let Some(effects) = form.resource_effects.as_ref().filter(|e| !e.is_empty()) {
            notes.push(format!(
                "{} gauge: {}.",
                form.name,
                effects_text(refs, effects)
            ));
        }
    }
    if let Some(a) = &mit.amount {
        notes.push(format!(
            "The amount is chosen on each cast, from {} to {} in steps of {} (default {}).",
            a.min, a.max, a.step, a.default
        ));
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::mit_library::{get_mit_by_id, mit_library};
    use crate::data::resources::resources_for_job;
    use crate::domain::types::mit_reference_notes;

    fn refs_for(mit: &MitigationType) -> ResolvedMitRefs {
        let names = referenced_ids(mit)
            .into_iter()
            .filter_map(|id| {
                let name = get_mit_by_id(&id).map(|m| m.name.clone()).or_else(|| {
                    resources_for_job(mit.job)
                        .iter()
                        .find(|r| r.id == id)
                        .map(|r| r.name.clone())
                })?;
                Some((id, name))
            })
            .collect();
        ResolvedMitRefs {
            parent_name: mit
                .gated_by
                .as_deref()
                .and_then(get_mit_by_id)
                .map(|p| p.name.clone()),
            names,
            ..Default::default()
        }
    }

    fn notes_of(id: &str) -> Vec<String> {
        let m = get_mit_by_id(id).unwrap_or_else(|| panic!("{id} is in the library"));
        let refs = refs_for(m);
        let mut n = barrier_notes(m, &refs);
        n.extend(interaction_notes(m, &refs));
        n
    }

    fn has(id: &str, line: &str) {
        let n = notes_of(id);
        assert!(n.iter().any(|l| l == line), "{id}: {line:?} not in {n:#?}");
    }

    #[test]
    fn a_shield_names_its_status_and_drain_order() {
        has(
            "sch.adloquium",
            "Absorbs damage as Galvanize, drain order 23 (the lowest number first).",
        );
    }

    #[test]
    fn a_slotted_shield_says_how_it_replaces() {
        assert!(notes_of("sge.eukrasian_diagnosis")
            .iter()
            .any(|l| l.starts_with("Only one shield of this kind stands on a player")));
    }

    #[test]
    fn renewals_say_how_many_times_and_at_what_size() {
        has(
            "sge.haima",
            "The shield comes back 5 times after it breaks while the effect lasts, at the size it had when cast.",
        );
    }

    #[test]
    fn a_critical_cast_says_its_size_and_the_extra_shield() {
        has(
            "sch.adloquium",
            "When the cast is a critical heal (assumed in the inspector, or forced by another cast) the shield is 1.6x its size and a second Catalyze shield of the same size is added on a single target.",
        );
    }

    #[test]
    fn an_elapsed_scale_lists_its_steps() {
        has(
            "dnc.improvised_finish",
            "Size steps with the time since Improvisation, every 3s: 5 / 6 / 7 / 8 / 10% of max HP.",
        );
    }

    #[test]
    fn a_form_says_when_it_applies_and_what_changes() {
        has(
            "sch.adloquium",
            "While Seraphism is active it becomes Manifestation, with a 648-potency shield.",
        );
        has(
            "sch.emergency_tactics",
            "While Seraphism is active it becomes Emergency Tactics (Seraphism), 1s recast.",
        );
        has("ast.draw", "Every second cast becomes Umbral Draw.");
    }

    #[test]
    fn gauge_effects_name_the_gauge_and_what_blocks_the_gain() {
        has(
            "sch.excogitation",
            "Gauge: uses 1 Aetherflow, gives 10 Faerie Gauge (not while Dissipation is active).",
        );
        has("sch.dissipation", "Gauge: sets Aetherflow to 3.");
        has(
            "sch.fey_union",
            "Gauge: uses the Faerie Gauge chosen on the cast.",
        );
        has(
            "sch.fey_union",
            "The amount is chosen on each cast, from 10 to 100 in steps of 10 (default 10).",
        );
    }

    #[test]
    fn primes_say_what_the_next_cast_does_and_that_it_is_used_up() {
        has(
            "sch.recitation",
            "Within 15s, the next Adloquium or Concitation is a critical heal (a cast that takes another form is not affected); that cast uses this up.",
        );
        has(
            "sge.zoe",
            "Within 30s, the next Eukrasian Diagnosis, Eukrasian Prognosis II or Pneuma heals 50% more; that cast uses this up.",
        );
        has(
            "sch.emergency_tactics",
            "Within 15s, the next Adloquium or Concitation creates no shield (it heals instead); that cast uses this up.",
        );
    }

    #[test]
    fn lockouts_and_extensions_name_the_other_casts() {
        has(
            "sch.seraphism",
            "Cannot be cast while Dissipation is active.",
        );
        has(
            "sch.dissipation",
            "Cannot be cast while Seraphism or Summon Seraph is active.",
        );
        has(
            "ast.horoscope",
            "A cast of Helios Conjunction or Helios while it is active moves its end to 30s after that cast (Horoscope Helios).",
        );
    }

    #[test]
    fn death_triggers_and_hit_counters_are_explained() {
        has(
            "drk.living_dead",
            "A hit that would kill the caster during the effect starts Walking Dead: 10s in which the caster cannot die.",
        );
        has(
            "whm.liturgy_of_the_bell",
            "5 stacks: each hit that takes HP from the caster uses one (a hit within 1s of the previous one does not count), and the effect ends with the last.",
        );
    }

    #[test]
    fn follow_ups_say_what_they_end_and_when_they_appear() {
        has(
            "whm.liturgy_end",
            "Cast inside the effect, it ends Liturgy of the Bell at once.",
        );
        has(
            "whm.liturgy_end",
            "Added by hand; it is not created together with Liturgy of the Bell.",
        );
        has("dnc.improvised_finish", "Created 15s after Improvisation.");
    }

    #[test]
    fn an_effect_that_starts_or_ends_on_an_event_says_so() {
        has(
            "mnk.riddle_of_earth",
            "Earth's Resolve starts when damage is taken (a hit that takes HP) and lasts 15s.",
        );
        has(
            "war.damnation",
            "Primeval Impulse starts when damage is taken (a hit that takes HP) and lasts 15s. Without one it starts when the effect ends.",
        );
        has(
            "rpr.arcane_crest",
            "Crest of Time Returned starts when the barrier is absorbed and lasts 15s.",
        );
        has(
            "gnb.heart_of_corundum",
            "Catharsis of Corundum resolves when HP falls to 50% or below, or when it expires after 20s.",
        );
        has(
            "drk.shadowed_vigil",
            "Vigilant resolves when HP falls below 50%, or when it expires after 20s.",
        );
    }

    #[test]
    fn secondary_effects_are_shown_not_counted() {
        has(
            "sch.seraphism",
            "Seraphism regen: 0s to 20s after the cast (shown, not counted).",
        );
    }

    #[test]
    fn a_secondary_effect_an_authored_note_already_names_is_not_repeated() {
        let n = notes_of("pld.holy_sheltron");
        assert!(
            !n.iter().any(|l| l.contains("shown, not counted")),
            "{n:#?}"
        );
    }

    #[test]
    fn pool_actions_say_what_they_touch() {
        has(
            "sge.pepsis",
            "Ends the caster's own Eukrasian Diagnosis or Eukrasian Prognosis shields on every player; it does nothing when there is none.",
        );
        has(
            "sch.deployment_tactics",
            "Takes the target's own Galvanize shield over (what is left of it, for the time it has left) and puts it on every player; it does nothing if the target has none.",
        );
    }

    #[test]
    fn an_id_without_a_name_reads_as_words() {
        assert_eq!(words("ast.the_arrow"), "The Arrow");
        assert_eq!(status_words("eukrasian_diagnosis"), "Eukrasian Diagnosis");
        let refs = ResolvedMitRefs::default();
        assert_eq!(name_of(&refs, "sch.aetherflow"), "Aetherflow");
    }

    #[test]
    fn no_note_repeats_an_authored_one() {
        for m in mit_library().iter() {
            let refs = refs_for(m);
            let all = mit_reference_notes(m, &refs);
            let mut seen = std::collections::HashSet::new();
            for l in &all {
                assert!(seen.insert(l.clone()), "{}: {l:?} is listed twice", m.id);
            }
        }
    }
}
