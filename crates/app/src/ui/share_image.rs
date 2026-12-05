//! Rasterising the Simple grid to a PNG (Image Export).
//!
//! The capture renders the grid in a second, never-shown gpui window (`show: false`, so
//! nothing ever appears on screen), sized to the whole grid regardless of the live scroll
//! position, and reads the frame back with `Window::render_to_image` (the DirectX
//! renderer's off-screen read-back, enabled through the `test-support` feature of
//! `gpui-windows` in `Cargo.toml`).
//!
//! Pipeline (`capture`): open the hidden window -> draw once so the content reports its
//! natural size -> resize the window to that size -> draw again -> read the frame back ->
//! crop to the content -> encode PNG. The optional title band is part of the rendered
//! content (a `TITLE_BAND_PX` high strip in the page background, the title in bold
//! `TITLE_FONT_PX` text `TITLE_PAD_PX` from the left, vertically centred). Pure helpers
//! (pixel ratio, file names) are `ffxiv_timeline_core::logic::share_image`.

use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    io::Cursor,
    rc::Rc,
    time::Duration,
};

use gpui::{
    canvas, div, point, prelude::*, px, size, AnyView, AnyWindowHandle, AsyncApp, Bounds,
    ClipboardEntry, ClipboardItem, Context, Entity, FontWeight, IntoElement, Modifiers,
    MouseMoveEvent, Pixels, PlatformInput, Point, Render, Size, Window, WindowKind, WindowOptions,
};
use gpui_component::Root;
use image::{ImageFormat, RgbaImage};

use ffxiv_timeline_core::{
    domain::types::{JobOrUnset, TimelineFile},
    logic::share_image::{
        clamp_pixel_ratio, tank_self_cooldown_ids, MAX_CANVAS_PX, TITLE_BAND_PX, TITLE_FONT_PX,
        TITLE_PAD_PX,
    },
};

use crate::{
    app::state::AppState,
    ui::{
        simple_grid::{
            model::{DisplayOptions, GridItem, GridModel, RowFilter},
            StaticGrid,
        },
        theme::{self, rgb_hex},
    },
};

/// Builds the capture window's content view.
pub type ContentBuilder = Box<dyn FnOnce(&mut Window, &mut gpui::App) -> AnyView>;

/// What the capture needs from the Image Export modal.
pub struct CaptureOptions {
    /// `""` (or blank) means no title band.
    pub title: String,
    /// Builds the content to rasterise in the capture window: the Simple grid in its export
    /// form (the editing chrome dropped, mitigation-free rows dropped when
    /// `auto_hide_empty_rows` is on). It must lay out at its natural size.
    pub content: ContentBuilder,
}

/// The capture window's root view: the optional title band above the content, laid out at
/// natural size and shifted by `offset` (the tile being captured), reporting its size
/// through `measured`.
struct CaptureRoot {
    title: String,
    content: AnyView,
    measured: Rc<Cell<Option<Size<Pixels>>>>,
    /// Logical pixels of the content that are scrolled out of the window's top-left corner.
    offset: Point<Pixels>,
}

impl Render for CaptureRoot {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let measured = self.measured.clone();
        let band = (!self.title.trim().is_empty()).then(|| {
            // Zero width with a full-width minimum: the band spans the grid but never widens it.
            div()
                .flex_none()
                .w_0()
                .min_w_full()
                .h(px(TITLE_BAND_PX as f32))
                .overflow_hidden()
                .flex()
                .items_center()
                .pl(px(TITLE_PAD_PX as f32))
                // Centres the em box rather than the line box: the em box sits 2.5px above
                // the centre of the line box, hence the 5px bottom padding.
                .pb(px(5.))
                .text_size(px(TITLE_FONT_PX as f32))
                .line_height(theme::line_height(0.0, TITLE_FONT_PX as f32 / theme::REM))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb_hex(theme::TEXT))
                .whitespace_nowrap()
                .child(self.title.clone())
        });
        div()
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_row()
            .items_start()
            .bg(rgb_hex(theme::BG_APP))
            .text_color(rgb_hex(theme::TEXT))
            .font_family(theme::FONT_FAMILY)
            .text_size(theme::fs_base())
            .child(
                div()
                    .relative()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .ml(-self.offset.x)
                    .mt(-self.offset.y)
                    .children(band)
                    .child(self.content.clone())
                    .child(
                        canvas(
                            move |bounds, _, _| measured.set(Some(bounds.size)),
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    ),
            )
    }
}

