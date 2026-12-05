//! The detail of one mitigation (icon + name + Effect, the
//! `cd · duration · reaches` meta line, the derived and authored Reference notes), shared by
//! the Mitigation Reference modal and the Mit inspector.
//!
//! Entry:
//!
//! ```ignore
//! MitReferenceDetail::new(mit)            // modal row: head / meta / notes stacked with a .2rem gap
//! MitReferenceDetail::new(mit).block()    // inspector: plain block flow, no gap
//! ```
//!
//! The component is one column; `new` carries the modal's `0.2rem` gap, `block()` removes it.

use gpui::{
    canvas, div, fill, point, prelude::*, px, size, App, Bounds, ElementId, FontWeight, Hsla,
    IntoElement, RenderOnce, Window,
};
use gpui_component::tooltip::Tooltip;

use ffxiv_timeline_core::{
    data::{
        mit_library::{get_mit_by_id, get_shared_recast_partners},
        resources::resources_for_job,
    },
    domain::mit_reference::referenced_ids,
    domain::types::{
        format_mit_magnitude_for, mit_reaches_label, mit_reference_notes, MitAffects,
        MitigationType, ResolvedMitRefs,
    },
    util::format_number,
};

use crate::ui::{
    shared::MitIcon,
    theme::{self, rgb_hex},
};

/// The two non-obvious reaches words read bare without the cut global legend, so each
/// gets an inline tooltip.
fn reaches_tooltip(affects: MitAffects) -> Option<&'static str> {
    match affects {
        MitAffects::TargetOrSelf => Some("A single party member, the caster included"),
        MitAffects::BossDebuff => Some("Weakens the boss — all 8 slots benefit"),
        _ => None,
    }
}

#[derive(IntoElement)]
pub struct MitReferenceDetail {
    pub mit: MitigationType,
    gap_rem: f32,
    /// The caster's Strength: a tank's potency shield is then shown in HP.
    strength: Option<f64>,
}

impl MitReferenceDetail {
    pub fn new(mit: MitigationType) -> Self {
        Self {
            mit,
            gap_rem: 0.2,
            strength: None,
        }
    }

    /// Shows a tank's potency shield sized from this Strength.
    pub fn strength(mut self, strength: Option<f64>) -> Self {
        self.strength = strength;
        self
    }

    /// Plain block flow (as in the Mit inspector): no gap between the parts.
    pub fn block(mut self) -> Self {
        self.gap_rem = 0.0;
        self
    }
}

/// Dotted underline for a tooltip-bearing label: one 1px dot every 2px, 2px below the
/// baseline of the 0.78rem line box (baseline 13px, box 16px).
fn dotted_underline(color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<gpui::Pixels>, _, window, _| {
            let mut x = bounds.left();
            while x < bounds.right() {
                window.paint_quad(fill(
                    Bounds::new(point(x, bounds.top()), size(px(1.), px(1.))),
                    color,
                ));
                x += px(2.);
            }
        },
    )
    .absolute()
    .left_0()
    .right_0()
    .top(px(15.))
    .h(px(1.))
}

impl RenderOnce for MitReferenceDetail {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let mit = self.mit;
        let parent = mit.gated_by.as_deref().and_then(get_mit_by_id);
        let refs = ResolvedMitRefs {
            parent_name: parent.map(|p| p.name.clone()),
            recast_partners: Some(
                get_shared_recast_partners(&mit)
                    .iter()
                    .map(|m| m.name.clone())
                    .collect(),
            ),
            condition_names: Some(
                mit.conditional_bonus
                    .as_ref()
                    .map(|cb| {
                        cb.requires_active
                            .iter()
                            .filter_map(|id| get_mit_by_id(id).map(|m| m.name.clone()))
                            .collect()
                    })
                    .unwrap_or_default(),
            ),
            names: referenced_ids(&mit)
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
                .collect(),
        };
        let notes = mit_reference_notes(&mit, &refs);

        // Held abilities (min set) show a range; gated children omit the cd — they have
        // no own cooldown on the timeline (the "Cast inside …" note carries it) — and so
        // do entries without a cooldown (limit breaks). An entry with no duration or no
        // target leaves that part out instead of showing a zero or a dash.
        let mut meta_parts: Vec<String> = Vec::new();
        if mit.gated_by.is_none() && mit.cooldown_seconds != 0.0 {
            meta_parts.push(format!("{}s cd", format_number(mit.cooldown_seconds)));
        }
        match mit.min_duration_seconds {
            Some(min) => meta_parts.push(format!(
                "{}–{}s",
                format_number(min),
                format_number(mit.duration_seconds)
            )),
            None if mit.duration_seconds > 0.0 => {
                meta_parts.push(format!("{}s", format_number(mit.duration_seconds)))
            }
            None => {}
        }
        let meta_prefix = meta_parts.join(" · ");

        let head = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(theme::rem(0.5))
            .gap_y(theme::rem(0.15))
            .child(
                MitIcon::new(
                    (ElementId::from("mit-ref-icon"), mit.id.clone()),
                    mit.name.clone(),
                )
                .size(px(20.)),
            )
            .child(
                div()
                    .flex_1()
                    .text_color(rgb_hex(theme::TEXT))
                    .text_size(theme::rem(0.88))
                    .line_height(theme::line_height(0.0, 0.88))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(mit.name.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_right()
                    .text_color(rgb_hex(theme::MIT_EFFECT))
                    .text_size(theme::rem(0.82))
                    .line_height(theme::line_height(0.0, 0.82))
                    .child(format_mit_magnitude_for(&mit, self.strength)),
            );

        let reaches = (mit.affects != MitAffects::None_).then(|| {
            let label = mit_reaches_label(&mit);
            let span = div().relative().flex_none().child(div().child(label));
            match reaches_tooltip(mit.affects) {
                Some(title) => span
                    .id((ElementId::from("mit-ref-reaches"), mit.id.clone()))
                    .child(dotted_underline(rgb_hex(theme::TEXT_MUTED)))
                    .tooltip(move |window, cx| Tooltip::new(title).build(window, cx))
                    .into_any_element(),
                None => span.into_any_element(),
            }
        });
        let separator = (!meta_prefix.is_empty() && reaches.is_some()).then_some(" ·\u{a0}");
        let meta = div()
            .flex()
            .flex_wrap()
            .text_color(rgb_hex(theme::TEXT_MUTED))
            .text_size(theme::rem(0.78))
            .line_height(theme::line_height(0.0, 0.78))
            .child(meta_prefix)
            .children(separator)
            .children(reaches);

        let notes_list = (!notes.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap(theme::rem(0.1))
                .mt(theme::rem(0.1))
                .children(notes.into_iter().map(|note| {
                    div()
                        .relative()
                        .pl(theme::rem(1.0))
                        .text_color(rgb_hex(theme::TEXT_CAPTION))
                        .text_size(theme::rem(0.78))
                        .line_height(theme::line_height(1.35, 0.78))
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left(theme::rem(0.15))
                                .text_color(rgb_hex(theme::TEXT_DISABLED))
                                .child("└"),
                        )
                        .child(note)
                }))
        });

        div()
            .flex()
            .flex_col()
            .gap(theme::rem(self.gap_rem))
            .child(head)
            .child(meta)
            .children(notes_list)
    }
}
