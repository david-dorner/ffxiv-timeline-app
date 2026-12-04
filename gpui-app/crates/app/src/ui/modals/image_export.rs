//! The Image Export modal.
//!
//! Entry: `cx.new(|cx| ImageExportModal::new(window, cx))`. The modal host (`app/root.rs`)
//! creates the view when the modal opens and drops it when `AppState::close_modal` runs, so
//! the title is re-seeded to the fight name on every open (never persisted); the persisted
//! `auto_hide_empty_rows` option is written straight to the Image Export options.
//!
//! WYSIWYG: Save and Copy rasterise the Simple grid as the Simple view currently shows it
//! (see `ui::share_image`). While a capture or delivery is in flight (`busy`) the buttons are
//! disabled and Escape / the backdrop / the `×` do not close the modal.

use std::{cell::Cell, rc::Rc, time::Duration};

use gpui::{
    div, prelude::*, ClipboardItem, Context, Entity, Focusable as _, FontWeight, Image,
    ImageFormat, IntoElement, KeyDownEvent, Render, SharedString, Subscription, Window,
};
use gpui_component::input::{InputEvent, InputState};

use ffxiv_timeline_core::{
    logic::share_image::sanitize_filename, persistence::storage::FileFilter,
    prefs::image_export_options::ImageExportOption,
};

use super::form_input::{input_state, plain_input, InputLook};
use crate::{
    app::{dialogs, state::AppState},
    ui::{
        buttons::ButtonClass,
        checkbox::Checkbox,
        controls::{ButtonLook, CssButton},
        modal::{modal_title, Modal, TitleStyle},
        share_image::{self, CaptureOptions},
        shared::observe_state,
        text::letter_spaced_upper,
        theme::{self, rgb_hex},
    },
};

/// The title input: padding `0.35rem 0.5rem`, font 0.9rem.
const TITLE_INPUT: InputLook = InputLook {
    pad_x: 0.5,
    pad_y: 0.35,
    font: 0.9,
};

/// The save dialog's file filter.
const PNG_FILTER: FileFilter = FileFilter {
    name: "PNG Image",
    extensions: &["png"],
};

/// The Windows default title of a save dialog opened without one.
const SAVE_DIALOG_TITLE: &str = "Save As";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Idle,
    Capturing,
    Copying,
    Saving,
    Saved,
    Copied,
    SaveError,
    CopyError,
}

impl Status {
    /// The status line text.
    fn text(self) -> &'static str {
        match self {
            Status::Idle => "",
            Status::Capturing => "Capturing\u{2026}",
            Status::Copying => "Copying\u{2026}",
            Status::Saving => "Saving\u{2026}",
            Status::Saved => "Saved",
            Status::Copied => "Copied!",
            Status::SaveError => "Save failed",
            Status::CopyError => "Copy failed",
        }
    }

    fn is_error(self) -> bool {
        matches!(self, Status::SaveError | Status::CopyError)
    }
}

pub struct ImageExportModal {
    title: Entity<InputState>,
    status: Status,
    /// Bumped on every status change so a stale flash timer does nothing.
    status_generation: u64,
    /// Shared with the modal's close handler (a capture or delivery is in flight).
    busy: Rc<Cell<bool>>,
    focused_title: bool,
    _subs: Vec<Subscription>,
}

fn close(cx: &mut gpui::App) {
    AppState::get(cx).update(cx, |s, cx| s.close_modal(cx));
}

impl ImageExportModal {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (_, state_sub) = observe_state(cx);
        // The title starts as the timeline name, else the boss name.
        let seed = AppState::get(cx)
            .read(cx)
            .timeline()
            .map_or_else(String::new, |t| {
                if t.metadata.name.is_empty() {
                    t.metadata.boss_name.clone()
                } else {
                    t.metadata.name.clone()
                }
            });
        let title = input_state(seed, "(no title)", window, cx);
        let title_sub = cx.subscribe_in(&title, window, |_, _, event, _, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Self {
            title,
            status: Status::Idle,
            status_generation: 0,
            busy: Rc::new(Cell::new(false)),
            focused_title: false,
            _subs: vec![state_sub, title_sub],
        }
    }

