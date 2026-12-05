//! The file operations with native dialogs: Open File / Save / Save As, going home,
//! Exit, library actions that touch files, Import / Export Boss Abilities, View on
//! GitHub.
//!
//! Every function has the shape `fn(&mut Window, &mut App)` so menus, the header, and
//! the Boss Abilities panel header can call them directly. They read and write the
//! shared [`AppState`] and run the dialogs asynchronously (`cx.spawn`).
//!
//! Leaving an external file that has unsaved changes (Home, New Timeline, Open File,
//! Exit, closing the window) goes through [`request_leave`], which asks first.

use std::path::PathBuf;

use gpui::{App, Task, Window};

use ffxiv_timeline_core::{
    domain::{job_hp::JobHpDefaults, types::TimelineFile},
    logic::{
        boss_import::{
            boss_import_confirmation, IMPORT_CONFIRM_OK_LABEL, IMPORT_CONFIRM_TITLE,
            IMPORT_FAILED_TITLE,
        },
        upgrade_notice::upgrade_notice_lines,
    },
    persistence::{
        import_error_message::{storage_error_message, ExpectedKind},
        library::{read_library_timeline, read_library_timeline_with_summary},
        storage::{
            default_boss_timeline_file_name, default_timeline_file_name, read_boss_timeline_file,
            read_timeline_file_with_summary, write_boss_timeline_file, write_timeline_file,
            StorageError, BOSS_EXPORT_FILTER, BOSS_IMPORT_FILTER, EXPORT_BOSS_TIMELINE_TITLE,
            EXPORT_TIMELINE_TITLE, IMPORT_BOSS_TIMELINE_TITLE, IMPORT_TIMELINE_TITLE,
            TIMELINE_EXPORT_FILTER, TIMELINE_IMPORT_FILTER,
        },
        upgrade::UpgradeSummary,
    },
};

use super::{
    dialogs::{self, DialogKind},
    state::{AppState, DocSource, LeaveAction, ModalKind},
};

/// The project page opened by Help > View on GitHub.
pub const GITHUB_URL: &str = "https://github.com/david-dorner/ffxiv-timeline-reborn";

/// The generic message for anything that is not one of the three file errors (a store
/// error raised while replacing the boss abilities).
const GENERIC_IMPORT_ERROR: &str = "Couldn't read this file. It may not be a valid timeline JSON.";

/// Shows the Open dialog and reads the picked file. `Ok(None)` = the user cancelled.
/// Used by Open File (with the live Job HP defaults) and by the setup wizard.
pub fn pick_and_read_timeline(
    window: &Window,
    defaults: JobHpDefaults,
    cx: &App,
) -> Task<Result<Option<(PathBuf, TimelineFile)>, StorageError>> {
    let task = pick_and_read_timeline_with_summary(window, defaults, cx);
    cx.spawn(async move |_| {
        task.await
            .map(|read| read.map(|(path, timeline, _)| (path, timeline)))
    })
}

/// A picked, read and upgraded file: its path, the timeline and what the upgrade changed.
type PickedTimeline = (PathBuf, TimelineFile, UpgradeSummary);

/// [`pick_and_read_timeline`] that also reports what the upgrade of an older file
/// changed.
fn pick_and_read_timeline_with_summary(
    window: &Window,
    defaults: JobHpDefaults,
    cx: &App,
) -> Task<Result<Option<PickedTimeline>, StorageError>> {
    let pick = dialogs::pick_file(window, IMPORT_TIMELINE_TITLE, &TIMELINE_IMPORT_FILTER);
    cx.spawn(async move |cx| {
        let Some(path) = pick.await else {
            return Ok(None);
        };
        cx.background_executor()
            .spawn(async move {
                read_timeline_file_with_summary(&path, &defaults)
                    .map(|(timeline, summary)| Some((path, timeline, summary)))
            })
            .await
    })
}

/// An error dialog on the window behind `handle`.
async fn show_error(
    handle: gpui::AnyWindowHandle,
    cx: &mut gpui::AsyncApp,
    title: &'static str,
    text: String,
) {
    let shown = handle.update(cx, |_, window, _| {
        dialogs::message(window, title, &text, DialogKind::Error)
    });
    if let Ok(shown) = shown {
        shown.await;
    }
}

/// Runs `action` now, or asks about the unsaved changes of an external file first
/// (the question runs the action once it is answered).
pub fn request_leave(action: LeaveAction, window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    if state.read(cx).has_unsaved_changes() {
        state.update(cx, |s, cx| {
            s.set_pending_leave(Some(action));
            s.open_modal(ModalKind::UnsavedChanges, cx);
        });
    } else {
        perform_leave(action, window, cx);
    }
}

