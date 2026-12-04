//! The data the Simple grid draws, computed from a timeline by the core `logic::simple_grid`
//! functions. No GPUI here: a plain snapshot, so the live grid and the Image Share's off-screen render use the same input.

use std::collections::HashSet;

use gpui::Hsla;

use ffxiv_timeline_core::{
    domain::types::{DamageType, JobOrUnset, TimelineFile},
    logic::ability_color::ability_text_color,
    logic::simple_grid::{
        build_chip_layout, build_render_items, cell_layout, compute_child_placement,
        displayed_slots, phase_head_text, place_for_cell, row_is_mitigation_free, sort_rows,
        CellNode, ChildPlacement, RenderItem,
    },
    prefs::ability_colors::{AbilityColorConfig, SurfacedScheme},
    util::js_number_to_string,
};

use crate::ui::theme;

/// One Slot column head.
#[derive(Clone, Debug, PartialEq)]
pub struct SlotHead {
    pub id: String,
    pub job: JobOrUnset,
    /// The slot's name label, or its job when it has none.
    pub label: String,
}

/// The boss ability type of a row.
#[derive(Clone, Debug, PartialEq)]
pub struct RowAbility {
    pub name: String,
    /// Raw `damage_type` (`magical`); the Type column capitalises it.
    pub damage_type: &'static str,
    /// `base_damage` as text.
    pub base_damage: String,
    /// Target-pattern colour of the Ability name, if configured.
    pub name_color: Option<Hsla>,
    /// Damage-type colour of the Type text, if configured.
    pub type_color: Option<Hsla>,
}

/// One boss ability instance row.
#[derive(Clone, Debug, PartialEq)]
pub struct GridRow {
    pub instance_id: String,
    /// Index in display order (zebra striping).
    pub row_index: usize,
    pub effect_time: f64,
    /// `"P{n}: "` or empty.
    pub phase_prefix: String,
    /// `None` when the type is gone (the cells show an em dash and `0`).
    pub ability: Option<RowAbility>,
    /// One node list per displayed slot, in slot order.
    pub cells: Vec<Vec<CellNode>>,
    /// No chip in any displayed slot (the Image Share can drop it).
    pub empty: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum GridItem {
    /// A phase header row: `P{n}: {name}`.
    Phase {
        text: String,
    },
    Hit(GridRow),
}

/// Everything the grid body shows.
#[derive(Clone, Debug, PartialEq)]
pub struct GridModel {
    pub slots: Vec<SlotHead>,
    pub items: Vec<GridItem>,
    /// Fight End: validates / clamps the Time cells.
    pub fight_duration: Option<f64>,
    /// The selected gated child's re-anchor targets (live grid only).
    pub placement: Option<ChildPlacement>,
}

/// The display options that are not part of the document.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayOptions {
    /// The Slot column width in px.
    pub column_width: f32,
    /// Mit icon size in px.
    pub icon_size: f32,
    /// Whether Coverage markers are shown.
    pub show_coverage_markers: bool,
}

impl GridModel {
    /// `hidden_slot_ids` hides roster slots (same semantics as the canvas lanes);
    /// `selected_mit_id` is the selected Mit instance (placement slots appear when it is a
    /// gated child); pass `None` for a render without selection.
    pub fn build(
        timeline: &TimelineFile,
        hidden_slot_ids: &HashSet<String>,
        show_coverage_markers: bool,
        selected_mit_id: Option<&str>,
        colors: &AbilityColorConfig,
    ) -> GridModel {
        let slots = displayed_slots(&timeline.roster, hidden_slot_ids);
        let sorted = sort_rows(&timeline.boss_ability_instances);
        let hit_times: Vec<f64> = sorted
            .iter()
            .map(|&i| timeline.boss_ability_instances[i].effect_time)
            .collect();
        let layout = build_chip_layout(&slots, &timeline.mitigation_instances, &hit_times);
        let fight = Some(timeline.metadata.fight_duration_sec);
        let placement = compute_child_placement(
            selected_mit_id,
            &timeline.mitigation_instances,
            &hit_times,
            fight,
            &layout.column_by_id,
        );
        let items = build_render_items(&timeline.boss_ability_instances, &sorted, &timeline.phases)
            .into_iter()
            .map(|item| match item {
                RenderItem::Phase { ordinal, name } => GridItem::Phase {
                    text: phase_head_text(ordinal, &name),
                },
                RenderItem::Hit {
                    source_index,
                    row_index,
                    phase_prefix,
                } => {
                    let inst = &timeline.boss_ability_instances[source_index];
                    let ability = timeline
                        .boss_ability_types
                        .iter()
                        .find(|t| t.id == inst.type_id)
                        .map(|t| RowAbility {
                            name: t.name.clone(),
                            damage_type: damage_type_text(t.damage_type),
                            base_damage: js_number_to_string(t.base_damage),
                            name_color: ability_text_color(
                                t.damage_type,
                                t.target_pattern,
                                SurfacedScheme::TargetPattern,
                                colors,
                            )
                            .and_then(theme::parse_hex_color),
                            type_color: ability_text_color(
                                t.damage_type,
                                t.target_pattern,
                                SurfacedScheme::DamageType,
                                colors,
                            )
                            .and_then(theme::parse_hex_color),
                        });
                    let cells = slots
                        .iter()
                        .map(|slot| {
                            let chips = layout.chips(&slot.id, row_index).unwrap_or(&[]);
                            let place = place_for_cell(placement.as_ref(), &slot.id, row_index);
                            cell_layout(chips, place, show_coverage_markers)
                        })
                        .collect();
                    GridItem::Hit(GridRow {
                        instance_id: inst.id.clone(),
                        row_index,
                        effect_time: inst.effect_time,
                        phase_prefix,
                        ability,
                        cells,
                        empty: row_is_mitigation_free(
                            &slots,
                            &layout,
                            row_index,
                            show_coverage_markers,
                        ),
                    })
                }
            })
            .collect();
        GridModel {
            slots: slots
                .iter()
                .map(|s| SlotHead {
                    id: s.id.clone(),
                    job: s.job,
                    label: s
                        .name_label
                        .clone()
                        .unwrap_or_else(|| s.job.as_str().to_string()),
                })
                .collect(),
            items,
            fight_duration: fight,
            placement,
        }
    }
}

