//! Per-document data the lanes read every frame: damage marks, charge-row placement, gated
//! children and the resting bar extents.
//!
//! Everything here is a pure function of the document `Arc` (and, for the extents, of the
//! zoom), so it is built once per document and shared by every frame until the `Arc` changes.
//! Scrolling, hovering and dragging therefore never recompute it.

use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

use gpui::{App, Global};

use ffxiv_timeline_core::{
    data::mit_library::{get_mit_by_id, get_shared_recast_partners},
    domain::{
        evaluate_timeline::TimelineEvaluation,
        placement::{resolve_sub_lane_placement, SubLanePlacement, SubLanePlacementArgs},
        types::{MitigationInstance, MitigationType, PlayerSlot, TimelineFile},
    },
    logic::damage_chip::{player_damage_marks, DamageMark},
};

use super::{
    frame::CanvasFrame,
    mit_bar::{self, BarLayout},
};
use crate::app::state::AppState;

/// The zoom inputs a resting bar's extent depends on.
#[derive(Clone, Copy, PartialEq)]
struct ExtentKey {
    px_per_sec: u64,
    lane_duration_sec: u64,
    start_sec: u64,
}

impl ExtentKey {
    fn of(frame: &CanvasFrame) -> Self {
        Self {
            px_per_sec: frame.px_per_sec.to_bits(),
            lane_duration_sec: frame.lane_duration_sec.to_bits(),
            start_sec: frame.start_sec.to_bits(),
        }
    }
}

/// The resting layout of every bar of every charge-row of a lane, in row order.
pub type Layouts = Rc<Vec<Vec<Rc<BarLayout>>>>;

/// One (slot, mit type) sub-lane.
pub struct Lane {
    pub placement: Rc<SubLanePlacement>,
    /// `placement.rows`, shared with the bars of each row.
    pub rows: Vec<Rc<Vec<MitigationInstance>>>,
    /// `placement.partner_instances`, shared with the bars.
    pub partner_instances: Rc<Vec<MitigationInstance>>,
    layouts: RefCell<Option<(ExtentKey, Layouts)>>,
}

impl Lane {
    /// The resting layouts of the lane's bars at the zoom of `frame`.
    pub fn layouts(
        &self,
        frame: &CanvasFrame,
        ty: &'static MitigationType,
        timeline: &TimelineFile,
        evaluation: &TimelineEvaluation,
    ) -> Layouts {
        let key = ExtentKey::of(frame);
        if let Some((cached, layouts)) = self.layouts.borrow().as_ref() {
            if *cached == key {
                return layouts.clone();
            }
        }
        let layouts: Layouts = Rc::new(
            self.rows
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|inst| {
                            Rc::new(mit_bar::rest_layout(
                                frame,
                                inst,
                                ty,
                                &timeline.mitigation_instances,
                                &evaluation.per_instance,
                            ))
                        })
                        .collect()
                })
                .collect(),
        );
        *self.layouts.borrow_mut() = Some((key, layouts.clone()));
        layouts
    }
}

pub struct LaneModel {
    timeline: Arc<TimelineFile>,
    evaluation: Arc<TimelineEvaluation>,
    children_of: HashMap<String, Rc<Vec<MitigationInstance>>>,
    no_children: Rc<Vec<MitigationInstance>>,
    marks: RefCell<HashMap<usize, Rc<Vec<DamageMark>>>>,
    lanes: RefCell<HashMap<(String, String), Rc<Lane>>>,
}

impl LaneModel {
    fn build(timeline: Arc<TimelineFile>, evaluation: Arc<TimelineEvaluation>) -> Self {
        let mut grouped: HashMap<String, Vec<MitigationInstance>> = HashMap::new();
        for m in &timeline.mitigation_instances {
            if let Some(parent) = &m.parent_instance_id {
                grouped.entry(parent.clone()).or_default().push(m.clone());
            }
        }
        Self {
            children_of: grouped.into_iter().map(|(k, v)| (k, Rc::new(v))).collect(),
            no_children: Rc::new(Vec::new()),
            marks: RefCell::new(HashMap::new()),
            lanes: RefCell::new(HashMap::new()),
            timeline,
            evaluation,
        }
    }

    /// The model of the current document, built on the first call after the document changed.
    pub fn current(cx: &mut App) -> Option<Rc<LaneModel>> {
        let timeline = AppState::get(cx).read(cx).timeline()?;
        if let Some(model) = cx.default_global::<ModelCache>().0.as_ref() {
            if Arc::ptr_eq(&model.timeline, &timeline) {
                return Some(model.clone());
            }
        }
        let evaluation = AppState::get(cx).read(cx).evaluation();
        let model = Rc::new(LaneModel::build(timeline, evaluation));
        cx.default_global::<ModelCache>().0 = Some(model.clone());
        Some(model)
    }

    pub fn timeline(&self) -> &Arc<TimelineFile> {
        &self.timeline
    }

    pub fn evaluation(&self) -> &Arc<TimelineEvaluation> {
        &self.evaluation
    }

    /// The damage marks of the roster slot at `index`.
    pub fn marks(&self, index: usize) -> Rc<Vec<DamageMark>> {
        if let Some(marks) = self.marks.borrow().get(&index) {
            return marks.clone();
        }
        let marks = Rc::new(player_damage_marks(
            &self.evaluation.damage_by_time,
            index,
            &self.timeline.boss_ability_instances,
            self.timeline.roster.get(index).map(|s| s.id.as_str()),
        ));
        self.marks.borrow_mut().insert(index, marks.clone());
        marks
    }

    /// The placements gated on `parent_id` (the bar's auto-spawned children), in document order.
    pub fn children(&self, parent_id: &str) -> Rc<Vec<MitigationInstance>> {
        self.children_of
            .get(parent_id)
            .unwrap_or(&self.no_children)
            .clone()
    }

    /// The placement of one (slot, mit type) sub-lane.
    pub fn lane(&self, slot: &PlayerSlot, ty: &'static MitigationType) -> Rc<Lane> {
        let key = (slot.id.clone(), ty.id.clone());
        if let Some(lane) = self.lanes.borrow().get(&key) {
            return lane.clone();
        }
        let all_mits = &self.timeline.mitigation_instances;
        let instances: Vec<MitigationInstance> = all_mits
            .iter()
            .filter(|m| m.player_slot_id == slot.id && m.type_id == ty.id)
            .cloned()
            .collect();
        let partner_types = get_shared_recast_partners(ty);
        let placement = resolve_sub_lane_placement(&SubLanePlacementArgs {
            mit_type: ty,
            slot_id: &slot.id,
            lane_instances: &instances,
            partner_types: &partner_types,
            all_mits,
            lookup_mit_type: &|id| get_mit_by_id(id),
            mit_states: &self.evaluation.per_instance,
        });
        let lane = Rc::new(Lane {
            rows: placement.rows.iter().map(|r| Rc::new(r.clone())).collect(),
            partner_instances: Rc::new(placement.partner_instances.clone()),
            placement: Rc::new(placement),
            layouts: RefCell::new(None),
        });
        self.lanes.borrow_mut().insert(key, lane.clone());
        lane
    }
}

#[derive(Default)]
struct ModelCache(Option<Rc<LaneModel>>);
impl Global for ModelCache {}
