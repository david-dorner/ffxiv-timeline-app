//! Development-only frame timing. With `FFXIV_TIMELINE_PERF=<file>` every frame appends one line
//! to that file; without it nothing is measured and the wrapper costs a single branch.
//!
//! Line format: `epoch_ms layout_us compute_us prepaint_us paint_us [scope=us ...]`, where
//! `layout` is every view's `render` plus element layout requests, `compute` the layout solver
//! and `scope=` the time spent inside the named [`scope`] guards that frame.

use std::{
    cell::{Cell, RefCell},
    io::Write,
    sync::OnceLock,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, Window,
};

fn target() -> Option<&'static str> {
    static TARGET: OnceLock<Option<String>> = OnceLock::new();
    TARGET
        .get_or_init(|| std::env::var("FFXIV_TIMELINE_PERF").ok())
        .as_deref()
}

/// Whether frame timing is switched on.
pub fn enabled() -> bool {
    target().is_some()
}

thread_local! {
    static SCOPES: RefCell<Vec<(&'static str, u64)>> = const { RefCell::new(Vec::new()) };
    static PHASES: Cell<[u64; 4]> = const { Cell::new([0; 4]) };
}

/// Adds the time between its creation and its drop to `name` for the current frame.
pub struct Scope {
    name: &'static str,
    start: Option<Instant>,
}

pub fn scope(name: &'static str) -> Scope {
    Scope {
        name,
        start: enabled().then(Instant::now),
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        if let Some(start) = self.start {
            let us = start.elapsed().as_micros() as u64;
            SCOPES.with(|s| {
                let mut s = s.borrow_mut();
                match s.iter_mut().find(|(n, _)| *n == self.name) {
                    Some((_, total)) => *total += us,
                    None => s.push((self.name, us)),
                }
            });
        }
    }
}

/// Counts one occurrence of `name` this frame (reported as a plain number, not microseconds).
pub fn count(name: &'static str) {
    if enabled() {
        SCOPES.with(|s| {
            let mut s = s.borrow_mut();
            match s.iter_mut().find(|(n, _)| *n == name) {
                Some((_, total)) => *total += 1,
                None => s.push((name, 1)),
            }
        });
    }
}

/// Appends a `# <epoch_ms> <name>` line (start-up stages).
pub fn stage(name: &str) {
    let Some(path) = target() else {
        return;
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "# {now} {name}");
    }
}

fn write_frame(phases: [u64; 4]) {
    let Some(path) = target() else {
        return;
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let mut line = format!(
        "{now} {} {} {} {}",
        phases[0], phases[1], phases[2], phases[3]
    );
    SCOPES.with(|s| {
        for (name, us) in s.borrow_mut().drain(..) {
            line.push_str(&format!(" {name}={us}"));
        }
    });
    line.push('\n');
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = file.write_all(line.as_bytes());
    }
}

/// Wraps the root element of the window and times its layout, solve, prepaint and paint.
pub struct FrameTimer {
    child: AnyElement,
}

pub fn frame_timer(child: impl IntoElement) -> FrameTimer {
    FrameTimer {
        child: child.into_any_element(),
    }
}

impl Element for FrameTimer {
    type RequestLayoutState = Option<(Instant, Instant)>;
    type PrepaintState = Option<(Instant, Instant, Instant)>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        if !enabled() {
            return (self.child.request_layout(window, cx), None);
        }
        let start = Instant::now();
        let layout = self.child.request_layout(window, cx);
        (layout, Some((start, Instant::now())))
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let Some((start, end)) = *layout else {
            self.child.prepaint(window, cx);
            return None;
        };
        let begin = Instant::now();
        self.child.prepaint(window, cx);
        let done = Instant::now();
        PHASES.with(|p| {
            p.set([
                (end - start).as_micros() as u64,
                (begin - end).as_micros() as u64,
                (done - begin).as_micros() as u64,
                0,
            ])
        });
        Some((start, end, done))
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if prepaint.is_none() {
            self.child.paint(window, cx);
            return;
        }
        let begin = Instant::now();
        self.child.paint(window, cx);
        let paint = begin.elapsed().as_micros() as u64;
        let mut phases = PHASES.with(Cell::get);
        phases[3] = paint;
        write_frame(phases);
    }
}
