//! Phase-2 regression tests: pooled repaint scratch stacks are returned to
//! the renderer, and `blend_run` stores the over-operator alpha like
//! `blend_pixel`.

use super::*;
use zelo_core::Point;
use zelo_paint::PaintArena;

/// A paint list that pushes/pops both a clip and a transform, forcing both
/// scratch stacks to grow during the replay.
fn clip_transform_list(arena: &mut PaintArena) -> PaintList<'_> {
    let mut list = arena.begin_frame(1.0);
    list.push_clip(Rect::new(4.0, 4.0, 56.0, 40.0), 4.0);
    list.push_rounded_rect(
        Rect::new(8.0, 8.0, 24.0, 16.0),
        0.0,
        Color::rgb(220, 40, 40),
        0.0,
        Color::TRANSPARENT,
    );
    list.pop_clip();
    list.push_transform(Point::new(8.0, 8.0), 0.5);
    list.push_rounded_rect(
        Rect::new(8.0, 8.0, 24.0, 16.0),
        0.0,
        Color::rgb(40, 120, 240),
        0.0,
        Color::TRANSPARENT,
    );
    list.pop_transform();
    list
}

#[test]
fn repaint_returns_pooled_stacks_with_stable_capacity() {
    let mut renderer = CpuRenderer::new(64, 48);
    let mut arena = PaintArena::new();
    let list = clip_transform_list(&mut arena);
    let dirty = DirtyRegions::new();

    assert_eq!(
        renderer.render(&list, &dirty, Color::WHITE),
        Ok(()),
        "first render"
    );
    let (clips, transforms) = renderer.scratch_capacity();
    assert!(clips > 0, "clip scratch capacity retained, got {clips}");
    assert!(
        transforms > 0,
        "transform scratch capacity retained, got {transforms}"
    );

    assert_eq!(
        renderer.render(&list, &dirty, Color::WHITE),
        Ok(()),
        "second render of the same list"
    );
    assert_eq!(
        renderer.scratch_capacity(),
        (clips, transforms),
        "reused stacks do not grow on a repeat frame"
    );
}

#[test]
fn blend_run_alpha_over_opaque_pixel_is_opaque() {
    let mut surface = SurfaceBuffer::new(4, 1);
    surface.fill_run(0, 4, 0, Color::rgba(10, 20, 30, 255));
    surface.blend_run(0, 4, 0, Color::rgba(200, 100, 50, 128), 1.0);
    for x in 0..4 {
        let px = surface.pixel_at(x, 0).unwrap_or(Color::TRANSPARENT);
        assert_eq!(px.a, 255, "pixel {x} alpha over an opaque pixel");
    }
}

#[test]
fn blend_run_matches_blend_pixel_within_one_per_channel() {
    let cases: [(Color, Color, f32); 5] = [
        (
            Color::rgba(200, 100, 50, 128),
            Color::rgba(10, 20, 30, 255),
            1.0,
        ),
        (
            Color::rgba(255, 255, 255, 255),
            Color::rgba(0, 0, 0, 200),
            0.5,
        ),
        (
            Color::rgba(30, 90, 160, 64),
            Color::rgba(240, 230, 220, 255),
            0.75,
        ),
        (
            Color::rgba(90, 40, 200, 200),
            Color::rgba(128, 128, 128, 128),
            0.3,
        ),
        (Color::rgba(12, 34, 56, 10), Color::rgba(0, 0, 0, 0), 1.0),
    ];
    for (src, dst, coverage) in cases {
        let mut run_surface = SurfaceBuffer::new(1, 1);
        run_surface.fill_run(0, 1, 0, dst);
        // `fill_run` writes alpha 255; restore the exact destination bytes.
        run_surface
            .pixels_mut()
            .copy_from_slice(&[dst.r, dst.g, dst.b, dst.a]);
        run_surface.blend_run(0, 1, 0, src, coverage);

        let mut pixel_surface = SurfaceBuffer::new(1, 1);
        pixel_surface.fill_run(0, 1, 0, dst);
        pixel_surface
            .pixels_mut()
            .copy_from_slice(&[dst.r, dst.g, dst.b, dst.a]);
        pixel_surface.blend_pixel(0, 0, src, coverage);

        let run_px = run_surface.pixel_at(0, 0).unwrap_or(Color::TRANSPARENT);
        let pixel_px = pixel_surface.pixel_at(0, 0).unwrap_or(Color::TRANSPARENT);
        let channels = [
            (i16::from(run_px.r), i16::from(pixel_px.r), "r"),
            (i16::from(run_px.g), i16::from(pixel_px.g), "g"),
            (i16::from(run_px.b), i16::from(pixel_px.b), "b"),
            (i16::from(run_px.a), i16::from(pixel_px.a), "a"),
        ];
        for (run_ch, pixel_ch, name) in channels {
            assert!(
                (run_ch - pixel_ch).abs() <= 1,
                "channel {name}: blend_run {run_px:?} vs blend_pixel {pixel_px:?} \
                 for src {src:?} over dst {dst:?} at coverage {coverage}"
            );
        }
    }
}
