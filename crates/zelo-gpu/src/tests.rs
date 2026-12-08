//! GPU/CPU parity test (skips the GPU half when no adapter exists).

use super::*;
use zelo_core::Color;
use zelo_paint::{PaintArena, Renderer as _};

#[test]
fn gpu_render_matches_cpu_within_tolerance() {
    let Some(mut gpu) = GpuRenderer::try_new(120, 80) else {
        // No adapter in this environment: the fallback path must still
        // produce the same pixels through the mirror surface.
        let mut gpu = GpuRenderer::fallback_only(120, 80);
        assert!(!gpu.is_gpu());
        let mut arena = PaintArena::new();
        {
            let mut list = arena.begin_frame(1.0);
            list.push_rounded_rect(
                Rect::new(10.0, 10.0, 80.0, 40.0),
                8.0,
                Color::rgb(40, 120, 240),
                0.0,
                Color::TRANSPARENT,
            );
            assert_eq!(
                gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
                Ok(())
            );
        }
        assert_eq!(
            gpu.surface().pixel_at(50, 30),
            Some(Color::rgb(40, 120, 240))
        );
        return;
    };
    assert!(gpu.is_gpu());

    let mut arena = PaintArena::new();
    let mut cpu = CpuRenderer::new(120, 80);
    for _ in 0..1 {
        let mut list = arena.begin_frame(1.0);
        list.push_rounded_rect(
            Rect::new(10.0, 10.0, 80.0, 40.0),
            8.0,
            Color::rgb(40, 120, 240),
            2.0,
            Color::rgb(20, 20, 20),
        );
        list.push_linear_gradient(
            Rect::new(10.0, 50.0, 80.0, 20.0),
            0.0,
            &zelo_core::LinearGradient::two_stop(0.0, Color::rgb(255, 0, 0), Color::rgb(0, 0, 255)),
        );
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
        assert_eq!(
            cpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }

    let mut worst = 0i32;
    for y in 0..80 {
        for x in 0..120 {
            let a = gpu.surface().pixel_at(x, y).unwrap_or(Color::WHITE);
            let b = cpu.surface().pixel_at(x, y).unwrap_or(Color::WHITE);
            let delta = (i32::from(a.r) - i32::from(b.r))
                .abs()
                .max((i32::from(a.g) - i32::from(b.g)).abs())
                .max((i32::from(a.b) - i32::from(b.b)).abs());
            worst = worst.max(delta);
        }
    }
    assert!(worst <= 24, "gpu/cpu parity worst channel delta: {worst}");
}
