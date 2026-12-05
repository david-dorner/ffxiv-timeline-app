//! The stacked HP/shield chip at a boss hit (click toggles the Full heal flag). Called by
//! `player_lane.rs`.
//!
//! The chip is a 64 x 18px button centred on the hit's effect time:
//! green carried HP, white missing HP (pink when lethal), an orange barrier overlay and the
//! damage number on top; border colour by variant, a violet ring + glow when the slot carries
//! its HP (no Full heal). All fractions, titles and labels come from `logic::damage_chip`.

use gpui::{
    div, point, prelude::*, px, relative, App, BoxShadow, FontWeight, Hsla, IntoElement,
    RenderOnce, SharedString, Window,
};
use gpui_component::tooltip::Tooltip;

use ffxiv_timeline_core::logic::{
    damage_chip::{
        chip_fractions, chip_left_px, chip_title, chip_variant, format_damage, ChipVariant,
        DamageMark,
    },
    timeline_constants::CHIP_BAR_PX,
};

use super::{mit_bar::SNAP_UP, palette::chip};
use crate::{
    app::state::AppState,
    ui::{
        focus::offset_outline,
        theme::{self, rgb_hex, rgba_hex},
    },
};

/// Chip height in px.
pub const CHIP_HEIGHT: f32 = 18.0;
/// Chip corner radius in px.
const CHIP_RADIUS: f32 = 3.0;

#[derive(IntoElement)]
pub struct DamageChip {
    pub mark: DamageMark,
    pub slot_id: String,
    pub px_per_sec: f64,
    pub start_sec: f64,
}

impl DamageChip {
    pub fn new(mark: DamageMark, slot_id: String, px_per_sec: f64, start_sec: f64) -> Self {
        Self {
            mark,
            slot_id,
            px_per_sec,
            start_sec,
        }
    }
}

fn shadow(color: Hsla, blur: f32, spread: f32) -> BoxShadow {
    BoxShadow {
        color,
        offset: point(px(0.0), px(0.0)),
        blur_radius: px(blur),
        spread_radius: px(spread),
        inset: false,
    }
}

impl RenderOnce for DamageChip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let _perf = crate::ui::perf::scope("DamageChip");
        let mark = self.mark;
        let variant = chip_variant(&mark);
        let fractions = chip_fractions(&mark);
        let border = match variant {
            ChipVariant::Zero => chip::BORDER_ZERO,
            ChipVariant::Lethal => chip::BORDER_LETHAL,
            ChipVariant::Normal => chip::BORDER,
        };
        let missing = if variant == ChipVariant::Lethal {
            chip::MISSING_LETHAL
        } else {
            chip::MISSING
        };
        let left =
            chip_left_px(&mark, self.start_sec, self.px_per_sec) as f32 - CHIP_BAR_PX as f32 / 2.0;
        let title: SharedString = chip_title(&mark).into();
        let label = format_damage(mark.damage);

        let id = SharedString::from(format!("damage-chip-{}-{}", self.slot_id, mark.id));
        let focus = window
            .use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let focused = focus.is_focused(window) && window.last_input_was_keyboard();

        let toggle = {
            let slot_id = self.slot_id.clone();
            let effect_time = mark.effect_time;
            move |cx: &mut App| {
                AppState::get(cx).update(cx, |s, cx| {
                    s.edit(cx, |store, _| {
                        store.toggle_chip_no_full_heal(effect_time, &slot_id)
                    });
                });
            }
        };
        let toggle_key = toggle.clone();

        // Segments are percentage fills of the 62px padding box; the border is painted last,
        // over the fills, so the rounded corners stay crisp.
        let mut segments = div()
            .absolute()
            .top(px(1.0))
            .left(px(1.0))
            .right(px(1.0))
            .bottom(px(1.0))
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(relative(fractions.hp.clamp(0.0, 1.0) as f32))
                    .bg(rgb_hex(chip::HP)),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right_0()
                    .w(relative(fractions.missing.clamp(0.0, 1.0) as f32))
                    .bg(rgb_hex(missing)),
            );
        if fractions.shield > 0.0 {
            segments = segments.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(relative(fractions.shield.clamp(0.0, 1.0) as f32))
                    .bg(rgb_hex(chip::SHIELD))
                    .opacity(0.92),
            );
        }
        segments = segments.child(
            div()
                .absolute()
                .left(px(1.0))
                .right(px(-1.0))
                .top(px(-1.0))
                .bottom(px(1.0))
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb_hex(chip::TEXT))
                .text_size(theme::rem(0.7))
                .line_height(theme::line_height(1.0, 0.7))
                .font_weight(FontWeight::EXTRA_BOLD)
                .whitespace_nowrap()
                .child(label),
        );

        div()
            .id(id)
            .track_focus(&focus.tab_stop(true))
            .absolute()
            .left(px(left))
            .top(relative(0.5))
            .mt(px(-CHIP_HEIGHT / 2.0 + SNAP_UP))
            .w(px(CHIP_BAR_PX as f32))
            .h(px(CHIP_HEIGHT))
            .rounded(px(CHIP_RADIUS))
            .cursor_pointer()
            .when(mark.no_full_heal, |d| {
                // A 2px ring plus an 8px glow; the glow is listed first so the ring paints
                // on top of it.
                d.shadow(vec![
                    shadow(rgba_hex(chip::CARRIED_GLOW), 8.0, 2.0),
                    shadow(rgb_hex(chip::CARRIED_RING), 0.0, 2.0),
                ])
            })
            .child(segments)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(CHIP_RADIUS))
                    .border_1()
                    .border_color(rgb_hex(border)),
            )
            .when(focused, |d| {
                d.child(offset_outline(2.0, rgb_hex(chip::FOCUS), 1.0, CHIP_RADIUS))
            })
            .tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx))
            .on_click(move |_, _, cx| toggle(cx))
            .on_key_down(move |ev, _, cx| {
                if matches!(ev.keystroke.key.as_str(), "enter" | "space") {
                    toggle_key(cx);
                }
            })
    }
}
