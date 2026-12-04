//! The file operations with native dialogs: Open / Save Timeline, Discard, Exit,
//! Import / Export Boss Abilities, View on GitHub.
//!
//! Every function has the shape `fn(&mut Window, &mut App)` so menus, the header, and
//! the Boss Abilities panel header can call them directly. They read and write the
//! shared [`AppState`] and run the dialogs asynchronously (`cx.spawn`).

use gpui::{App, Task, Window};

use ffxiv_timeline_core::{
    domain::{job_hp::JobHpDefaults, types::TimelineFile},
    logic::boss_import::{
        boss_import_confirmation, IMPORT_CONFIRM_OK_LABEL, IMPORT_CONFIRM_TITLE,
        IMPORT_FAILED_TITLE,
    },
    persistence::{
        import_error_message::{storage_error_message, ExpectedKind},
        storage::{
            default_boss_timeline_file_name, default_timeline_file_name, read_boss_timeline_file,
            read_timeline_file, write_boss_timeline_file, write_timeline_file, StorageError,
            BOSS_EXPORT_FILTER, BOSS_IMPORT_FILTER, EXPORT_BOSS_TIMELINE_TITLE,
            EXPORT_TIMELINE_TITLE, IMPORT_BOSS_TIMELINE_TITLE, IMPORT_TIMELINE_TITLE,
            TIMELINE_EXPORT_FILTER, TIMELINE_IMPORT_FILTER,
        },
    },
};

use super::{
    dialogs::{self, DialogKind},
    state::AppState,
};

/// The project page opened by Help > View on GitHub.
pub const GITHUB_URL: &str = "https://github.com/rmoskwa/ffxiv-timeline-app";

/// The generic message for anything that is not one of the three file errors (a store
/// error raised while replacing the boss abilities).
const GENERIC_IMPORT_ERROR: &str = "Couldn't read this file. It may not be a valid timeline JSON.";

/// Shows the Open dialog and reads the picked file. `Ok(None)` = the user cancelled.
/// Used by the menus/header (with the live Job HP defaults) and by the setup wizard
/// (which passes none).
pub fn pick_and_read_timeline(
    window: &Window,
    defaults: JobHpDefaults,
    cx: &App,
) -> Task<Result<Option<TimelineFile>, StorageError>> {
    let pick = dialogs::pick_file(window, IMPORT_TIMELINE_TITLE, &TIMELINE_IMPORT_FILTER);
    cx.spawn(async move |cx| {
        let Some(path) = pick.await else {
            return Ok(None);
        };
        cx.background_executor()
            .spawn(async move { read_timeline_file(&path, &defaults).map(Some) })
            .await
    })
}

/// File > Open Timeline… / the header Open button.
pub fn open_timeline(window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    let defaults = state.read(cx).job_hp_defaults().clone();
    let task = pick_and_read_timeline(window, defaults, cx);
    let handle = window.window_handle();
    cx.spawn(async move |cx| match task.await {
        Ok(Some(timeline)) => {
            state.update(cx, |s, cx| s.load_timeline(timeline, cx));
        }
        Ok(None) => {}
        Err(e) => {
            eprintln!("Open Timeline failed: {e}");
            let text = storage_error_message(&e, ExpectedKind::Timeline);
            let shown = handle.update(cx, |_, window, _| {
                dialogs::message(window, "Open Timeline failed", &text, DialogKind::Error)
            });
            if let Ok(shown) = shown {
                shown.await;
            }
        }
    })
    .detach();
}

/// File > Save Timeline… / the header Save button: the Save dialog
/// with the sanitized fight name as default file name, then the write.
pub fn save_timeline(window: &mut Window, cx: &mut App) {
    let Some(timeline) = AppState::get(cx).read(cx).timeline() else {
        return;
    };
    let name = default_timeline_file_name(&timeline.metadata.name);
    let pick = dialogs::save_file(
        window,
        EXPORT_TIMELINE_TITLE,
        &name,
        &TIMELINE_EXPORT_FILTER,
    );
    cx.spawn(async move |cx| {
        let Some(path) = pick.await else { return };
        let result = cx
            .background_executor()
            .spawn(async move { write_timeline_file(&path, &timeline) })
            .await;
        if let Err(e) = result {
            eprintln!("Save Timeline failed: {e}");
        }
    })
    .detach();
}

