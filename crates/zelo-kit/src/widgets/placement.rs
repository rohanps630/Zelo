//! Pure overlay placement arithmetic (T28g; pure-move extraction
//! from `advanced.rs` for the per-file LOC ratchet).

use zelo_core::{Point, Rect, Size};

/// Pure overlay placement (T28g): given an anchor rect, an overlay size,
/// and the viewport size, returns the overlay's top-left corner — below
/// the anchor by default, flipped above when there is no room below,
/// and clamped inside the viewport on both axes (tiny viewports pin to
/// the origin side).
#[must_use]
pub fn place_overlay(anchor: Rect, size: Size, viewport: Size) -> Point {
    let gap = 4.0;
    let mut y = anchor.bottom() + gap;
    if y + size.height > viewport.height && anchor.y - gap - size.height >= 0.0 {
        y = anchor.y - gap - size.height;
    }
    let mut x = anchor.x;
    if x + size.width > viewport.width {
        x = (viewport.width - size.width).max(0.0);
    }
    if y + size.height > viewport.height {
        y = (viewport.height - size.height).max(0.0);
    }
    Point::new(x.max(0.0), y.max(0.0))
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
}
