//! The Image Export modal.
//!
//! Entry: `cx.new(|cx| ImageExportModal::new(window, cx))`. The modal host (`app/root.rs`)
//! creates the view when the modal opens and drops it when `AppState::close_modal` runs, so
//! the title is re-seeded to the fight name on every open (never persisted); the persisted
//! `auto_hide_empty_rows` option is written straight to the Image Export options.
//!
//! WYSIWYG: Save and Copy rasterise the Simple grid as the Simple view currently shows it
//! (see `ui::share_image`), narrowed by the choices of this modal: one phase or all, the
//! mechanics to include, whether unset slots appear and whether tank cooldowns that only
//! cover the tank itself are left out. Those choices are kept for the
//! session (not in the timeline file, not on disk). While a capture or delivery is in flight (`busy`) the buttons are
//! disabled and Escape / the backdrop / the `×` do not close the modal.

use std::{cell::Cell, cell::RefCell, rc::Rc, time::Duration};

use gpui::{
    div, prelude::*, px, ClipboardItem, Context, Entity, Focusable as _, FontWeight, Image,
    ImageFormat, IntoElement, KeyDownEvent, Render, SharedString, Subscription, Window,
};
use gpui_component::{
    input::{InputEvent, InputState},
    scroll::ScrollableElement as _,
};

use ffxiv_timeline_core::{
    logic::{
        share_image::{export_mechanics, filter_render_items, sanitize_filename},
        simple_grid::{build_render_items, sort_rows, RenderItem},
    },
    persistence::storage::FileFilter,
    prefs::image_export_options::ImageExportOption,
};

