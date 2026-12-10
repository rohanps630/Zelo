//! Pure overlay placement arithmetic (T28g; pure-move extraction
//! from `advanced.rs` for the per-file LOC ratchet).

use zelo_core::{Point, Rect, Size};

/// Pure overlay placement (T28g): given an anchor rect, an overlay size,
/// and the viewport size, returns the overlay's top-left corner — below
/// the anchor by the standard 4px gap, flipped above when there is no
/// room below, and clamped inside the viewport on both axes (tiny
/// viewports pin to the origin side).
#[must_use]
pub fn place_overlay(anchor: Rect, size: Size, viewport: Size) -> Point {
    place_overlay_with_gap(anchor, size, viewport, 4.0)
}

/// [`place_overlay`] with a caller-chosen gap between the anchor and the
/// overlay (tooltips float 6px off their anchor; popovers 4px).
#[must_use]
pub fn place_overlay_with_gap(anchor: Rect, size: Size, viewport: Size, gap: f32) -> Point {
    let mut y = anchor.bottom() + gap;
    if y + size.height > viewport.height && anchor.y - gap - size.height >= 0.0 {
        y = anchor.y - gap - size.height;
    }
    clamp_overlay_position(Point::new(anchor.x, y), size, viewport)
}

/// Clamps a desired top-left corner so an overlay of `size` sits fully
/// inside `viewport`: positions past the far edges pull back, negative
/// positions pin to the origin, and an overlay larger than the viewport
/// pins to the origin side on that axis. Used for cursor-anchored menus,
/// which clamp to the window edge instead of flipping above the cursor.
#[must_use]
pub fn clamp_overlay_position(position: Point, size: Size, viewport: Size) -> Point {
    let max_x = (viewport.width - size.width).max(0.0);
    let max_y = (viewport.height - size.height).max(0.0);
    Point::new(position.x.clamp(0.0, max_x), position.y.clamp(0.0, max_y))
}

#[cfg(test)]
mod placement_tests {
    use super::*;

    #[test]
    fn placement_flips_and_clamps() {
        let viewport = Size::new(800.0, 600.0);
        // Room below: plain below-anchor placement.
        let p = place_overlay(
            Rect::new(100.0, 100.0, 50.0, 20.0),
            Size::new(200.0, 100.0),
            viewport,
        );
        assert_eq!(p, Point::new(100.0, 124.0));
        // Near the bottom: flips above the anchor.
        let p = place_overlay(
            Rect::new(100.0, 520.0, 50.0, 20.0),
            Size::new(200.0, 100.0),
            viewport,
        );
        assert_eq!(p, Point::new(100.0, 416.0));
        // Near the right edge: clamps inside.
        let p = place_overlay(
            Rect::new(700.0, 100.0, 50.0, 20.0),
            Size::new(200.0, 100.0),
            viewport,
        );
        assert_eq!(p.x, 600.0);
        // Tiny viewport: pins to origin side, never negative.
        let p = place_overlay(
            Rect::new(10.0, 10.0, 5.0, 5.0),
            Size::new(200.0, 100.0),
            Size::new(50.0, 40.0),
        );
        assert_eq!(p, Point::new(0.0, 0.0));
    }

    #[test]
    fn placement_gap_and_clamp_variants() {
        let viewport = Size::new(800.0, 600.0);
        // Custom gap below the anchor.
        let p = place_overlay_with_gap(
            Rect::new(100.0, 100.0, 50.0, 20.0),
            Size::new(200.0, 100.0),
            viewport,
            6.0,
        );
        assert_eq!(p, Point::new(100.0, 126.0));
        // Custom gap on the flip side: above = anchor.y - gap - height.
        let p = place_overlay_with_gap(
            Rect::new(100.0, 520.0, 50.0, 20.0),
            Size::new(200.0, 100.0),
            viewport,
            6.0,
        );
        assert_eq!(p, Point::new(100.0, 414.0));
        // No room either side (overlay taller than the space above):
        // clamps to the viewport bottom edge instead of flipping out.
        let p = place_overlay_with_gap(
            Rect::new(100.0, 520.0, 50.0, 20.0),
            Size::new(200.0, 560.0),
            viewport,
            6.0,
        );
        assert_eq!(p, Point::new(100.0, 40.0));

        // Cursor clamp: inside stays, outside pulls back, oversize pins.
        let size = Size::new(200.0, 100.0);
        assert_eq!(
            clamp_overlay_position(Point::new(760.0, 580.0), size, viewport),
            Point::new(600.0, 500.0)
        );
        assert_eq!(
            clamp_overlay_position(Point::new(40.0, 60.0), size, viewport),
            Point::new(40.0, 60.0)
        );
        assert_eq!(
            clamp_overlay_position(Point::new(-10.0, -5.0), size, viewport),
            Point::new(0.0, 0.0)
        );
        assert_eq!(
            clamp_overlay_position(Point::new(30.0, 30.0), Size::new(900.0, 700.0), viewport),
            Point::new(0.0, 0.0)
        );
    }
}
