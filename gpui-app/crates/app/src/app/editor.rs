//! The three-column editor layout (left sidebar, main with the Canvas / Simple toggle,
//! right sidebar) and its selection keyboard shortcuts.
//!
//! Layout: columns of 280px, flexible and 260px; the sidebars use the popover background
//! with a 1px border on their inner edge, the left one scrolls (padding `0.75rem 1rem`).
//!
//! Keyboard (an app-level keystroke interceptor owned by this view so it only exists
//! while a timeline is open):
//! Ctrl/Cmd+Z undo, Ctrl/Cmd+Y and Ctrl/Cmd+Shift+Z redo, Delete removes the selected
//! instance, Escape deselects. All skipped while a text input has the focus and while a
//! popover-mode `TargetPicker` is open; an open modal does not stop them.

use gpui::{
    canvas, div, prelude::*, px, AnyElement, App, Context, Entity, IntoElement, KeystrokeEvent,
    Render, ScrollHandle, Subscription, Window, WindowId,
};

use ffxiv_timeline_core::{logic::view_state::EditorView, state::timeline_store::SelectedKind};

use super::state::AppState;
use crate::ui::{
    canvas::TimelineCanvas,
    fields::is_text_editing_in,
    panels::{
        boss_abilities::BossAbilityPanel, boss_inspector::BossInspectorPanel,
        conflicts::ConflictsPanel, mit_inspector::MitInspectorPanel, phases::PhasesPanel,
    },
    scrollbar::classic_scrollbars,
    shared::observe_state,
    simple_grid::SimpleTimelineGrid,
    theme::{self, rgb_hex},
    toggle::{editor_view_toggle_bar, ToolbarToggle},
};

pub struct TimelineEditor {
    state: Entity<AppState>,
    phases: Entity<PhasesPanel>,
    boss_abilities: Entity<BossAbilityPanel>,
    /// The left sidebar's scroll position (the Boss panel scrolls a selected row into view).
    sidebar_scroll: ScrollHandle,
    mit_inspector: Entity<MitInspectorPanel>,
    boss_inspector: Entity<BossInspectorPanel>,
    conflicts: Entity<ConflictsPanel>,
    /// Created only while the Canvas view is selected (the other view is dropped when the selection changes).
    canvas: Option<Entity<TimelineCanvas>>,
    /// Created only while the Simple view is selected.
    simple: Option<Entity<SimpleTimelineGrid>>,
    _subs: Vec<Subscription>,
}

impl TimelineEditor {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (state, sub) = observe_state(cx);
        let window_id = window.window_handle().window_id();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            handle_key(window_id, event, window, cx);
        });
        let sidebar_scroll = ScrollHandle::new();
        let boss_abilities = cx.new(|cx| BossAbilityPanel::new(window, cx));
        boss_abilities
            .read(cx)
            .scroll()
            .set_handle(sidebar_scroll.clone());
        Self {
            state,
            phases: cx.new(|cx| PhasesPanel::new(window, cx)),
            boss_abilities,
            sidebar_scroll,
            mit_inspector: cx.new(|cx| MitInspectorPanel::new(window, cx)),
            boss_inspector: cx.new(|cx| BossInspectorPanel::new(window, cx)),
            conflicts: cx.new(|cx| ConflictsPanel::new(window, cx)),
            canvas: None,
            simple: None,
            _subs: vec![sub, keys],
        }
    }

    /// The Canvas / Simple toggle bar.
    fn view_toggle(&self, view: EditorView) -> AnyElement {
        let toggle = |id: &'static str, label: &'static str, target: EditorView| {
            let state = self.state.clone();
            ToolbarToggle::new(id, label)
                .selected(view == target)
                .on_click(move |_, _, cx| {
                    state.update(cx, |s, cx| {
                        s.update_view(cx, |v| v.editor_view.set_view(target));
                    });
                })
                .into_any_element()
        };
        editor_view_toggle_bar([
            toggle("view-canvas", "Canvas", EditorView::Canvas),
            toggle("view-simple", "Simple", EditorView::Simple),
        ])
        .into_any_element()
    }
}

fn sidebar_overflows(handle: &ScrollHandle) -> bool {
    f32::from(handle.max_offset().y).abs() > 0.5
}

impl TimelineEditor {
    /// The left sidebar. The scrollbar track is kept out of the content box, so the right
    /// padding grows by the track width once the content overflows (the scrollbar itself
    /// is drawn as an overlay).
    fn sidebar(&self) -> impl IntoElement {
        let overflows = sidebar_overflows(&self.sidebar_scroll);
        // The scroll extent is only known after layout: draw once more when it flips.
        let handle = self.sidebar_scroll.clone();
        let settle = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                if sidebar_overflows(&handle) != overflows {
                    window.request_animation_frame();
                }
            },
        )
        .absolute()
        .size_full();
        div()
            .id("editor-sidebar")
            .relative()
            .flex_none()
            .w(px(280.))
            .h_full()
            .border_r_1()
            .border_color(rgb_hex(theme::BORDER))
            .bg(rgb_hex(theme::BG_POPOVER))
            .child(
                div()
                    .id("editor-sidebar-scroll")
                    .flex()
                    .flex_col()
                    .size_full()
                    .pl(theme::rem(1.0))
                    .pr(px(theme::REM
                        + if overflows {
                            theme::SCROLLBAR_WIDTH
                        } else {
                            0.0
                        }))
                    .py(theme::rem(0.75))
                    .overflow_y_scroll()
                    .track_scroll(&self.sidebar_scroll)
                    .child(self.phases.clone())
                    .child(self.boss_abilities.clone()),
            )
            .child(settle)
            .when(overflows, |d| {
                d.child(classic_scrollbars(
                    "editor-sidebar-bar",
                    &self.sidebar_scroll,
                    true,
                    false,
                ))
            })
    }
}

