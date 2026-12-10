//! Group-opacity blending, gradient end-stop retention, and nested
//! rounded clips (moved from `src/tests.rs` for the per-file LOC
//! ratchet; T37j/T37b/T37a).

use zelo_core::{Color, GradientStop, LinearGradient, Point, Rect};
use zelo_cpu::CpuRenderer;
use zelo_paint::{PaintArena, Renderer as _};

#[test]
fn group_opacity_blends_per_command_as_documented() {
    // T37j characterization: opacity applies per drawn element (each
    // command blends at the group alpha), NOT as one composited group.
    // Overlapping children therefore double-blend: red at 50% over white,
    // then blue at 50% over that. A future offscreen-group implementation
    // must change this test deliberately.
    let mut renderer = CpuRenderer::new(40, 20);
    let mut paint = PaintArena::new();
    {
        let mut list = paint.begin_frame(1.0);
        list.push_transform(Point::ZERO, 0.5);
        list.push_rounded_rect(
            Rect::new(0.0, 0.0, 20.0, 20.0),
            0.0,
            Color::rgb(255, 0, 0),
            0.0,
            Color::TRANSPARENT,
        );
        list.push_rounded_rect(
            Rect::new(10.0, 0.0, 20.0, 20.0),
            0.0,
            Color::rgb(0, 0, 255),
            0.0,
            Color::TRANSPARENT,
        );
        list.pop_transform();
        let _ = renderer.render(&list, &zelo_paint::DirtyRegions::new(), Color::WHITE);
    }
    let surface = renderer.surface();
    // Red-only: white blended 50% toward red.
    let red_only = surface.pixel_at(2, 10).unwrap_or(Color::BLACK);
    assert!(
        red_only.r > 200 && red_only.g > 100 && red_only.g < 160 && red_only.b > 100,
        "red-only region is a 50% blend: {red_only:?}"
    );
    // Overlap: blue 50% over the already-blended red — NOT the group
    // composite (which would be a clean 50% blue over white).
    let overlap = surface.pixel_at(15, 10).unwrap_or(Color::BLACK);
    assert!(
        overlap.b > 150 && overlap.r > 90 && overlap.r < 170,
        "overlap double-blends per command: {overlap:?}"
    );
    let group_composite_blue = Color::rgb(127, 127, 255);
    assert_ne!(
        overlap, group_composite_blue,
        "pinned: opacity is per-command today, not group-composited"
    );
}

#[test]
fn with_stop_beyond_budget_keeps_end_stop() {
    // T37b: the 33rd stop is ignored; the end stop survives.
    let mut gradient = LinearGradient::two_stop(90.0, Color::rgb(255, 0, 0), Color::rgb(0, 0, 255));
    for i in 1..40 {
        gradient = gradient.with_stop(GradientStop::new(i as f32 / 40.0, Color::rgb(0, 200, 0)));
    }
    assert_eq!(gradient.stops.len(), 32);
    let last = gradient
        .stops
        .last()
        .cloned()
        .unwrap_or_else(|| GradientStop::at_end(Color::BLACK));
    assert_eq!(last.color, Color::rgb(0, 0, 255), "end stop must survive");
    assert_eq!(last.offset, 1.0);
}

#[test]
fn nested_rounded_clip_keeps_outer_corners() {
    // T37a: a rounded inner clip must not resurrect the outer card's
    // corner cut-out. Outer clip r=16 over (0,0,40,40); inner clip r=4
    // over the same box; pixel (2,2) is inside the inner rounded box
    // but outside the outer arc, so it stays at the clear colour.
    let mut renderer = CpuRenderer::new(40, 40);
    let mut paint = PaintArena::new();
    {
        let mut list = paint.begin_frame(1.0);
        list.push_clip(Rect::new(0.0, 0.0, 40.0, 40.0), 16.0);
        list.push_clip(Rect::new(0.0, 0.0, 40.0, 40.0), 4.0);
        list.push_rounded_rect(
            Rect::new(0.0, 0.0, 40.0, 40.0),
            0.0,
            Color::rgb(255, 0, 0),
            0.0,
            Color::TRANSPARENT,
        );
        list.pop_clip();
        list.pop_clip();
        assert_eq!(
            renderer.render(&list, &zelo_paint::DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    let surface = renderer.surface();
    let corner = surface.pixel_at(2, 2).unwrap_or(Color::BLACK);
    assert_eq!(
        corner,
        Color::WHITE,
        "outer corner stays clipped: {corner:?}"
    );
    let centre = surface.pixel_at(20, 20).unwrap_or(Color::BLACK);
    assert_eq!(centre, Color::rgb(255, 0, 0), "centre paints: {centre:?}");
}