/// The window is a viewport of this many device pixels per side and the grid is captured
/// tile by tile: a window cannot be larger than the desktop (Windows clamps it), the grid
/// can be.
const TILE: f32 = 1000.;

/// One frame at 60 Hz: the pause that lets the UI repaint between heavy steps.
const FRAME: Duration = Duration::from_millis(16);

/// How long to wait for the OS to apply a window resize before giving up.
const RESIZE_TIMEOUT: Duration = Duration::from_secs(3);

/// Rasterise the Simple grid. Runs on the foreground executor (`cx.spawn`); the window is
/// always closed again, also on failure.
pub async fn capture(options: CaptureOptions, cx: &mut AsyncApp) -> Result<RgbaImage, String> {
    // Let the caller's "Capturing…" status paint before the main thread gets busy.
    cx.background_executor().timer(FRAME).await;
    let measured: Rc<Cell<Option<Size<Pixels>>>> = Rc::default();
    let root: Rc<RefCell<Option<Entity<CaptureRoot>>>> = Rc::default();
    let CaptureOptions { title, content } = options;
    let window_options = WindowOptions {
        window_bounds: Some(gpui::WindowBounds::Windowed(Bounds::new(
            point(px(0.), px(0.)),
            size(px(TILE), px(TILE)),
        ))),
        focus: false,
        show: false,
        kind: WindowKind::PopUp,
        is_resizable: false,
        is_movable: false,
        is_minimizable: false,
        ..Default::default()
    };
    let handle = cx.update(|cx| {
        let (measured, root) = (measured.clone(), root.clone());
        cx.open_window(window_options, move |window, cx| {
            let content = content(window, cx);
            let view = cx.new(|_| CaptureRoot {
                title,
                content,
                measured,
                offset: Point::default(),
            });
            *root.borrow_mut() = Some(view.clone());
            cx.new(|cx| Root::new(view, window, cx))
        })
    });
    let handle = handle.map_err(|e| format!("could not open the capture window: {e}"))?;
    let any = handle.into();
    park_pointer(any, cx);

    let built = root.borrow().clone();
    let result = match built {
        Some(root) => render(any, &root, &measured, cx).await,
        None => Err("the capture window has no content".into()),
    };
    cx.update(|cx| {
        cx.update_window(any, |_, window, _| window.remove_window())
            .ok();
    });
    result
}

/// A window takes the real cursor's position whenever its bounds change, which would paint a
/// hover tint on the row under it; park the pointer far outside the window instead.
fn park_pointer(any: AnyWindowHandle, cx: &mut AsyncApp) {
    cx.update(|cx| {
        cx.update_window(any, |_, window, cx| {
            let away = point(px(-1.0e6), px(-1.0e6));
            window.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: away,
                    pressed_button: None,
                    modifiers: Modifiers::default(),
                }),
                cx,
            );
        })
        .ok();
    });
}

/// Draw the window once now (the platform only requests frames for visible windows).
fn draw(any: AnyWindowHandle, cx: &mut AsyncApp) -> Result<(Size<Pixels>, f32), String> {
    cx.update(|cx| {
        cx.update_window(any, |_, window, cx| {
            let needed = window.draw(cx);
            needed.clear(cx);
            (window.viewport_size(), window.scale_factor())
        })
    })
    .map_err(|e| format!("capture window gone: {e}"))
}

fn same_size(a: Size<Pixels>, b: Size<Pixels>) -> bool {
    (f32::from(a.width) - f32::from(b.width)).abs() < 1.0
        && (f32::from(a.height) - f32::from(b.height)).abs() < 1.0
}

