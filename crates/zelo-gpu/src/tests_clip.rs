//! Radius-0 (square) clip coverage on the GPU backend (PL-0003 phase 1):
//! a square clip must clip exactly like a rounded one, nested square-inside-
//! rounded clips must intersect, and the default full-surface clip must stay
//! a no-op at the surface edges. Skips without an adapter, like the parity
//! tests in `tests.rs`.

use super::*;
use zelo_core::{Color, Rect};
use zelo_cpu::RenderBackend as _;
use zelo_paint::{PaintArena, Renderer as _};

#[test]
fn radius_zero_clip_clips_content_on_gpu() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    let mut arena = PaintArena::new();
    {
        let mut list = arena.begin_frame(1.0);
        list.push_clip(Rect::new(0.0, 0.0, 50.0, 50.0), 0.0);
        list.push_rounded_rect(
            Rect::new(0.0, 0.0, 150.0, 100.0),
            0.0,
            Color::rgb(255, 0, 0),
            0.0,
            Color::TRANSPARENT,
        );
        list.pop_clip();
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    assert_eq!(
        gpu.surface().pixel_at(20, 20),
        Some(Color::rgb(255, 0, 0)),
        "inside the square clip the fill paints"
    );
    assert_eq!(
        gpu.surface().pixel_at(120, 80),
        Some(Color::WHITE),
        "outside the square clip the fill is clipped to the background"
    );
}

#[test]
fn radius_zero_clip_inside_rounded_clip_clips_to_intersection() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    let mut arena = PaintArena::new();
    {
        let mut list = arena.begin_frame(1.0);
        list.push_clip(Rect::new(0.0, 0.0, 150.0, 100.0), 8.0);
        list.push_clip(Rect::new(60.0, 30.0, 50.0, 50.0), 0.0);
        list.push_rounded_rect(
            Rect::new(0.0, 0.0, 150.0, 100.0),
            0.0,
            Color::rgb(255, 0, 0),
            0.0,
            Color::TRANSPARENT,
        );
        list.pop_clip();
        list.pop_clip();
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    assert_eq!(
        gpu.surface().pixel_at(80, 50),
        Some(Color::rgb(255, 0, 0)),
        "inside both clips the fill paints"
    );
    assert_eq!(
        gpu.surface().pixel_at(120, 80),
        Some(Color::WHITE),
        "inside the rounded clip but outside the inner square: clipped"
    );
    assert_eq!(
        gpu.surface().pixel_at(61, 31),
        Some(Color::rgb(255, 0, 0)),
        "the inner square's corner cuts square corners, not the outer radius"
    );
}

#[test]
fn unclipped_full_surface_fill_covers_corner_pixels() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    let mut arena = PaintArena::new();
    {
        let mut list = arena.begin_frame(1.0);
        list.push_rounded_rect(
            Rect::new(0.0, 0.0, 200.0, 140.0),
            0.0,
            Color::rgb(255, 0, 0),
            0.0,
            Color::TRANSPARENT,
        );
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    for (x, y) in [(0_u32, 0_u32), (199, 139), (100, 70)] {
        assert_eq!(
            gpu.surface().pixel_at(x, y),
            Some(Color::rgb(255, 0, 0)),
            "the default no-clip stays a no-op at ({x},{y})"
        );
    }
}
