//! Where an anchored popover sits so it stays inside the window.
//!
//! A popover opens below its anchor (the trigger it belongs to). When it does not fit
//! there it flips above the anchor, mirroring the gap, and when it fits neither side it
//! takes the side with more room; either way it is then pulled into the window on both
//! axes. All values are logical pixels in window coordinates.

/// Free space kept between a popover and the window edge.
pub const EDGE_MARGIN: f32 = 4.0;

/// An axis-aligned box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Rect { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
}

/// The top-left corner for a popover laid out at `popover` (its size and its default
/// position, below `anchor`), kept inside `limits` (the window, or the clip box the popover
/// paints in). A popover not placed below the anchor is only pulled inside, never flipped.
pub fn place_popover(anchor: Rect, popover: Rect, limits: Rect) -> (f32, f32) {
    let top = limits.y + EDGE_MARGIN;
    let bottom = limits.bottom() - EDGE_MARGIN;
    let left = limits.x + EDGE_MARGIN;
    let right = limits.right() - EDGE_MARGIN;

    let mut y = popover.y;
    let below = popover.y >= anchor.bottom() - 0.5;
    if below && popover.bottom() > bottom {
        let gap = popover.y - anchor.bottom();
        let above_y = anchor.y - gap - popover.h;
        let room_below = bottom - popover.y;
        let room_above = anchor.y - gap - top;
        if above_y >= top || room_above > room_below {
            y = above_y;
        }
    }
    // Pulled inside; a popover taller or wider than the limits aligns to the top / left.
    let y = y.min(bottom - popover.h).max(top);
    let x = popover.x.min(right - popover.w).max(left);
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Rect = Rect::new(0.0, 0.0, 1000.0, 700.0);

    /// A 100x24 anchor at (200, y) with the popover 6px below it.
    fn below(anchor_y: f32, w: f32, h: f32) -> (Rect, Rect) {
        let anchor = Rect::new(200.0, anchor_y, 100.0, 24.0);
        (anchor, Rect::new(200.0, anchor.bottom() + 6.0, w, h))
    }

    #[test]
    fn stays_below_when_it_fits() {
        let (anchor, popover) = below(100.0, 240.0, 200.0);
        assert_eq!(place_popover(anchor, popover, WINDOW), (200.0, 130.0));
    }

    #[test]
    fn flips_above_at_the_bottom_of_the_window_mirroring_the_gap() {
        let (anchor, popover) = below(650.0, 240.0, 200.0);
        // Above: the popover's bottom is 6px over the anchor's top.
        assert_eq!(
            place_popover(anchor, popover, WINDOW),
            (200.0, 650.0 - 6.0 - 200.0)
        );
    }

    #[test]
    fn a_popover_that_just_fits_below_does_not_flip() {
        let (anchor, popover) = below(400.0, 240.0, 700.0 - EDGE_MARGIN - 430.0);
        assert_eq!(place_popover(anchor, popover, WINDOW).1, 430.0);
    }

    #[test]
    fn one_pixel_too_tall_flips_when_there_is_room_above() {
        let (anchor, popover) = below(400.0, 240.0, 700.0 - EDGE_MARGIN - 430.0 + 1.0);
        assert!(place_popover(anchor, popover, WINDOW).1 < 400.0);
    }

    #[test]
    fn takes_the_roomier_side_when_it_fits_neither_and_stays_inside() {
        // 300px of window: 100px above the anchor, 170px below; a 280px popover fits neither.
        let limits = Rect::new(0.0, 0.0, 1000.0, 300.0);
        let (anchor, popover) = below(100.0, 240.0, 280.0);
        let (_, y) = place_popover(anchor, popover, limits);
        assert_eq!(
            y,
            300.0 - EDGE_MARGIN - 280.0,
            "stays below, pulled up into the window"
        );
        // More room above than below: flips and aligns to the top.
        let (anchor, popover) = below(200.0, 240.0, 280.0);
        let (_, y) = place_popover(anchor, popover, limits);
        assert_eq!(y, EDGE_MARGIN);
    }

    #[test]
    fn a_popover_taller_than_the_window_aligns_to_the_top() {
        let (anchor, popover) = below(300.0, 240.0, 900.0);
        assert_eq!(place_popover(anchor, popover, WINDOW).1, EDGE_MARGIN);
    }

    #[test]
    fn is_pulled_in_from_the_right_and_left_edges() {
        let anchor = Rect::new(900.0, 100.0, 80.0, 24.0);
        let popover = Rect::new(900.0, 130.0, 240.0, 100.0);
        assert_eq!(
            place_popover(anchor, popover, WINDOW).0,
            1000.0 - EDGE_MARGIN - 240.0
        );
        let popover = Rect::new(-50.0, 130.0, 240.0, 100.0);
        assert_eq!(place_popover(anchor, popover, WINDOW).0, EDGE_MARGIN);
    }

    #[test]
    fn a_popover_wider_than_the_window_aligns_to_the_left() {
        let anchor = Rect::new(100.0, 100.0, 80.0, 24.0);
        let popover = Rect::new(100.0, 130.0, 1200.0, 100.0);
        assert_eq!(place_popover(anchor, popover, WINDOW).0, EDGE_MARGIN);
    }

    #[test]
    fn a_popover_not_below_its_anchor_is_only_pulled_inside() {
        // Beside the anchor (a submenu style placement): no flip.
        let anchor = Rect::new(100.0, 640.0, 80.0, 24.0);
        let popover = Rect::new(184.0, 640.0, 200.0, 200.0);
        assert_eq!(
            place_popover(anchor, popover, WINDOW),
            (184.0, 700.0 - EDGE_MARGIN - 200.0)
        );
    }

    #[test]
    fn a_clip_box_other_than_the_window_bounds_the_flip() {
        // A scroll viewport 300..600 tall: the popover below a lower row flips above it.
        let limits = Rect::new(0.0, 300.0, 1000.0, 300.0);
        let (anchor, popover) = below(520.0, 240.0, 150.0);
        let (_, y) = place_popover(anchor, popover, limits);
        assert_eq!(y, 520.0 - 6.0 - 150.0);
    }

    #[test]
    fn gap_between_anchor_and_popover_is_mirrored_whatever_its_size() {
        let anchor = Rect::new(200.0, 650.0, 100.0, 24.0);
        let popover = Rect::new(200.0, 674.0 + 12.0, 240.0, 100.0);
        assert_eq!(
            place_popover(anchor, popover, WINDOW).1,
            650.0 - 12.0 - 100.0
        );
    }
}
