//! The two keyframe animations and the hover-reveal transitions.
//!
//! Everything animated in the UI is listed in `theme.rs` (`*_MS` constants); this
//! module turns the keyframe animations and the opacity reveals into small functions
//! to call while rendering.
//!
//! # Flash (mitigation bar, simple-grid row)
//!
//! A 1.2s ease-out animation whose alpha is 0 at 0% and 100% of the duration and
//! peaks at 30%. The ease-out applies to **each segment between keyframes**, so the
//! keyframes below carry the easing, not the timing.
//!
//! ```ignore
//! // The screen owns a counter it bumps when a jump targets this bar/row; the
//! // animation plays once per bump and never on first render.
//! let a = anim::flash(("mit-bar", bar_id), self.flash_generation, window, cx);
//! let bar = div().when_some(a, |d, a| d.shadow(vec![anim::mit_bar_flash_shadow(a)]));
//! // simple-grid row cell background overlay:
//! let tint = a.map(anim::grid_row_flash_color);
//! ```
//!
//! # Hover reveal (roster slot remove hint, hover glyph and reorder handle)
//!
//! Opacity 0 -> N transitions; the screen decides *when* the element is shown (hover or
//! keyboard focus of its trigger) and this returns the animated opacity:
//!
//! ```ignore
//! let hovered = *window.use_keyed_state(("slot", i, "hov"), cx, |_, _| false).read(cx);
//! let alpha = anim::remove_hint_opacity(("slot", i), hovered, window, cx);
//! div().opacity(alpha).child("\u{00d7}")
//! // trigger: .on_hover(move |h, _, cx| state.update(cx, |v, cx| { *v = *h; cx.notify() }))
//! ```

use std::time::Duration;

use gpui::{point, px, App, BoxShadow, ElementId, Hsla, Window};
use gpui_base::motion::{transition, Easing, Keyframe, Keyframes};

use super::theme;

/// The flash keyframes as a 0..1 strength: 0 at 0% and 100%, 1 at 30%; every segment
/// eased with `ease-out` (see the module docs).
pub fn flash_animation() -> Keyframes<f32> {
    Keyframes::try_new([
        Keyframe::new(0.0, 0.0).ease(Easing::EaseOut),
        Keyframe::new(theme::FLASH_PEAK_AT, 1.0).ease(Easing::EaseOut),
        Keyframe::new(1.0, 0.0),
    ])
    .expect("static keyframes are valid")
}

#[derive(Clone, Copy)]
struct FlashState {
    seen: u64,
    started: Option<std::time::Instant>,
}

/// Plays the flash once each time `generation` increases. Returns the strength
/// (0..1) while it runs and `None` otherwise (before the first bump, after 1.2s).
/// Requests animation frames while running. Independent of the reduced-motion
/// preference.
pub fn flash(
    id: impl Into<ElementId>,
    generation: u64,
    window: &mut Window,
    cx: &mut App,
) -> Option<f32> {
    let id = ElementId::NamedChild(id.into().into(), "flash".into());
    let state = window.use_keyed_state(id, cx, move |_, _| FlashState {
        seen: generation,
        started: None,
    });
    let now = cx.background_executor().now();
    let mut s = *state.read(cx);
    if generation != s.seen {
        s = FlashState {
            seen: generation,
            started: Some(now),
        };
        state.update(cx, |st, _| *st = s);
    }
    let started = s.started?;
    let elapsed = now.saturating_duration_since(started);
    let total = Duration::from_millis(theme::FLASH_MS);
    if elapsed >= total {
        return None;
    }
    window.request_animation_frame();
    let progress = elapsed.as_secs_f32() / total.as_secs_f32();
    Some(flash_animation().sample(progress))
}

/// Mitigation bar flash: a ring of `4 * a` px in `rgba(255,220,80,0.75 * a)`.
pub fn mit_bar_flash_shadow(strength: f32) -> BoxShadow {
    BoxShadow {
        color: theme::rgb_hex(theme::FLASH_COLOR).opacity(0.75 * strength),
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(4.0 * strength),
        inset: false,
    }
}

/// Simple-grid row flash: a uniform `rgba(255,220,80,0.28 * a)` tint over the cell;
/// paint it as an overlay (`absolute().inset_0()`) on top of the cell background.
pub fn grid_row_flash_color(strength: f32) -> Hsla {
    theme::rgb_hex(theme::FLASH_COLOR).opacity(0.28 * strength)
}

/// Remove hint of a filled roster slot: opacity 0 / 0.8, transitioning over 0.1s.
pub fn remove_hint_opacity(
    id: impl Into<ElementId>,
    shown: bool,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    transition(
        ElementId::NamedChild(id.into().into(), "remove-hint".into()),
        if shown { 0.8 } else { 0.0 },
        theme::transition_remove_hint(),
        window,
        cx,
    )
}

/// Hover glyph and reorder handle of a roster slot: opacity 0 / 1, transitioning over
/// 80ms ease-in-out.
pub fn hover_reveal_opacity(
    id: impl Into<ElementId>,
    shown: bool,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    transition(
        ElementId::NamedChild(id.into().into(), "hover-reveal".into()),
        if shown { 1.0 } else { 0.0 },
        theme::transition_hover_reveal(),
        window,
        cx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flash_curve_matches_the_keyframes() {
        let k = flash_animation();
        assert_eq!(k.sample(0.0), 0.0);
        assert!((k.sample(theme::FLASH_PEAK_AT) - 1.0).abs() < 1e-6);
        assert_eq!(k.sample(1.0), 0.0);
        // ease-out rises faster than linear in the first segment.
        assert!(k.sample(0.15) > 0.5);
        // and falls with ease-out too: still above half a bit after the peak.
        assert!(k.sample(0.65) < 0.5);
    }

    #[test]
    fn flash_shadow_scales_with_strength() {
        let s = mit_bar_flash_shadow(1.0);
        assert_eq!(f32::from(s.spread_radius), 4.0);
        assert!((s.color.a - 0.75).abs() < 1e-6);
        assert!(grid_row_flash_color(0.0).a == 0.0);
    }
}