fn damage_type_text(t: DamageType) -> &'static str {
    match t {
        DamageType::Magical => "magical",
        DamageType::Physical => "physical",
        DamageType::Unaspected => "unaspected",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxiv_timeline_core::{
        domain::types::{BossAbilityInstance, BossAbilityType, Phase, TargetPattern},
        persistence::serialize::new_timeline,
    };

    fn boss_type(id: &str, name: &str) -> BossAbilityType {
        BossAbilityType {
            id: id.into(),
            name: name.into(),
            base_damage: 62000.0,
            damage_type: DamageType::Magical,
            target_pattern: TargetPattern::Raidwide,
            boss_targetable: true,
            description: None,
        }
    }

    fn boss_instance(id: &str, type_id: &str, t: f64) -> BossAbilityInstance {
        BossAbilityInstance {
            id: id.into(),
            type_id: type_id.into(),
            effect_time: t,
            target_slot_ids: Vec::new(),
            no_full_heal_slot_ids: Vec::new(),
            observed_damage: Vec::new(),
        }
    }

    #[test]
    fn rows_sort_by_time_with_phase_headers_and_prefixes() {
        let mut tl = new_timeline("t");
        tl.boss_ability_types = vec![boss_type("ty", "Void Cleave")];
        tl.boss_ability_instances = vec![
            boss_instance("late", "ty", 90.0),
            boss_instance("early", "ty", 10.0),
        ];
        tl.phases = vec![
            Phase {
                id: "p1".into(),
                start_time: 0.0,
                name: "Opener".into(),
            },
            Phase {
                id: "p2".into(),
                start_time: 60.0,
                name: "Adds".into(),
            },
        ];
        let model = GridModel::build(
            &tl,
            &HashSet::new(),
            true,
            None,
            &AbilityColorConfig::default(),
        );
        let kinds: Vec<String> = model
            .items
            .iter()
            .map(|i| match i {
                GridItem::Phase { text } => text.clone(),
                GridItem::Hit(r) => format!("{}{}", r.phase_prefix, r.instance_id),
            })
            .collect();
        assert_eq!(kinds, ["P1: Opener", "P1: early", "P2: Adds", "P2: late"]);
        assert_eq!(model.slots.len(), 8);
        assert!(matches!(&model.items[1], GridItem::Hit(r) if r.empty && r.cells.len() == 8));
    }

    #[test]
    fn hidden_slots_are_dropped_and_missing_types_have_no_ability() {
        let mut tl = new_timeline("t");
        tl.boss_ability_instances = vec![boss_instance("a", "gone", 5.0)];
        let hidden: HashSet<String> = [tl.roster[0].id.clone()].into();
        let model = GridModel::build(&tl, &hidden, true, None, &AbilityColorConfig::default());
        assert_eq!(model.slots.len(), 7);
        let GridItem::Hit(row) = &model.items[0] else {
            panic!("a hit row");
        };
        assert!(row.ability.is_none());
        assert_eq!(row.cells.len(), 7);
    }
}
