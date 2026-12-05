//! Pure computations behind one canvas row per (player slot, mit type), split
//! into charge-rows.
//!
//! | Function | What |
//! |---|---|
//! | [`resolve_placement`] | the seam call: sub-lane placement with the library injected |
//! | [`sub_lane_min_height`] | `sub_lane_height * max(1, max_charges)` |
//! | [`legal_hover_sec`] | hover / click legality in `[start, duration]` |
//! | [`ghost_geometry`] | hover-ghost active + cooldown-tail widths |
//! | [`shared_cd_bands`] | shared-recast cooldown band geometry |
//! | [`damage_guide_left_px`] | boss-hit guide line x |
//! | [`next_cast_again_sec`] | the first second after a cast where the same lane can cast again |
//! | [`card_lane`], [`CardLane`] | a card's lane: the stretches it is in hand and why it is not |
//! | [`draw_ghost_label`] | what a Draw cast at a second would put in hand |
//!
//! Placing on click = `TimelineStore::add_mitigation_instance(MitInstanceInput {
//! type_id, player_slot_id, effect_time: raw, target_slot_ids: vec![], charge_row:
//! Some(row_index), .. })` when [`legal_hover_sec`] is `Some(raw)` (the view also
//! ignores pointer events that originate inside the target picker popover).
//! Hover/click `raw` comes from
//! `timeline_constants::snap_x_to_second`.

use std::collections::HashMap;

use super::first_draw::draw_kind_at;
use crate::data::mit_library::{get_mit_by_id, get_shared_recast_partners};
use crate::data::resources::resources_for_job;
use crate::domain::damage::MitInstanceState;
use crate::domain::evaluate_timeline::TimelineEvaluation;
use crate::domain::placement::{
    legal_row_placement, resolve_sub_lane_placement, SubLanePlacement, SubLanePlacementArgs,
};
use crate::domain::resources::{in_hand_spans, not_in_hand_message, HandCheck};
use crate::domain::types::{
    instance_active_duration_seconds, FormRule, Job, JobOrUnset, MitigationInstance,
    MitigationType, PlayerSlot, ResourceDef, ResourceOp, TimelineFile,
};

/// The legality rules (charge-row bucketing, effective-footprint blockers,
/// shared-recast partner windows) live in `domain::placement`; this pre-resolves the
/// library lookups (`get_shared_recast_partners` / `get_mit_by_id`, imported
/// directly) and returns the result.
pub fn resolve_placement(
    mit_type: &MitigationType,
    slot_id: &str,
    lane_instances: &[MitigationInstance],
    all_mits: &[MitigationInstance],
    mit_states: &HashMap<String, MitInstanceState>,
) -> SubLanePlacement {
    let partner_types = get_shared_recast_partners(mit_type);
    resolve_sub_lane_placement(&SubLanePlacementArgs {
        mit_type,
        slot_id,
        lane_instances,
        partner_types: &partner_types,
        all_mits,
        lookup_mit_type: &|id| get_mit_by_id(id),
        mit_states,
    })
}

/// Minimum height of the sub-lane: one `sub_lane_height` per charge-row.
pub fn sub_lane_min_height(sub_lane_height: f64, max_charges: u32) -> f64 {
    sub_lane_height * f64::from(max_charges.max(1))
}

