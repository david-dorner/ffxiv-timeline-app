//! A deferred layer that stays clipped to the scroll viewport it was created in.
//!
//! The mit picker paints over the pinned header and the rows below it, but never outside the
//! scroll box. `gpui::deferred` alone would escape the box; this keeps the content mask (the
//! same idea as the canvas' sticky layers).

use gpui::{
    AnyElement, App, Bounds, Element, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    Pixels, Window,
};

pub struct ClippedLayer {
    child: Option<AnyElement>,
    priority: usize,
}

/// Paints `child` after everything that is not deferred, at `priority`, clipped like its parent.
pub fn clipped_layer(priority: usize, child: impl IntoElement) -> ClippedLayer {
    ClippedLayer {
        child: Some(child.into_any_element()),
        priority,
    }
}

impl Element for ClippedLayer {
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
        _bounds: Bounds<Pixels>,
        _state: &mut (),
        window: &mut Window,
        _cx: &mut App,
    ) {
        if let Some(child) = self.child.take() {
            let offset = window.element_offset();
            let mask = window.content_mask();
            window.defer_draw(child, offset, self.priority, Some(mask));
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        _prepaint: &mut (),
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }
}