impl Render for TimelineEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _perf = crate::ui::perf::scope("TimelineEditor");
        let view = self.state.read(cx).view().editor_view.view;
        let content: AnyElement = match view {
            EditorView::Canvas => {
                self.simple = None;
                let canvas = self
                    .canvas
                    .get_or_insert_with(|| cx.new(|cx| TimelineCanvas::new(window, cx)))
                    .clone();
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(canvas)
                    .into_any_element()
            }
            EditorView::Simple => {
                self.canvas = None;
                let simple = self
                    .simple
                    .get_or_insert_with(|| cx.new(|cx| SimpleTimelineGrid::new(window, cx)))
                    .clone();
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(simple)
                    .into_any_element()
            }
        };
        let toggle = self.view_toggle(view);
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .child(self.sidebar())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .child(toggle)
                    .child(content),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(px(260.))
                    .h_full()
                    .min_h_0()
                    .border_l_1()
                    .border_color(rgb_hex(theme::BORDER))
                    .bg(rgb_hex(theme::BG_POPOVER))
                    .child(self.mit_inspector.clone())
                    .child(self.boss_inspector.clone())
                    .child(self.conflicts.clone()),
            )
    }
}

/// What a keystroke does in the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyAction {
    Undo,
    Redo,
    DeleteSelected,
    Deselect,
}

/// The context a keystroke is judged in.
struct KeyContextFlags {
    /// A text input has the focus.
    editing: bool,
    /// A popover-mode `TargetPicker` is open.
    popover_picker_open: bool,
    has_selection: bool,
}

/// What a keystroke does in the current context, as a pure decision.
fn decide_key(ks: &gpui::Keystroke, ctx: &KeyContextFlags) -> Option<KeyAction> {
    let key = ks.key.to_lowercase();
    if ctx.editing || ctx.popover_picker_open {
        return None;
    }
    // Excludes Alt so AltGr chords are not hijacked.
    if (ks.modifiers.control || ks.modifiers.platform) && !ks.modifiers.alt {
        let is_undo = key == "z" && !ks.modifiers.shift;
        let is_redo = key == "y" || (key == "z" && ks.modifiers.shift);
        if is_undo {
            return Some(KeyAction::Undo);
        }
        if is_redo {
            return Some(KeyAction::Redo);
        }
    }
    if !ctx.has_selection {
        return None;
    }
    match key.as_str() {
        "delete" => Some(KeyAction::DeleteSelected),
        "escape" => Some(KeyAction::Deselect),
        _ => None,
    }
}