/// File > New Timeline / the header Discard button: confirm, delete the
/// working file, close the timeline (back to the setup wizard).
pub fn discard_timeline(window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    let confirmed = dialogs::confirm(
        window,
        "Discard timeline",
        "Discard the current timeline? The auto-saved working file will be deleted.",
        DialogKind::Warning,
        None,
    );
    cx.spawn(async move |cx| {
        if !confirmed.await {
            return;
        }
        state.update(cx, |s, cx| match s.delete_working_file() {
            Ok(()) => s.close_timeline(cx),
            Err(e) => eprintln!("Discard failed: {e}"),
        });
    })
    .detach();
}

/// File > Exit: flush pending saves, then quit.
pub fn exit_app(_window: &mut Window, cx: &mut App) {
    AppState::get(cx).update(cx, |s, _| s.flush_pending_saves());
    cx.quit();
}

/// Help > View on GitHub / the menu-bar GitHub button.
pub fn open_github(_window: &mut Window, cx: &mut App) {
    cx.open_url(GITHUB_URL);
}

/// Edit > Export Boss Abilities… / Boss Abilities panel "Export".
pub fn export_boss_abilities(window: &mut Window, cx: &mut App) {
    let Some(timeline) = AppState::get(cx).read(cx).timeline() else {
        return;
    };
    let name = default_boss_timeline_file_name(&timeline.metadata.boss_name);
    let pick = dialogs::save_file(
        window,
        EXPORT_BOSS_TIMELINE_TITLE,
        &name,
        &BOSS_EXPORT_FILTER,
    );
    cx.spawn(async move |cx| {
        let Some(path) = pick.await else { return };
        let result = cx
            .background_executor()
            .spawn(async move { write_boss_timeline_file(&path, &timeline) })
            .await;
        if let Err(e) = result {
            eprintln!("Boss-timeline export failed: {e}");
        }
    })
    .detach();
}

/// Edit > Import Boss Abilities… / Boss Abilities panel "Import": pick,
/// read, confirm when destructive (`boss_import_confirmation`), then replace the boss
/// timeline through the edit gateway. Failures show the "Import boss timeline failed"
/// error dialog.
pub fn import_boss_abilities(window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    if !state.read(cx).has_timeline() {
        return;
    }
    let pick = dialogs::pick_file(window, IMPORT_BOSS_TIMELINE_TITLE, &BOSS_IMPORT_FILTER);
    let handle = window.window_handle();
    cx.spawn(async move |cx| {
        let Some(path) = pick.await else { return };
        let read = cx
            .background_executor()
            .spawn(async move { read_boss_timeline_file(&path) })
            .await;
        let failure = match read {
            Err(e) => {
                eprintln!("Boss-timeline import failed: {e}");
                Some(storage_error_message(&e, ExpectedKind::BossTimeline))
            }
            Ok(imported) => {
                // Read the current timeline after the file dialog, not before it.
                let Some(timeline) = state.read_with(cx, |s, _| s.timeline()) else {
                    return;
                };
                if let Some(text) = boss_import_confirmation(&timeline, &imported) {
                    let ask = handle.update(cx, |_, window, _| {
                        dialogs::confirm(
                            window,
                            IMPORT_CONFIRM_TITLE,
                            &text,
                            DialogKind::Warning,
                            Some((IMPORT_CONFIRM_OK_LABEL, "Cancel")),
                        )
                    });
                    match ask {
                        Ok(ask) => {
                            if !ask.await {
                                return;
                            }
                        }
                        Err(_) => return,
                    }
                }
                let replaced = state.update(cx, |s, cx| {
                    s.edit(cx, |store, _| store.replace_boss_timeline(&imported))
                });
                match replaced {
                    Ok(()) => None,
                    Err(e) => {
                        eprintln!("Boss-timeline import failed: {e}");
                        Some(GENERIC_IMPORT_ERROR.to_string())
                    }
                }
            }
        };
        if let Some(text) = failure {
            let shown = handle.update(cx, |_, window, _| {
                dialogs::message(window, IMPORT_FAILED_TITLE, &text, DialogKind::Error)
            });
            if let Ok(shown) = shown {
                shown.await;
            }
        }
    })
    .detach();
}