/// Mits may sit anywhere in `[start_sec, lane_duration_sec]`: including the Pre-pull
/// section (`start_sec < 0`) when one exists. `Some(raw)` when placing at `raw` on
/// this charge-row is legal.
pub fn legal_hover_sec(
    placement: &SubLanePlacement,
    row_index: usize,
    raw: f64,
    start_sec: f64,
    lane_duration_sec: f64,
) -> Option<f64> {
    if raw < start_sec || raw > lane_duration_sec {
        return None;
    }
    legal_row_placement(placement, row_index, raw).then_some(raw)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GhostGeometry {
    pub active_px: f64,
    pub cooldown_tail_px: f64,
}

/// Ghost reflects what the bar will look like right after placement: held abilities
/// default to their `min_duration_seconds` floor (the user grows the bar with the
/// right-edge handle afterwards), every other ability uses its `duration_seconds`
/// directly. Both widths clip at the lane end; both are 0 with no hover.
pub fn ghost_geometry(
    mit_type: &MitigationType,
    hover_sec: Option<f64>,
    px_per_sec: f64,
    lane_duration_sec: f64,
) -> GhostGeometry {
    let Some(hover) = hover_sec else {
        return GhostGeometry {
            active_px: 0.0,
            cooldown_tail_px: 0.0,
        };
    };
    let default_active_sec = instance_active_duration_seconds(mit_type, None);
    let active_px = default_active_sec.min(lane_duration_sec - hover).max(0.0) * px_per_sec;
    let cooldown_tail_px = (mit_type.cooldown_seconds - default_active_sec)
        .min(lane_duration_sec - hover - default_active_sec)
        .max(0.0)
        * px_per_sec;
    GhostGeometry {
        active_px,
        cooldown_tail_px,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SharedCdBand {
    /// The partner instance id (view key `shared-cd-{id}`).
    pub instance_id: String,
    pub left_px: f64,
    pub width_px: f64,
}

/// Bands for each shared-recast partner's effective cooldown window, clipped to
/// `[start_sec, lane_duration_sec]`; empty-width bands are dropped.
pub fn shared_cd_bands(
    placement: &SubLanePlacement,
    start_sec: f64,
    lane_duration_sec: f64,
    px_per_sec: f64,
) -> Vec<SharedCdBand> {
    placement
        .partner_instances
        .iter()
        .zip(placement.partner_windows.iter())
        .filter_map(|(p, w)| {
            let left_sec = start_sec.max(w.start_sec);
            let width_sec = (w.end_sec.min(lane_duration_sec) - left_sec).max(0.0);
            (width_sec > 0.0).then(|| SharedCdBand {
                instance_id: p.id.clone(),
                left_px: (left_sec - start_sec) * px_per_sec,
                width_px: width_sec * px_per_sec,
            })
        })
        .collect()
}

/// x of a boss-hit guide line (also the hover ghost's left): `(t - start) * px/s`.
pub fn damage_guide_left_px(effect_time: f64, start_sec: f64, px_per_sec: f64) -> f64 {
    (effect_time - start_sec) * px_per_sec
}

/// The first whole second after `after_sec` (and up to `lane_end_sec`) where a new cast
/// of the lane can be made in charge row `row_index`: where the cast again button puts
/// the next cast. `None` when the rest of the lane has no room.
pub fn next_cast_again_sec(
    placement: &SubLanePlacement,
    row_index: usize,
    after_sec: f64,
    lane_end_sec: f64,
) -> Option<f64> {
    let mut sec = after_sec.floor() + 1.0;
    while sec <= lane_end_sec {
        if legal_row_placement(placement, row_index, sec) {
            return Some(sec);
        }
        sec += 1.0;
    }
    None
}

/// The gauge a cast spends that must be held for the cast to happen: the card an
/// Astrologian plays.
pub fn card_resource<'a>(ty: &MitigationType, defs: &'a [ResourceDef]) -> Option<&'a ResourceDef> {
    ty.resource_effects
        .iter()
        .filter(|e| matches!(e.op, ResourceOp::Spend(_) | ResourceOp::SpendAmount))
        .find_map(|e| defs.iter().find(|d| d.id == e.resource && d.required))
}

/// A lane that plays a card of one slot.
#[derive(Clone, Debug, PartialEq)]
pub struct CardLane {
    pub slot_index: usize,
    /// The id of the card's gauge.
    pub resource: String,
    pub card_name: String,
}

/// The card lane of `ty` on the roster slot at `slot_index`; `None` for a type that
/// plays no card.
pub fn card_lane(slot: &PlayerSlot, slot_index: usize, ty: &MitigationType) -> Option<CardLane> {
    let JobOrUnset::Job(job) = slot.job else {
        return None;
    };
    let def = card_resource(ty, resources_for_job(job))?;
    Some(CardLane {
        slot_index,
        resource: def.id.clone(),
        card_name: def.name.clone(),
    })
}

impl CardLane {
    /// The stretches, up to `lane_end_sec`, in which the card is in hand.
    pub fn hand_spans(
        &self,
        evaluation: &TimelineEvaluation,
        lane_end_sec: f64,
    ) -> Vec<(f64, f64)> {
        evaluation
            .gauges
            .track(self.slot_index, &self.resource)
            .map_or_else(Vec::new, |track| in_hand_spans(track, lane_end_sec))
    }

    /// Why the card cannot be played at `t`, in the words of the conflict; `None`
    /// when it is in hand.
    pub fn refusal(
        &self,
        timeline: &TimelineFile,
        evaluation: &TimelineEvaluation,
        t: f64,
    ) -> Option<String> {
        let lookup_mit_type = |id: &str| get_mit_by_id(id);
        let lookup_resources = |job: Job| resources_for_job(job);
        HandCheck {
            timeline,
            lookup_mit_type: &lookup_mit_type,
            lookup_resources: &lookup_resources,
            resolution: &evaluation.resolution,
            gauges: &evaluation.gauges,
            blocked: &evaluation.blocked_ids,
        }
        .refusal(self.slot_index, &self.resource, t)
        .map(|why| not_in_hand_message(&self.card_name, &why))
    }
}

/// For a Draw (a cast that alternates between two forms): the draw a cast at `t` would
/// be and the cards it puts in hand, "Umbral Draw: The Bole, The Ewer". `None` for any
/// other type.
pub fn draw_ghost_label(
    timeline: &TimelineFile,
    evaluation: &TimelineEvaluation,
    slot: &PlayerSlot,
    ty: &MitigationType,
    t: f64,
) -> Option<String> {
    let JobOrUnset::Job(job) = slot.job else {
        return None;
    };
    if !ty.forms.iter().any(|f| f.when == FormRule::Alternate) {
        return None;
    }
    let lookup_mit_type = |id: &str| get_mit_by_id(id);
    let kind = draw_kind_at(
        &timeline.mitigation_instances,
        &lookup_mit_type,
        &evaluation.resolution,
        &evaluation.blocked_ids,
        slot,
        t,
    );
    let cards: Vec<&str> = resources_for_job(job)
        .iter()
        .filter(|d| d.card_draw == Some(kind))
        .map(|d| d.name.as_str())
        .collect();
    Some(format!("{}: {}", kind.draw_name(), cards.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inst(id: &str, type_id: &str, t: f64, row: u32) -> MitigationInstance {
        MitigationInstance {
            id: id.into(),
            type_id: type_id.into(),
            player_slot_id: "s0".into(),
            effect_time: t,
            target_slot_ids: vec![],
            charge_row: Some(f64::from(row)),
            coverage_overrides: vec![],
            parent_instance_id: None,
            held_duration_seconds: None,
            end_after_seconds: None,
            only_slot_ids: None,
            crit: false,
            amount: None,
        }
    }

    fn lib(id: &str) -> &'static MitigationType {
        get_mit_by_id(id).expect("library mit")
    }

    fn placement_for(type_id: &str, mits: &[MitigationInstance]) -> SubLanePlacement {
        let lane: Vec<MitigationInstance> = mits
            .iter()
            .filter(|m| m.type_id == type_id)
            .cloned()
            .collect();
        resolve_placement(lib(type_id), "s0", &lane, mits, &HashMap::new())
    }

    #[test]
    fn hover_is_legal_only_in_free_in_range_slots() {
        let mits = [inst("a", "war.rampart", 10.0, 0)];
        let p = placement_for("war.rampart", &mits);
        // Blocked through 10 + 90.
        assert_eq!(legal_hover_sec(&p, 0, 50.0, 0.0, 600.0), None);
        assert_eq!(legal_hover_sec(&p, 0, 100.0, 0.0, 600.0), Some(100.0));
        assert_eq!(legal_hover_sec(&p, 0, 5.0, 0.0, 600.0), None); // overlaps footprint
                                                                   // Out of range: before start / after the end.
        assert_eq!(legal_hover_sec(&p, 0, -5.0, 0.0, 600.0), None);
        assert_eq!(legal_hover_sec(&p, 0, 601.0, 0.0, 600.0), None);
        // A pre-pull section opens negative times.
        let empty = placement_for("war.rampart", &[]);
        assert_eq!(legal_hover_sec(&empty, 0, -5.0, -15.0, 600.0), Some(-5.0));
    }

    #[test]
    fn ghost_clips_at_the_lane_end_and_uses_the_held_floor() {
        let rampart = lib("war.rampart"); // 20s active, 90s cd
        assert_eq!(
            ghost_geometry(rampart, None, 10.0, 600.0),
            GhostGeometry {
                active_px: 0.0,
                cooldown_tail_px: 0.0
            }
        );
        assert_eq!(
            ghost_geometry(rampart, Some(100.0), 10.0, 600.0),
            GhostGeometry {
                active_px: 200.0,
                cooldown_tail_px: 700.0
            }
        );
        // 5s left in the lane: active clips to 5s, nothing left for the tail.
        assert_eq!(
            ghost_geometry(rampart, Some(595.0), 10.0, 600.0),
            GhostGeometry {
                active_px: 50.0,
                cooldown_tail_px: 0.0
            }
        );
        // Held ability ghost shows the min-duration floor (5s), not the 23s max.
        let poa = lib("pld.passage_of_arms");
        assert_eq!(ghost_geometry(poa, Some(0.0), 10.0, 600.0).active_px, 50.0);
    }

    #[test]
    fn shared_recast_bands_are_clipped_and_empty_ones_dropped() {
        let mits = [inst("bw", "war.bloodwhetting", 10.0, 0)];
        let p = placement_for("war.nascent_flash", &mits);
        let bands = shared_cd_bands(&p, 0.0, 600.0, 10.0);
        assert_eq!(bands.len(), 1);
        assert_eq!(bands[0].instance_id, "bw");
        assert_eq!(bands[0].left_px, 100.0);
        assert!(bands[0].width_px > 0.0);
        // A lane that ends before the window starts has no visible band.
        assert!(shared_cd_bands(&p, 0.0, 10.0, 10.0).is_empty());
        // Clipped at the left by the lane start.
        let bands = shared_cd_bands(&p, 20.0, 600.0, 10.0);
        assert_eq!(bands[0].left_px, 0.0);
    }

    #[test]
    fn sub_lane_height_scales_with_charges() {
        assert_eq!(sub_lane_min_height(28.0, 0), 28.0);
        assert_eq!(sub_lane_min_height(28.0, 1), 28.0);
        assert_eq!(sub_lane_min_height(28.0, 2), 56.0);
        assert_eq!(damage_guide_left_px(30.0, -15.0, 10.0), 450.0);
    }
}