async fn render(
    any: AnyWindowHandle,
    root: &Entity<CaptureRoot>,
    measured: &Rc<Cell<Option<Size<Pixels>>>>,
    cx: &mut AsyncApp,
) -> Result<RgbaImage, String> {
    // Pass 1: the content reports its natural size (in logical pixels).
    let (mut viewport, platform_scale) = draw(any, cx)?;
    let content = measured.get().ok_or("the capture window never laid out")?;
    // Pixel ratio 2 for crisp text and icons, stepped down so neither dimension exceeds the
    // canvas ceiling (`clamp_pixel_ratio`).
    let ratio = clamp_pixel_ratio(
        f64::from(f32::from(content.width)),
        f64::from(f32::from(content.height)),
        MAX_CANVAS_PX,
    ) as f32;
    if f64::from(f32::from(content.width).max(f32::from(content.height)) * ratio) > MAX_CANVAS_PX {
        return Err("the grid is too large to capture".into());
    }

    // The viewport is one tile of `TILE` device pixels, or the whole content when that is
    // smaller. The platform window is sized in the display's logical pixels.
    let tile_w = (f32::from(content.width) * ratio).ceil().min(TILE);
    let tile_h = (f32::from(content.height) * ratio).ceil().min(TILE);
    let tile = size(px(tile_w / platform_scale), px(tile_h / platform_scale));
    if !same_size(viewport, tile) {
        cx.update(|cx| {
            cx.update_window(any, |_, window, _| window.resize(tile))
                .ok();
        });
        let start = std::time::Instant::now();
        while !same_size(viewport, tile) {
            if start.elapsed() > RESIZE_TIMEOUT {
                return Err("the capture window could not be resized".into());
            }
            cx.background_executor()
                .timer(Duration::from_millis(15))
                .await;
            viewport = draw(any, cx)?.0;
        }
    }

    // Render at the pixel ratio whatever the display's scale is: the scene is rasterised at
    // `ratio` device pixels per logical pixel into the platform window's render target.
    cx.update(|cx| {
        cx.update_window(any, |_, window, _| window.set_scale_factor(ratio))
            .ok();
    });
    park_pointer(any, cx);
    draw(any, cx)?;
    let content = measured.get().ok_or("the capture window never laid out")?;
    let device_w = (f32::from(content.width) * ratio).ceil().max(1.0) as u32;
    let device_h = (f32::from(content.height) * ratio).ceil().max(1.0) as u32;
    if f64::from(device_w.max(device_h)) > MAX_CANVAS_PX {
        return Err("the grid is too large to capture".into());
    }

    // Tile by tile: shift the content, draw, read the frame back, paste the visible part.
    let mut out = RgbaImage::new(device_w, device_h);
    let mut y = 0_u32;
    let mut step_y = 1_u32;
    while y < device_h {
        let mut x = 0_u32;
        while x < device_w {
            let at = point(px(x as f32 / ratio), px(y as f32 / ratio));
            cx.update(|cx| {
                root.update(cx, |root, cx| {
                    root.offset = at;
                    cx.notify();
                })
            });
            park_pointer(any, cx);
            let frame = cx
                .update(|cx| {
                    cx.update_window(any, |_, window, cx| {
                        let needed = window.draw(cx);
                        needed.clear(cx);
                        window.render_to_image()
                    })
                })
                .map_err(|e| format!("capture window gone: {e}"))?
                .map_err(|e| format!("render failed: {e}"))?;
            let w = frame.width().min(device_w - x);
            let h = frame.height().min(device_h - y);
            let part = image::imageops::crop_imm(&frame, 0, 0, w, h).to_image();
            image::imageops::replace(&mut out, &part, i64::from(x), i64::from(y));
            x += frame.width().max(1);
            step_y = frame.height().max(1);
            cx.background_executor()
                .timer(Duration::from_millis(1))
                .await;
        }
        y += step_y;
    }

    Ok(out)
}

/// PNG bytes of a captured image, encoded on a background thread (a large grid takes a
/// moment to compress).
pub async fn encode_png(image: RgbaImage, cx: &AsyncApp) -> Result<Vec<u8>, String> {
    cx.background_executor()
        .spawn(async move {
            let mut png = Vec::new();
            image
                .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
                .map(|()| png)
                .map_err(|e| format!("PNG encoding failed: {e}"))
        })
        .await
}

