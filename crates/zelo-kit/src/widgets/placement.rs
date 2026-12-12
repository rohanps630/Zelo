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

/// Shortest dropdown option panel (Phase 4, C2): below this an option
/// row is unusably narrow, so a very short trigger still opens a panel
/// of this width. It is the only documented minimum; every wider
/// trigger opens a panel exactly its own width.
pub const DROPDOWN_MIN_WIDTH: f32 = 120.0;
/// Margin a dropdown panel keeps from the viewport edges when clamped.
pub const DROPDOWN_VIEWPORT_MARGIN: f32 = 8.0;

/// Panel width for a dropdown anchored to a trigger (Phase 4, C2): the
/// trigger's width, clamped inside `viewport_width` (with
/// [`DROPDOWN_VIEWPORT_MARGIN`] to spare on each side) and floored at
/// [`DROPDOWN_MIN_WIDTH`] unless the viewport itself is narrower. A
/// non-finite trigger width reads as the minimum. `place_overlay`
/// steers position only; this is the width half of the same handoff.
#[must_use]
pub fn dropdown_panel_width(trigger_width: f32, viewport_width: f32) -> f32 {
    let trigger = if trigger_width.is_finite() {
        trigger_width.max(0.0)
    } else {
        DROPDOWN_MIN_WIDTH
    };
    let viewport = if viewport_width.is_finite() {
        viewport_width.max(0.0)
    } else {
        trigger.max(DROPDOWN_MIN_WIDTH)
    };
    let max_panel = (viewport - DROPDOWN_VIEWPORT_MARGIN * 2.0).max(1.0);
    trigger
        .clamp(DROPDOWN_MIN_WIDTH.min(max_panel), max_panel)
        .max(DROPDOWN_MIN_WIDTH.min(max_panel))
        .min(max_panel)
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
    fn dropdown_panel_matches_trigger_width_clamped_to_viewport() {
        // C2: the panel is the trigger, clamped — never an independent width.
        assert_eq!(dropdown_panel_width(152.0, 1280.0), 152.0);
        assert_eq!(dropdown_panel_width(480.0, 1280.0), 480.0);
        assert_eq!(
            dropdown_panel_width(480.0, 320.0),
            304.0,
            "clamped inside 320"
        );
        assert_eq!(dropdown_panel_width(220.0, 320.0), 220.0);
        assert_eq!(
            dropdown_panel_width(80.0, 1280.0),
            DROPDOWN_MIN_WIDTH,
            "documented minimum only for unusably narrow triggers"
        );
        assert_eq!(
            dropdown_panel_width(152.0, 100.0),
            84.0,
            "tiny viewport wins"
        );
        assert_eq!(dropdown_panel_width(f32::NAN, 1280.0), DROPDOWN_MIN_WIDTH);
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
