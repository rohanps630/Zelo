//! Focused regression tests for the view context's geometry helpers.

use super::*;

#[test]
fn text_hit_clamps_a_fixed_height_box_with_taller_padding() {
    // A `.h(10.0).p(20.0)` text node: the raw content origin sits below the
    // box bottom, so `point.y.clamp(origin.y, bounds.bottom())` used to panic
    // (min > max) on the pointer-down path — in release builds too.
    let bounds = Rect::new(0.0, 0.0, 100.0, 10.0);
    let padding = Edges::all(20.0);
    let (origin, clamped, max_width) = Cx::text_hit_geometry(bounds, padding, Point::new(5.0, 5.0));

    assert_eq!(origin.y, bounds.bottom(), "origin folded into the box");
    assert_eq!(clamped.y, bounds.bottom());
    assert!(clamped.y >= origin.y && clamped.y <= bounds.bottom());
    assert!(max_width >= 1.0);
}

#[test]
fn text_hit_keeps_normal_padding_geometry() {
    let bounds = Rect::new(10.0, 20.0, 100.0, 50.0);
    let padding = Edges::all(8.0);
    let (origin, clamped, max_width) =
        Cx::text_hit_geometry(bounds, padding, Point::new(15.0, 25.0));

    assert_eq!(origin, Point::new(18.0, 28.0));
    assert_eq!(clamped, Point::new(18.0, 28.0));
    assert_eq!(max_width, 84.0);
}
