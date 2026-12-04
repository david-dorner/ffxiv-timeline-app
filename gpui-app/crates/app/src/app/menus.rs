//! The menus (File / Edit / Settings / Help) and the menu-bar right slot (the deferred
//! "Update available" button and the GitHub icon button).
//!
//! The callbacks read the shared state when they run, so the menus only need rebuilding
//! when one of the flags in [`MenuFlags`] changes.

use gpui::{prelude::*, px, AnyElement, App, Window};
use gpui_component::h_flex;

use ffxiv_timeline_core::domain::types::DEFAULT_PRE_PULL_SEC;

use super::{
    file_ops,
    state::{AppState, ModalKind},
};
use crate::ui::{
    icons::IconName,
    menubar::{Menu, MenuBarIconButton, MenuBarUpdateButton, MenuEntry},
};

/// The state the menu enabled-rules depend on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuFlags {
    pub has_timeline: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    /// `metadata.pre_pull_duration_sec` is set and positive.
    pub has_pre_pull: bool,
    /// An update is deferred: the right slot shows the "Update available" button.
    pub update_deferred: bool,
}

impl MenuFlags {
    pub fn read(state: &AppState) -> Self {
        let timeline = state.timeline();
        Self {
            has_timeline: timeline.is_some(),
            can_undo: state.can_undo(),
            can_redo: state.can_redo(),
            has_pre_pull: timeline
                .as_ref()
                .is_some_and(|t| t.metadata.pre_pull_duration_sec.unwrap_or(0.0) > 0.0),
            update_deferred: state.update_deferred(),
        }
    }
}

fn open_modal(kind: ModalKind) -> impl Fn(&mut Window, &mut App) + 'static {
    move |_, cx| {
        AppState::get(cx).update(cx, |s, cx| s.open_modal(kind, cx));
    }
}

pub fn build_menus(f: MenuFlags) -> Vec<Menu> {
    let no_timeline = !f.has_timeline;
    vec![
        Menu::new(
            "File",
            vec![
                MenuEntry::item("New Timeline", file_ops::discard_timeline).disabled(no_timeline),
                MenuEntry::item("Open Timeline…", file_ops::open_timeline),
                MenuEntry::item("Save Timeline…", file_ops::save_timeline).disabled(no_timeline),
                MenuEntry::separator(),
                MenuEntry::item("Exit", file_ops::exit_app),
            ],
        ),
        Menu::new(
            "Edit",
            vec![
                MenuEntry::item("Undo", |_, cx| {
                    AppState::get(cx).update(cx, |s, cx| {
                        s.undo(cx);
                    });
                })
                .disabled(!f.can_undo),
                MenuEntry::item("Redo", |_, cx| {
                    AppState::get(cx).update(cx, |s, cx| {
                        s.redo(cx);
                    });
                })
                .disabled(!f.can_redo),
                MenuEntry::separator(),
                MenuEntry::item("Add Phase", open_modal(ModalKind::AddPhase)).disabled(no_timeline),
                // Menu = discovery; daily use is the Start field on the boss lane label.
                // Seeds a default-size pre-pull section; inert once one exists.
                MenuEntry::item("Add Pre-pull Section", |_, cx| {
                    AppState::get(cx).update(cx, |s, cx| {
                        s.edit(cx, |store, _| {
                            store.set_pre_pull_duration(DEFAULT_PRE_PULL_SEC)
                        });
                    });
                })
                .disabled(no_timeline || f.has_pre_pull),
                MenuEntry::item("Clear Timeline", open_modal(ModalKind::ClearTimeline))
                    .disabled(no_timeline),
                MenuEntry::separator(),
                MenuEntry::item("Import Boss Abilities…", file_ops::import_boss_abilities)
                    .disabled(no_timeline),
                MenuEntry::item("Export Boss Abilities…", file_ops::export_boss_abilities)
                    .disabled(no_timeline),
                MenuEntry::separator(),
                MenuEntry::item("Share…", open_modal(ModalKind::Share)).disabled(no_timeline),
            ],
        ),
        Menu::new(
            "Settings",
            vec![
                MenuEntry::item("Job HP Defaults…", open_modal(ModalKind::JobDefaults)),
                MenuEntry::item("Ability Colors…", open_modal(ModalKind::AbilityColors)),
                MenuEntry::item("Mitigation Layout…", open_modal(ModalKind::MitLaneLayout)),
            ],
        ),
        Menu::new(
            "Help",
            vec![
                MenuEntry::item("Keyboard Shortcuts", open_modal(ModalKind::HelpShortcuts)),
                MenuEntry::item("Mitigation Reference", open_modal(ModalKind::MitReference)),
                MenuEntry::item("View on GitHub", file_ops::open_github),
                MenuEntry::item("About", open_modal(ModalKind::HelpAbout)),
            ],
        ),
    ]
}

/// The menu-bar right slot: the "Update available" button while an update is deferred, then
/// the GitHub icon button. `update_deferred` is read from the state when the bar paints.
pub fn right_slot(_window: &mut Window, cx: &mut App) -> AnyElement {
    let deferred = AppState::get(cx).read(cx).update_deferred();
    h_flex()
        .items_center()
        .when(deferred, |d| {
            d.child(
                MenuBarUpdateButton::new("menu-update", "Update available")
                    .tooltip("A new version is ready to install")
                    .on_click(|_, _, cx| {
                        AppState::get(cx).update(cx, |s, cx| s.open_update_notice(cx));
                    }),
            )
        })
        .child(
            MenuBarIconButton::new("menu-github")
                .tooltip("View on GitHub")
                .icon(IconName::Octocat, px(18.))
                .on_click(|_, window, cx| file_ops::open_github(window, cx)),
        )
        .into_any_element()
}