/// Does what [`request_leave`] was asked for, without asking.
pub fn perform_leave(action: LeaveAction, window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    match action {
        LeaveAction::Home => state.update(cx, |s, cx| s.go_home(cx)),
        LeaveAction::NewTimeline => state.update(cx, |s, cx| s.begin_new_timeline(cx)),
        LeaveAction::OpenFile => open_file_dialog(window, cx),
        LeaveAction::Exit => exit_now(cx),
    }
}

/// File > Home / the header Home button.
pub fn go_home(window: &mut Window, cx: &mut App) {
    request_leave(LeaveAction::Home, window, cx);
}

/// File > New Timeline / the home screen's New Timeline: the setup wizard.
pub fn new_timeline(window: &mut Window, cx: &mut App) {
    request_leave(LeaveAction::NewTimeline, window, cx);
}

/// File > Open File… / the header Open button.
pub fn open_timeline(window: &mut Window, cx: &mut App) {
    request_leave(LeaveAction::OpenFile, window, cx);
}

/// The Open dialog, then the picked file becomes the open timeline. Errors show in
/// an error dialog.
pub fn open_file_dialog(window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    let defaults = state.read(cx).job_hp_defaults().clone();
    let task = pick_and_read_timeline_with_summary(window, defaults, cx);
    let handle = window.window_handle();
    cx.spawn(async move |cx| match task.await {
        Ok(Some((path, timeline, summary))) => {
            let notice = upgrade_notice_lines(&summary, &timeline.roster);
            state.update(cx, |s, cx| {
                s.open_external_document(path, timeline, cx);
                s.set_upgrade_notice(notice, cx);
            });
        }
        Ok(None) => {}
        Err(e) => {
            eprintln!("Open File failed: {e}");
            let text = storage_error_message(&e, ExpectedKind::Timeline);
            show_error(handle, cx, "Open File failed", text).await;
        }
    })
    .detach();
}

/// Opens a library timeline of the home screen.
pub fn open_library_entry(id: String, window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    let (dir, defaults) = {
        let s = state.read(cx);
        (
            s.app_data_dir().map(|d| d.to_path_buf()),
            s.job_hp_defaults().clone(),
        )
    };
    let Some(dir) = dir else { return };
    let handle = window.window_handle();
    cx.spawn(async move |cx| {
        let read_id = id.clone();
        let read = cx
            .background_executor()
            .spawn(async move { read_library_timeline_with_summary(&dir, &read_id, &defaults) })
            .await;
        match read {
            Ok((timeline, summary)) => {
                let notice = upgrade_notice_lines(&summary, &timeline.roster);
                state.update(cx, |s, cx| {
                    s.open_library_document(&id, timeline, cx);
                    s.set_upgrade_notice(notice, cx);
                });
            }
            Err(e) => {
                eprintln!("Open Timeline failed: {e}");
                let text = storage_error_message(&e, ExpectedKind::Timeline);
                show_error(handle, cx, "Open Timeline failed", text).await;
            }
        }
    })
    .detach();
}

/// Opens a recent external file of the home screen. A file that is gone shows the
/// error and is marked missing.
pub fn open_recent_file(path: PathBuf, window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    let defaults = state.read(cx).job_hp_defaults().clone();
    let handle = window.window_handle();
    cx.spawn(async move |cx| {
        let read_path = path.clone();
        let read = cx
            .background_executor()
            .spawn(async move { read_timeline_file_with_summary(&read_path, &defaults) })
            .await;
        match read {
            Ok((timeline, summary)) => {
                let notice = upgrade_notice_lines(&summary, &timeline.roster);
                state.update(cx, |s, cx| {
                    s.open_external_document(path, timeline, cx);
                    s.set_upgrade_notice(notice, cx);
                });
            }
            Err(e) => {
                eprintln!("Open File failed: {e}");
                state.update(cx, |s, cx| s.refresh_recent_status(cx));
                let text = storage_error_message(&e, ExpectedKind::Timeline);
                show_error(handle, cx, "Open File failed", text).await;
            }
        }
    })
    .detach();
}

/// File > Save / the header Save button. A library timeline is stored in the library
/// at once (it is also auto-saved while it is edited); an external file is written to
/// its own file, without a dialog.
pub fn save_timeline(window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    match state.read(cx).doc_source().cloned() {
        Some(DocSource::Library(_)) => {
            state.update(cx, |s, cx| s.save_library_document_now(cx));
        }
        Some(DocSource::External(path)) => save_external(path, None, window, cx),
        None => {}
    }
}