    /// Closes the modal unless a capture or delivery is in flight.
    fn request_close(busy: &Cell<bool>, cx: &mut gpui::App) {
        if !busy.get() {
            close(cx);
        }
    }

    fn set_status(&mut self, status: Status, cx: &mut Context<Self>) {
        self.status = status;
        self.status_generation += 1;
        cx.notify();
    }

    /// Shows `status`, then falls back to idle after `ms`.
    fn flash_status(&mut self, status: Status, ms: u64, cx: &mut Context<Self>) {
        self.set_status(status, cx);
        let generation = self.status_generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(ms))
                .await;
            this.update(cx, |this, cx| {
                if this.status_generation == generation {
                    this.set_status(Status::Idle, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn title_text(&self, cx: &gpui::App) -> String {
        self.title.read(cx).value().to_string()
    }

    /// Starts a capture: the status line reads "Capturing…" while the raster runs.
    fn start_capture(&mut self, cx: &mut Context<Self>) -> CaptureOptions {
        let auto_hide = AppState::get(cx)
            .read(cx)
            .image_export_options()
            .auto_hide_empty_rows;
        self.set_status(Status::Capturing, cx);
        CaptureOptions {
            title: self.title_text(cx),
            content: share_image::grid_content(auto_hide),
        }
    }

    /// Captures the grid and saves it as a PNG through the save dialog.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.replace(true) {
            return;
        }
        let options = self.start_capture(cx);
        let default_name = format!(
            "{}.png",
            Some(sanitize_filename(&options.title))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "timeline".into())
        );
        cx.spawn_in(window, async move |this, cx| {
            let captured = share_image::capture(options, cx).await;
            let outcome = async {
                let png = share_image::encode_png(captured?, cx).await?;
                this.update(cx, |this, cx| this.set_status(Status::Idle, cx))
                    .map_err(|e| e.to_string())?;
                let pick = this
                    .update_in(cx, |_, window, _| {
                        dialogs::save_file(window, SAVE_DIALOG_TITLE, &default_name, &PNG_FILTER)
                    })
                    .map_err(|e| e.to_string())?;
                // The user cancelled the save dialog: no status flash.
                let Some(path) = pick.await else {
                    return Ok(None);
                };
                this.update(cx, |this, cx| this.set_status(Status::Saving, cx))
                    .map_err(|e| e.to_string())?;
                let write = cx
                    .background_executor()
                    .spawn(async move { std::fs::write(path, png) });
                write.await.map_err(|e| e.to_string())?;
                Ok::<_, String>(Some(()))
            }
            .await;
            this.update(cx, |this, cx| {
                this.busy.set(false);
                match outcome {
                    Ok(Some(())) => this.flash_status(Status::Saved, 2000, cx),
                    Ok(None) => this.set_status(Status::Idle, cx),
                    Err(e) => {
                        eprintln!("Image save failed: {e}");
                        this.flash_status(Status::SaveError, 2500, cx);
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// Captures the grid and copies it to the clipboard as a PNG.
    fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.replace(true) {
            return;
        }
        let options = self.start_capture(cx);
        cx.spawn_in(window, async move |this, cx| {
            let captured = share_image::capture(options, cx).await;
            let outcome = async {
                let png = share_image::encode_png(captured?, cx).await?;
                this.update(cx, |this, cx| {
                    this.set_status(Status::Copying, cx);
                    share_image::write_clipboard(
                        cx,
                        ClipboardItem::new_image(&Image::from_bytes(ImageFormat::Png, png)),
                    );
                })
                .map_err(|e| e.to_string())
            }
            .await;
            this.update(cx, |this, cx| {
                this.busy.set(false);
                match outcome {
                    Ok(()) => this.flash_status(Status::Copied, 2000, cx),
                    Err(e) => {
                        eprintln!("Image copy failed: {e}");
                        this.flash_status(Status::CopyError, 2500, cx);
                    }
                }
            })
            .ok();
        })
        .detach();
    }
}

impl Render for ImageExportModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Focus the title on open; nothing is selected, the caret ends up after the seeded
        // text.
        if !self.focused_title {
            self.focused_title = true;
            let handle = self.title.focus_handle(cx);
            let this = cx.entity();
            window.defer(cx, move |window, cx| {
                window.focus(&handle, cx);
                this.update(cx, |_, cx| cx.notify());
            });
        }

        let busy = self.busy.get();
        let auto_hide = AppState::get(cx)
            .read(cx)
            .image_export_options()
            .auto_hide_empty_rows;
        let status = self.status;

        let busy_flag = self.busy.clone();
        let escape = {
            let busy_flag = busy_flag.clone();
            move |_: &mut Self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>| {
                if ev.keystroke.key == "escape" {
                    Self::request_close(&busy_flag, cx);
                    cx.stop_propagation();
                }
            }
        };
        let title_input = plain_input(
            "image-export-title",
            &self.title,
            TITLE_INPUT,
            false,
            window,
            cx,
        )
        .on_key_down(cx.listener(escape));

        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .child(modal_title(window, "Export Image", TitleStyle::Caps))
            .child({
                let busy_flag = busy_flag.clone();
                CssButton::new(
                    "image-export-close",
                    ButtonLook::Class(ButtonClass::CloseGlyph),
                )
                .label("\u{00d7}")
                .disabled(busy)
                .on_click(move |_, _, cx| Self::request_close(&busy_flag, cx))
            });

        let hint = div()
            .flex_none()
            .text_size(theme::rem(0.8))
            .line_height(theme::line_height(0.0, 0.8))
            .text_color(rgb_hex(theme::TEXT_MUTED))
            .child("Captures the Simple view exactly as shown. Exported .png is fit to scale.");

        // The caption, then the input, 0.4rem apart.
        let field = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(theme::rem(0.4))
            .child(
                div()
                    .text_size(theme::rem(0.7))
                    .line_height(theme::line_height(0.0, 0.7))
                    .font_weight(FontWeight(600.))
                    .text_color(rgb_hex(theme::TEXT_CAPTION))
                    .child(letter_spaced_upper(
                        window,
                        SharedString::from("Title"),
                        0.05,
                        0.7,
                        FontWeight(600.),
                    )),
            )
            .child(title_input);

        let option = Checkbox::new("image-export-hide-empty")
            .checked(auto_hide)
            .label(
                "Hide mitigation-free rows",
                rgb_hex(theme::TEXT_LABEL),
                0.85,
                0.4,
            )
            .on_change(|value, _, cx| {
                AppState::get(cx).update(cx, |s, cx| {
                    s.update_image_export_options(cx, |store| {
                        store.set_option(ImageExportOption::AutoHideEmptyRows(value));
                    });
                });
            });

        let status_text = div()
            .mr_auto()
            .text_size(theme::rem(0.8))
            .line_height(theme::line_height(0.0, 0.8))
            .text_color(rgb_hex(if status.is_error() {
                theme::STATUS_ERROR
            } else {
                theme::STATUS_OK
            }))
            .child(status.text());

        let actions = div()
            .flex()
            .flex_none()
            .justify_end()
            .items_center()
            .gap(theme::rem(0.75))
            .child(status_text)
            .child(
                CssButton::new(
                    "image-export-save",
                    ButtonLook::Class(ButtonClass::FormPrimary),
                )
                .label("Save")
                .disabled(busy)
                .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
            .child(
                CssButton::new(
                    "image-export-copy",
                    ButtonLook::Class(ButtonClass::FormPrimary),
                )
                .label("Copy")
                .disabled(busy)
                .on_click(cx.listener(|this, _, window, cx| this.copy(window, cx))),
            )
            .child({
                let busy_flag = busy_flag.clone();
                CssButton::new(
                    "image-export-cancel",
                    ButtonLook::Class(ButtonClass::ImageExportCancel),
                )
                .label("Close")
                .disabled(busy)
                .on_click(move |_, _, cx| Self::request_close(&busy_flag, cx))
            });

        Modal::new("image-export", 420.)
            .max_height_vh(0.85)
            .on_close({
                let busy_flag = busy_flag.clone();
                move |_, cx| Self::request_close(&busy_flag, cx)
            })
            .child(header)
            .child(hint)
            .child(field)
            .child(option)
            .child(actions)
    }
}
