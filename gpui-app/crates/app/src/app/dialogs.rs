//! Native dialogs (file open, file save, message, confirm) built on `rfd`, with titles,
//! file-type filters, default file names, message kinds and button labels chosen by the
//! callers. The dialogs are owned by (modal over) the app window.
//!
//! Each function takes the `Window` (for the parent handle), starts the dialog and
//! returns a future to `.await` inside `cx.spawn`.
//!
//! Development aid for off-screen testing (a real dialog would appear on the user's
//! desktop): set `FFXIV_TIMELINE_DIALOG_ANSWER=ok|cancel` and/or
//! `FFXIV_TIMELINE_DIALOG_PATH=<file>` and no dialog is shown at all. Confirm dialogs
//! answer `ok` / `cancel` (default `ok` when only the path is set), file pickers return
//! the path (cancel when it is unset), message dialogs return at once. Every dialog
//! request is appended to `dialog-log.txt` in `FFXIV_TIMELINE_DATA_DIR` (when set) so
//! titles and texts can be verified.

use std::{future::Future, io::Write as _, path::PathBuf};

use gpui::Window;
use rfd::{AsyncFileDialog, AsyncMessageDialog, MessageButtons, MessageDialogResult, MessageLevel};

use ffxiv_timeline_core::persistence::storage::FileFilter;

/// The severity icon of a message or confirm dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogKind {
    Warning,
    Error,
}

impl DialogKind {
    fn level(self) -> MessageLevel {
        match self {
            DialogKind::Warning => MessageLevel::Warning,
            DialogKind::Error => MessageLevel::Error,
        }
    }
}

/// The scripted dialog behaviour, `Some` when either dev variable is set.
struct Scripted {
    ok: bool,
    path: Option<PathBuf>,
}

fn scripted() -> Option<Scripted> {
    let answer = std::env::var("FFXIV_TIMELINE_DIALOG_ANSWER").ok();
    let path = std::env::var_os("FFXIV_TIMELINE_DIALOG_PATH").map(PathBuf::from);
    if answer.is_none() && path.is_none() {
        return None;
    }
    Some(Scripted {
        ok: answer.as_deref().is_none_or(|a| a == "ok"),
        path,
    })
}

fn log(line: &str) {
    let Some(dir) = std::env::var_os("FFXIV_TIMELINE_DATA_DIR") else {
        return;
    };
    let dir = PathBuf::from(dir);
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("dialog-log.txt"))
    {
        let _ = writeln!(f, "{}", line.replace('\n', "\\n"));
    }
}

/// Single-file open dialog restricted to `filter`: the picked file, or `None` when
/// cancelled.
pub fn pick_file(
    window: &Window,
    title: &str,
    filter: &FileFilter,
) -> impl Future<Output = Option<PathBuf>> {
    log(&format!("pick_file title={title:?} filter={}", filter.name));
    let script = scripted();
    let native = script.is_none().then(|| {
        AsyncFileDialog::new()
            .set_title(title)
            .add_filter(filter.name, filter.extensions)
            .set_parent(window)
            .pick_file()
    });
    async move {
        match native {
            Some(dialog) => dialog.await.map(|h| h.path().to_path_buf()),
            None => script.and_then(|s| s.path),
        }
    }
}

/// Save dialog restricted to `filter`, pre-filled with `default_name`: the chosen path,
/// or `None` when cancelled.
pub fn save_file(
    window: &Window,
    title: &str,
    default_name: &str,
    filter: &FileFilter,
) -> impl Future<Output = Option<PathBuf>> {
    log(&format!(
        "save_file title={title:?} default_name={default_name:?} filter={}",
        filter.name
    ));
    let script = scripted();
    let native = script.is_none().then(|| {
        AsyncFileDialog::new()
            .set_title(title)
            .set_file_name(default_name)
            .add_filter(filter.name, filter.extensions)
            .set_parent(window)
            .save_file()
    });
    async move {
        match native {
            Some(dialog) => dialog.await.map(|h| h.path().to_path_buf()),
            None => script.and_then(|s| s.path),
        }
    }
}

/// A message dialog with only an OK button.
pub fn message(
    window: &Window,
    title: &str,
    text: &str,
    kind: DialogKind,
) -> impl Future<Output = ()> {
    log(&format!(
        "message title={title:?} kind={kind:?} text={text:?}"
    ));
    let script = scripted();
    let native = script.is_none().then(|| {
        AsyncMessageDialog::new()
            .set_title(title)
            .set_description(text)
            .set_level(kind.level())
            .set_buttons(MessageButtons::Ok)
            .set_parent(window)
            .show()
    });
    async move {
        if let Some(dialog) = native {
            dialog.await;
        }
    }
}

/// A confirm dialog: true for OK. `labels` is the `(ok, cancel)` button label pair;
/// `None` keeps the system "OK" / "Cancel".
pub fn confirm(
    window: &Window,
    title: &str,
    text: &str,
    kind: DialogKind,
    labels: Option<(&str, &str)>,
) -> impl Future<Output = bool> {
    log(&format!(
        "confirm title={title:?} kind={kind:?} text={text:?}"
    ));
    let script = scripted();
    let buttons = match labels {
        Some((ok, cancel)) => MessageButtons::OkCancelCustom(ok.to_string(), cancel.to_string()),
        None => MessageButtons::OkCancel,
    };
    let ok_label = labels.map(|(ok, _)| ok.to_string());
    let native = script.is_none().then(|| {
        AsyncMessageDialog::new()
            .set_title(title)
            .set_description(text)
            .set_level(kind.level())
            .set_buttons(buttons)
            .set_parent(window)
            .show()
    });
    let scripted_ok = script.as_ref().is_some_and(|s| s.ok);
    async move {
        match native {
            Some(dialog) => match dialog.await {
                MessageDialogResult::Ok | MessageDialogResult::Yes => true,
                MessageDialogResult::Custom(label) => Some(label) == ok_label,
                MessageDialogResult::No | MessageDialogResult::Cancel => false,
            },
            None => scripted_ok,
        }
    }
}