/// The app-level keystroke interceptor.
fn handle_key(window_id: WindowId, event: &KeystrokeEvent, window: &mut Window, cx: &mut App) {
    if window.window_handle().window_id() != window_id {
        return;
    }
    let state = AppState::get(cx);
    let selected = state.read(cx).selected_instance().cloned();
    let ctx = KeyContextFlags {
        editing: is_text_editing_in(&event.context_stack),
        popover_picker_open: state.read(cx).popover_picker_open(),
        has_selection: selected.is_some(),
    };
    let Some(action) = decide_key(&event.keystroke, &ctx) else {
        return;
    };
    state.update(cx, |s, cx| match action {
        KeyAction::Undo => {
            s.undo(cx);
        }
        KeyAction::Redo => {
            s.redo(cx);
        }
        KeyAction::DeleteSelected => {
            if let Some(sel) = selected {
                match sel.kind {
                    SelectedKind::Boss => {
                        s.edit(cx, |store, _| store.remove_boss_ability_instance(&sel.id))
                    }
                    SelectedKind::Mit => {
                        s.edit(cx, |store, _| store.remove_mitigation_instance(&sel.id))
                    }
                }
            }
        }
        KeyAction::Deselect => s.deselect_instance(cx),
    });
    // Only the undo/redo chords are consumed.
    if matches!(action, KeyAction::Undo | KeyAction::Redo) {
        cx.stop_propagation();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Keystroke, Modifiers};

    fn ks(key: &str, control: bool, shift: bool, alt: bool) -> Keystroke {
        Keystroke {
            modifiers: Modifiers {
                control,
                shift,
                alt,
                ..Default::default()
            },
            key: key.to_string(),
            key_char: None,
        }
    }

    const FREE: KeyContextFlags = KeyContextFlags {
        editing: false,
        popover_picker_open: false,
        has_selection: true,
    };

    #[test]
    fn undo_redo_chords() {
        assert_eq!(
            decide_key(&ks("z", true, false, false), &FREE),
            Some(KeyAction::Undo)
        );
        assert_eq!(
            decide_key(&ks("y", true, false, false), &FREE),
            Some(KeyAction::Redo)
        );
        assert_eq!(
            decide_key(&ks("z", true, true, false), &FREE),
            Some(KeyAction::Redo)
        );
        // AltGr (Ctrl+Alt) is not hijacked; a bare Z is not undo.
        assert_eq!(decide_key(&ks("z", true, false, true), &FREE), None);
        assert_eq!(decide_key(&ks("z", false, false, false), &FREE), None);
    }

    #[test]
    fn the_platform_key_is_a_chord_modifier_like_control() {
        let cmd = |key: &str, shift: bool, alt: bool| Keystroke {
            modifiers: Modifiers {
                platform: true,
                shift,
                alt,
                ..Default::default()
            },
            key: key.to_string(),
            key_char: None,
        };
        assert_eq!(
            decide_key(&cmd("z", false, false), &FREE),
            Some(KeyAction::Undo)
        );
        assert_eq!(
            decide_key(&cmd("y", false, false), &FREE),
            Some(KeyAction::Redo)
        );
        assert_eq!(
            decide_key(&cmd("z", true, false), &FREE),
            Some(KeyAction::Redo)
        );
        assert_eq!(decide_key(&cmd("z", false, true), &FREE), None);
    }

    #[test]
    fn keys_are_matched_case_insensitively_and_redo_ignores_shift_on_y() {
        assert_eq!(
            decide_key(&ks("Z", true, false, false), &FREE),
            Some(KeyAction::Undo)
        );
        assert_eq!(
            decide_key(&ks("Z", true, true, false), &FREE),
            Some(KeyAction::Redo)
        );
        assert_eq!(
            decide_key(&ks("y", true, true, false), &FREE),
            Some(KeyAction::Redo)
        );
        assert_eq!(
            decide_key(&ks("Y", true, false, false), &FREE),
            Some(KeyAction::Redo)
        );
    }

    #[test]
    fn the_only_chords_are_undo_and_redo() {
        // Save, Open and New have no keyboard shortcut; neither does any other Ctrl chord.
        for key in ["s", "o", "n", "a", "c", "v", "x", "delete", "escape"] {
            let with_ctrl = decide_key(&ks(key, true, false, false), &FREE);
            if key == "delete" {
                assert_eq!(with_ctrl, Some(KeyAction::DeleteSelected));
            } else if key == "escape" {
                assert_eq!(with_ctrl, Some(KeyAction::Deselect));
            } else {
                assert_eq!(with_ctrl, None, "ctrl+{key}");
                assert_eq!(decide_key(&ks(key, true, true, false), &FREE), None);
            }
        }
        let none = KeyContextFlags {
            has_selection: false,
            ..FREE
        };
        assert_eq!(decide_key(&ks("s", true, false, false), &none), None);
    }

    #[test]
    fn delete_and_escape_ignore_modifiers() {
        for (control, shift, alt) in [
            (false, true, false),
            (true, false, false),
            (false, false, true),
        ] {
            assert_eq!(
                decide_key(&ks("delete", control, shift, alt), &FREE),
                Some(KeyAction::DeleteSelected)
            );
            assert_eq!(
                decide_key(&ks("escape", control, shift, alt), &FREE),
                Some(KeyAction::Deselect)
            );
        }
    }

    #[test]
    fn undo_works_without_a_selection() {
        let ctx = KeyContextFlags {
            has_selection: false,
            ..FREE
        };
        assert_eq!(
            decide_key(&ks("z", true, false, false), &ctx),
            Some(KeyAction::Undo)
        );
    }

    #[test]
    fn delete_and_escape_need_a_selection() {
        assert_eq!(
            decide_key(&ks("delete", false, false, false), &FREE),
            Some(KeyAction::DeleteSelected)
        );
        assert_eq!(
            decide_key(&ks("escape", false, false, false), &FREE),
            Some(KeyAction::Deselect)
        );
        let none = KeyContextFlags {
            has_selection: false,
            ..FREE
        };
        assert_eq!(decide_key(&ks("delete", false, false, false), &none), None);
        assert_eq!(decide_key(&ks("escape", false, false, false), &none), None);
    }

    #[test]
    fn shortcuts_defer_to_text_inputs_and_popover_pickers() {
        for ctx in [
            KeyContextFlags {
                editing: true,
                ..FREE
            },
            KeyContextFlags {
                popover_picker_open: true,
                ..FREE
            },
        ] {
            assert_eq!(decide_key(&ks("z", true, false, false), &ctx), None);
            assert_eq!(decide_key(&ks("delete", false, false, false), &ctx), None);
            assert_eq!(decide_key(&ks("escape", false, false, false), &ctx), None);
        }
    }
}