use super::form_input::{input_state, plain_input, InputLook};
use crate::{
    app::{dialogs, state::AppState},
    ui::{
        buttons::ButtonKind,
        checkbox::Checkbox,
        controls::{AppButton, ButtonLook},
        modal::{modal_title, Modal, TitleStyle},
        share_image::{self, CaptureOptions, ExportSelection},
        shared::observe_state,
        text::letter_spaced_upper,
        theme::{self, rgb_hex},
        toggle::ToolbarToggle,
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

thread_local! {
    /// The choices of the last export in this session; the modal starts from them.
    static SESSION_SELECTION: RefCell<ExportSelection> = RefCell::default();
}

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
    selection: ExportSelection,
    status: Status,
    /// Bumped on every status change so a stale flash timer does nothing.
    status_generation: u64,
    /// Shared with the modal's close handler (a capture or delivery is in flight).
    busy: Rc<Cell<bool>>,
    focused_title: bool,
    _subs: Vec<Subscription>,
}

/// A caption (small, spaced capitals), then the control, 0.4rem apart.
fn captioned(
    window: &Window,
    caption: &'static str,
    control: gpui::AnyElement,
) -> gpui::AnyElement {
    div()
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
                    SharedString::from(caption),
                    0.05,
                    0.7,
                    FontWeight(600.),
                )),
        )
        .child(control)
        .into_any_element()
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
        let selection = AppState::get(cx)
            .read(cx)
            .timeline()
            .map(|t| SESSION_SELECTION.with(|s| s.borrow().clone()).pruned(&t))
            .unwrap_or_default();
        let title_sub = cx.subscribe_in(&title, window, |_, _, event, _, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Self {
            title,
            selection,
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

    /// Changes the selection and keeps it for the next time the modal opens.
    fn change_selection(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut ExportSelection),
    ) {
        change(&mut self.selection);
        SESSION_SELECTION.with(|s| *s.borrow_mut() = self.selection.clone());
        cx.notify();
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
            content: share_image::grid_content(auto_hide, self.selection.clone()),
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
                AppButton::new(
                    "image-export-close",
                    ButtonLook::Kind(ButtonKind::CloseGlyph),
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
            .child("Captures the Simple view as shown, narrowed by the choices below. Hiding a phase or a mechanic only removes rows: a cast that started on a removed row still shows its faded coverage marker on the rows that remain. Exported .png is fit to scale.");

        let field = captioned(window, "Title", title_input.into_any_element());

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

        let (timeline, viewport) = (
            AppState::get(cx).read(cx).timeline(),
            window.viewport_size(),
        );
        let selection = self.selection.clone();
        let this = cx.entity();
        let mut choices = Vec::new();
        let mut no_rows = false;
        if let Some(tl) = timeline {
            let phase_ordinal = selection.phase_ordinal(&tl);
            let kept = filter_render_items(
                build_render_items(
                    &tl.boss_ability_instances,
                    &sort_rows(&tl.boss_ability_instances),
                    &tl.phases,
                ),
                &tl.boss_ability_instances,
                &tl.phases,
                phase_ordinal,
                &selection.hidden_type_ids,
            );
            no_rows = !kept.iter().any(|i| matches!(i, RenderItem::Hit { .. }));

            if !tl.phases.is_empty() {
                let toggle = |id: String, label: String, phase: Option<String>| {
                    let this = this.clone();
                    let selected = selection.phase_id == phase;
                    ToolbarToggle::new(id, label)
                        .selected(selected)
                        .on_click(move |_, _, cx| {
                            let phase = phase.clone();
                            this.update(cx, |t, cx| t.change_selection(cx, |s| s.phase_id = phase));
                        })
                        .into_any_element()
                };
                let mut toggles = vec![toggle("image-export-phase-all".into(), "All".into(), None)];
                toggles.extend(tl.phases.iter().enumerate().map(|(i, p)| {
                    toggle(
                        format!("image-export-phase-{i}"),
                        format!("P{} {}", i + 1, p.name),
                        Some(p.id.clone()),
                    )
                }));
                choices.push(captioned(
                    window,
                    "Phase",
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(theme::rem(0.3))
                        .children(toggles)
                        .into_any_element(),
                ));
            }

            let mechanics = export_mechanics(
                &tl.boss_ability_instances,
                &tl.boss_ability_types,
                &tl.phases,
                phase_ordinal,
            );
            if !mechanics.is_empty() {
                let set_all = |id: &'static str, label: &'static str, hide: bool| {
                    let this = this.clone();
                    let ids: Vec<String> = mechanics.iter().map(|(id, _)| id.clone()).collect();
                    ToolbarToggle::new(id, label)
                        .on_click(move |_, _, cx| {
                            let ids = ids.clone();
                            this.update(cx, |t, cx| {
                                t.change_selection(cx, |s| {
                                    for id in ids {
                                        if hide {
                                            s.hidden_type_ids.insert(id);
                                        } else {
                                            s.hidden_type_ids.remove(&id);
                                        }
                                    }
                                })
                            });
                        })
                        .into_any_element()
                };
                let list = mechanics.iter().enumerate().map(|(i, (type_id, name))| {
                    let this = this.clone();
                    let type_id = type_id.clone();
                    Checkbox::new(format!("image-export-mechanic-{i}"))
                        .checked(!selection.hidden_type_ids.contains(&type_id))
                        .label(name.clone(), rgb_hex(theme::TEXT_LABEL), 0.85, 0.4)
                        .on_change(move |include, _, cx| {
                            let type_id = type_id.clone();
                            this.update(cx, |t, cx| {
                                t.change_selection(cx, |s| {
                                    if include {
                                        s.hidden_type_ids.remove(&type_id);
                                    } else {
                                        s.hidden_type_ids.insert(type_id);
                                    }
                                })
                            });
                        })
                });
                choices.push(captioned(
                    window,
                    "Mechanics to include",
                    div()
                        .flex()
                        .flex_col()
                        .gap(theme::rem(0.4))
                        .child(
                            div()
                                .flex()
                                .gap(theme::rem(0.4))
                                .child(set_all("image-export-mechanics-all", "All", false))
                                .child(set_all("image-export-mechanics-none", "None", true)),
                        )
                        .child(
                            div()
                                .id("image-export-mechanics")
                                .flex_none()
                                .max_h(viewport.height * 0.25)
                                .overflow_y_scrollbar()
                                .rounded(px(theme::RADIUS_MD))
                                .border_1()
                                .border_color(rgb_hex(theme::BORDER))
                                .bg(rgb_hex(theme::BG_APP))
                                .px(theme::rem(0.6))
                                .py(theme::rem(0.5))
                                .child(
                                    div().flex().flex_col().gap(theme::rem(0.35)).children(list),
                                ),
                        )
                        .into_any_element(),
                ));
            }
        }
        let unset_option = Checkbox::new("image-export-hide-unset")
            .checked(selection.hide_unset_slots)
            .label(
                "Hide slots without a job",
                rgb_hex(theme::TEXT_LABEL),
                0.85,
                0.4,
            )
            .on_change({
                let this = this.clone();
                move |value, _, cx| {
                    this.update(cx, |t, cx| {
                        t.change_selection(cx, |s| s.hide_unset_slots = value)
                    });
                }
            });

        let tank_option = Checkbox::new("image-export-exclude-tank")
            .checked(selection.exclude_tank_cooldowns)
            .label(
                "Exclude tank cooldowns",
                rgb_hex(theme::TEXT_LABEL),
                0.85,
                0.4,
            )
            .on_change({
                let this = this.clone();
                move |value, _, cx| {
                    this.update(cx, |t, cx| {
                        t.change_selection(cx, |s| s.exclude_tank_cooldowns = value)
                    });
                }
            });

        let status_text = div()
            .mr_auto()
            .text_size(theme::rem(0.8))
            .line_height(theme::line_height(0.0, 0.8))
            .text_color(rgb_hex(
                if status.is_error() || (no_rows && status == Status::Idle) {
                    theme::STATUS_ERROR
                } else {
                    theme::STATUS_OK
                },
            ))
            .child(if no_rows && status == Status::Idle {
                "No rows to export"
            } else {
                status.text()
            });

        let actions = div()
            .flex()
            .flex_none()
            .justify_end()
            .items_center()
            .gap(theme::rem(0.75))
            .child(status_text)
            .child(
                AppButton::new(
                    "image-export-save",
                    ButtonLook::Kind(ButtonKind::FormPrimary),
                )
                .label("Save")
                .disabled(busy || no_rows)
                .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
            .child(
                AppButton::new(
                    "image-export-copy",
                    ButtonLook::Kind(ButtonKind::FormPrimary),
                )
                .label("Copy")
                .disabled(busy || no_rows)
                .on_click(cx.listener(|this, _, window, cx| this.copy(window, cx))),
            )
            .child({
                let busy_flag = busy_flag.clone();
                AppButton::new(
                    "image-export-cancel",
                    ButtonLook::Kind(ButtonKind::ImageExportCancel),
                )
                .label("Close")
                .disabled(busy)
                .on_click(move |_, _, cx| Self::request_close(&busy_flag, cx))
            });

        Modal::new("image-export", 420.)
            .max_height_fraction(0.85)
            .on_close({
                let busy_flag = busy_flag.clone();
                move |_, cx| Self::request_close(&busy_flag, cx)
            })
            .child(header)
            .child(hint)
            .child(field)
            .children(choices)
            .child(option)
            .child(unset_option)
            .child(tank_option)
            .child(actions)
    }
}