/// Writes `item` to the clipboard. Development aid for off-screen
/// verification (like the scripted dialogs): with `FFXIV_TIMELINE_CLIPBOARD_DIR` set the item
/// is written to `clipboard.txt` / `clipboard.png` in that folder instead of the real
/// clipboard, which holds the user's own data. Off-screen runs default to the data dir.
pub fn write_clipboard(cx: &mut gpui::App, item: ClipboardItem) {
    let dir = std::env::var_os("FFXIV_TIMELINE_CLIPBOARD_DIR")
        .or_else(|| {
            super::offscreen()
                .then(|| std::env::var_os("FFXIV_TIMELINE_DATA_DIR"))
                .flatten()
        })
        .map(std::path::PathBuf::from);
    let Some(dir) = dir else {
        cx.write_to_clipboard(item);
        return;
    };
    for entry in item.entries() {
        let (name, bytes) = match entry {
            ClipboardEntry::String(text) => ("clipboard.txt", text.text().as_bytes().to_vec()),
            ClipboardEntry::Image(image) => ("clipboard.png", image.bytes().to_vec()),
            _ => continue,
        };
        if let Err(e) =
            std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join(name), bytes))
        {
            eprintln!("clipboard stand-in write failed: {e}");
        }
    }
}

/// What an image holds beyond the live view's own settings. Kept for the session only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExportSelection {
    /// The phase to export (its id), `None` for every phase.
    pub phase_id: Option<String>,
    /// Boss ability types whose rows are left out.
    pub hidden_type_ids: HashSet<String>,
    /// Leave out the roster slots with no job.
    pub hide_unset_slots: bool,
    /// Leave out the casts of tank slots that reach nobody but the tank.
    pub exclude_tank_cooldowns: bool,
}

impl ExportSelection {
    /// The selected phase as an ordinal (1-based); a phase that is gone counts as none.
    pub fn phase_ordinal(&self, timeline: &TimelineFile) -> Option<usize> {
        let id = self.phase_id.as_deref()?;
        timeline
            .phases
            .iter()
            .position(|p| p.id == id)
            .map(|i| i + 1)
    }

    /// The selection with whatever the timeline no longer has dropped.
    pub fn pruned(mut self, timeline: &TimelineFile) -> Self {
        if self.phase_ordinal(timeline).is_none() {
            self.phase_id = None;
        }
        self.hidden_type_ids
            .retain(|id| timeline.boss_ability_types.iter().any(|t| &t.id == id));
        self
    }
}

/// The content the capture window renders: the Simple grid in its export form (`StaticGrid`:
/// no toolbar, add overlays, placement slots, filler column or selection). The live view's
/// column width, icon size, hidden slots and Coverage marker setting apply, and a cast is
/// listed only while one of its effects goes. `selection` narrows the rows; with
/// `auto_hide_empty_rows` the rows without any chip are dropped (Phase headers stay with
/// the rows left). The rows are striped again so the stripes stay even.
pub fn grid_content(auto_hide_empty_rows: bool, selection: ExportSelection) -> ContentBuilder {
    Box::new(move |_, cx| {
        let state = AppState::get(cx).read(cx);
        let timeline = state.timeline();
        let view = state.view().clone();
        let colors = state.ability_colors().clone();
        let evaluation = state.evaluation();
        let display = DisplayOptions {
            column_width: view.column_width.column_width as f32,
            icon_size: view.simple_icon_size.icon_size as f32,
            show_coverage_markers: view.coverage_markers.show_coverage_markers,
        };
        let Some(timeline) = timeline else {
            return cx.new(|_| gpui::Empty).into();
        };
        let mut hidden_slots = view.lanes.hidden_slot_ids.clone();
        if selection.hide_unset_slots {
            hidden_slots.extend(
                timeline
                    .roster
                    .iter()
                    .filter(|s| s.job == JobOrUnset::Unset)
                    .map(|s| s.id.clone()),
            );
        }
        let selection = selection.pruned(&timeline);
        let hidden_mit_ids = if selection.exclude_tank_cooldowns {
            tank_self_cooldown_ids(&timeline.roster, &timeline.mitigation_instances)
        } else {
            HashSet::new()
        };
        let mut model = GridModel::build_filtered(
            &timeline,
            &hidden_slots,
            display.show_coverage_markers,
            None,
            &colors,
            Some(&evaluation),
            Some(RowFilter {
                phase_ordinal: selection.phase_ordinal(&timeline),
                hidden_type_ids: &selection.hidden_type_ids,
                hidden_mit_ids: &hidden_mit_ids,
            }),
        );
        if auto_hide_empty_rows {
            model
                .items
                .retain(|item| !matches!(item, GridItem::Hit(row) if row.empty));
        }
        let mut stripe = 0;
        for item in &mut model.items {
            if let GridItem::Hit(row) = item {
                row.row_index = stripe;
                stripe += 1;
            }
        }
        cx.new(|_| StaticGrid::new(model, display)).into()
    })
}
