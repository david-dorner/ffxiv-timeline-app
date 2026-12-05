//! Keeps an anchored popover inside the window.
//!
//! A popover is laid out below its anchor by its own absolute position (`top_full()`,
//! `top(px(..))`, ...). [`fit_popover`] wraps it so that, once it is laid out, it flips above
//! the anchor when it does not fit below and is pulled in from the window edges
//! (`logic::popover_placement` holds the rule). The anchor is the element the result is added
//! to as a child, so the popover keeps positioning itself relative to that same box.
//!
//! ```ignore
//! anchor_row.child(fit_popover(popover, POPOVER_PRIORITY))
//! ```

use std::{cell::Cell, rc::Rc};

use gpui::{
    canvas, deferred, div, point, prelude::*, px, AnyElement, App, Bounds, Element,
    GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Window,
};

use ffxiv_timeline_core::logic::popover_placement::{place_popover, Rect};

/// The anchor box of the last prepaint, shared by the probe and the wrapper of one popover.
type AnchorBounds = Rc<Cell<Bounds<Pixels>>>;

/// `popover` painted in a deferred layer at `priority` (above the rest of the window, never
/// clipped by a scroll parent) and kept inside the window. Add the result to the anchor
/// element; the popover's own absolute position is relative to that anchor.
pub fn fit_popover(popover: impl IntoElement, priority: usize) -> AnyElement {
    fit_popover_in(popover, |fit| {
        deferred(fit).with_priority(priority).into_any_element()
    })
}

/// [`fit_popover`] with the layer that paints the popover chosen by the caller (for example
/// one that stays clipped to a scroll box); the popover is then kept inside that clip box.
pub fn fit_popover_in(
    popover: impl IntoElement,
    layer: impl FnOnce(AnyElement) -> AnyElement,
) -> AnyElement {
    let anchor: AnchorBounds = Rc::new(Cell::new(Bounds::default()));
    let fit = Fit {
        child: Some(popover.into_any_element()),
        anchor: anchor.clone(),
    };
    div()
        .absolute()
        .inset_0()
        .child(
            canvas(move |bounds, _, _| anchor.set(bounds), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        )
        .child(layer(fit.into_any_element()))
        .into_any_element()
}

fn rect(b: Bounds<Pixels>) -> Rect {
    Rect::new(
        f32::from(b.origin.x),
        f32::from(b.origin.y),
        f32::from(b.size.width),
        f32::from(b.size.height),
    )
}

/// Layout-transparent: the child is laid out where it asks to be; only its paint position moves.
struct Fit {
    child: Option<AnyElement>,
    anchor: AnchorBounds,
}

impl Element for Fit {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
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
    ) -> (LayoutId, ()) {
        match self.child.as_mut() {
            Some(child) => (child.request_layout(window, cx), ()),
            None => (window.request_layout(gpui::Style::default(), [], cx), ()),
        }
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _state: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(child) = self.child.as_mut() else {
            return;
        };
        let (x, y) = place_popover(
            rect(self.anchor.get()),
            rect(bounds),
            rect(window.content_mask().bounds),
        );
        let offset = point(px(x) - bounds.origin.x, px(y) - bounds.origin.y);
        window.with_element_offset(offset, |window| child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(child) = self.child.as_mut() {
            child.paint(window, cx);
        }
    }
}