/// Writes the open timeline to the external file `path`; `then` runs after a
/// successful write (the unsaved-changes question continues with it).
fn save_external(path: PathBuf, then: Option<LeaveAction>, window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    let Some(snapshot) = state.read(cx).timeline() else {
        return;
    };
    let handle = window.window_handle();
    cx.spawn(async move |cx| {
        let write_path = path.clone();
        let write_snapshot = snapshot.clone();
        let result = cx
            .background_executor()
            .spawn(async move { write_timeline_file(&write_path, &write_snapshot) })
            .await;
        state.update(cx, |s, cx| s.mark_external_saved(snapshot, &result, cx));
        match result {
            Ok(()) => {
                if let Some(action) = then {
                    let _ = handle.update(cx, |_, window, cx| perform_leave(action, window, cx));
                }
            }
            Err(e) => {
                eprintln!("Save failed: {e}");
                show_error(
                    handle,
                    cx,
                    "Save failed",
                    format!("Couldn't save {}: {e}", path.display()),
                )
                .await;
            }
        }
    })
    .detach();
}

/// File > Save As…: the Save dialog with the fight name as default file name. An
/// external file moves to the chosen file (the previous file is left as it was); a
/// library timeline stays in the library and the chosen file receives a copy.
pub fn save_timeline_as(window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    let (Some(timeline), Some(source)) = (
        state.read(cx).timeline(),
        state.read(cx).doc_source().cloned(),
    ) else {
        return;
    };
    let name = default_timeline_file_name(&timeline.metadata.name);
    let pick = dialogs::save_file(
        window,
        EXPORT_TIMELINE_TITLE,
        &name,
        &TIMELINE_EXPORT_FILTER,
    );
    let handle = window.window_handle();
    cx.spawn(async move |cx| {
        let Some(path) = pick.await else { return };
        let write_path = path.clone();
        let snapshot = timeline.clone();
        let result = cx
            .background_executor()
            .spawn(async move { write_timeline_file(&write_path, &snapshot) })
            .await;
        match result {
            Ok(()) => {
                if matches!(source, DocSource::External(_)) {
                    state.update(cx, |s, cx| s.rebind_external(path, timeline, cx));
                }
            }
            Err(e) => {
                eprintln!("Save As failed: {e}");
                show_error(
                    handle,
                    cx,
                    "Save failed",
                    format!("Couldn't save {}: {e}", path.display()),
                )
                .await;
            }
        }
    })
    .detach();
}

/// The unsaved-changes question's Save: writes the file, then does what was asked.
pub fn save_and_leave(window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    let (path, action) = state.update(cx, |s, cx| {
        let action = s.take_pending_leave();
        s.close_modal(cx);
        (s.external_path(), action)
    });
    if let (Some(path), Some(action)) = (path, action) {
        save_external(path, Some(action), window, cx);
    }
}

/// The unsaved-changes question's Discard: drops the changes and does what was asked.
pub fn discard_and_leave(window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    let action = state.update(cx, |s, cx| {
        let action = s.take_pending_leave();
        s.close_modal(cx);
        action
    });
    if let Some(action) = action {
        perform_leave(action, window, cx);
    }
}

/// The unsaved-changes question's Cancel (also Escape and the backdrop).
pub fn cancel_leave(cx: &mut App) {
    AppState::get(cx).update(cx, |s, cx| {
        s.take_pending_leave();
        s.close_modal(cx);
    });
}

/// Exports a library timeline to a file of the user's choice.
pub fn export_library_entry(id: String, name: String, window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    let (dir, defaults) = {
        let s = state.read(cx);
        (
            s.app_data_dir().map(|d| d.to_path_buf()),
            s.job_hp_defaults().clone(),
        )
    };
    let Some(dir) = dir else { return };
    let pick = dialogs::save_file(
        window,
        EXPORT_TIMELINE_TITLE,
        &default_timeline_file_name(&name),
        &TIMELINE_EXPORT_FILTER,
    );
    let handle = window.window_handle();
    cx.spawn(async move |cx| {
        let Some(path) = pick.await else { return };
        let result = cx
            .background_executor()
            .spawn(async move {
                let timeline = read_library_timeline(&dir, &id, &defaults)
                    .map_err(|e| storage_error_message(&e, ExpectedKind::Timeline))?;
                write_timeline_file(&path, &timeline).map_err(|e| e.to_string())
            })
            .await;
        if let Err(text) = result {
            eprintln!("Export failed: {text}");
            show_error(handle, cx, "Export failed", text).await;
        }
    })
    .detach();
}

/// File > Exit: ask about unsaved changes of an external file, then quit.
pub fn exit_app(window: &mut Window, cx: &mut App) {
    request_leave(LeaveAction::Exit, window, cx);
}

/// Flushes the pending saves and quits.
fn exit_now(cx: &mut App) {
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
