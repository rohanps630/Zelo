//! Measurement: how many glyph masks does a scrolling text-heavy scene
//! rasterize? Scroll reaches the renderer as a `PushTransform` offset that
//! is not snapped to physical pixels, so the fractional physical row of each
//! text run (part of its mask key) changes every frame of a fractional
//! scroll. Skips without an adapter, like the other GPU tests.

use super::*;
use std::time::Instant;
use zelo_core::{Color, Point, Size};
use zelo_cpu::RenderBackend as _;
use zelo_paint::{PaintArena, Renderer as _, TextRunSpec};

const RUNS: usize = 40;
const FRAMES: usize = 60;

/// `RUNS` single-line runs at fractional layout rows, under a scroll
/// transform of `-scroll` logical pixels.
fn scroll_scene<'a>(arena: &'a mut PaintArena, scale: f32, scroll: f32) -> PaintList<'a> {
    let mut list = arena.begin_frame(scale);
    list.push_transform(Point::new(0.0, -scroll), 1.0);
    for i in 0..RUNS {
        let text = format!("Row {i}: scrolling body copy for the mask cache");
        list.push_text_run(
            TextRunSpec::new(
                Point::new(10.0, 10.0 + i as f32 * 20.3),
                &text,
                14.0,
                Color::BLACK,
            )
            .frame(Size::new(360.0, 18.76)),
        );
    }
    list.pop_transform();
    list
}

/// `(rasterized masks, ms per frame)` over `FRAMES` frames that scroll by
/// `delta` logical pixels each. A miss is counted by both the view lookup
/// and the upload lookup, so rasterizations are half the miss count; the
/// first frame (cold cache) is excluded from both numbers.
fn scroll_cost(scale: f32, delta: f32) -> (usize, f64) {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return (0, 0.0);
    };
    gpu.resize_surface((400.0 * scale) as u32, (500.0 * scale) as u32);
    let mut arena = PaintArena::new();
    let mut frame = |gpu: &mut GpuRenderer, n: usize| {
        let list = scroll_scene(&mut arena, scale, delta * n as f32);
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    };
    frame(&mut gpu, 0);
    let (_, cold_misses, _) = gpu.texture_cache_stats();
    let start = Instant::now();
    for n in 1..=FRAMES {
        frame(&mut gpu, n);
    }
    let ms = start.elapsed().as_secs_f64() * 1000.0 / FRAMES as f64;
    let (_, misses, _) = gpu.texture_cache_stats();
    ((misses - cold_misses) / 2, ms)
}

/// Regression: a fractional scroll must not re-rasterize every run every
/// frame. The CPU rounds the run origin to a whole row, so a mask has only
/// two distinct looks per run (rounded down / up); `RUNS * 2` is the ceiling.
#[test]
fn fractional_scroll_reuses_masks_across_frames() {
    for scale in [1.0_f32, 1.5, 2.0] {
        let (frac, frac_ms) = scroll_cost(scale, 0.37);
        let (whole, whole_ms) = scroll_cost(scale, 1.0 / scale);
        eprintln!(
            "scale {scale}: fractional 0.37px/frame -> {frac} rasterizations, {frac_ms:.2} ms/frame; \
             whole-pixel -> {whole} rasterizations, {whole_ms:.2} ms/frame"
        );
        assert!(
            frac <= RUNS * 2,
            "scale {scale}: {frac} rasterizations over {FRAMES} fractional-scroll frames \
             (at most {} expected)",
            RUNS * 2
        );
    }
}

fn parity_scene<'a>(arena: &'a mut PaintArena, scale: f32, scroll: f32) -> PaintList<'a> {
    let mut list = arena.begin_frame(scale);
    list.push_transform(Point::new(0.0, -scroll), 1.0);
    list.push_text_run(
        TextRunSpec::new(
            Point::new(10.0, 40.0),
            "Scroll phase parity line",
            14.0,
            Color::BLACK,
        )
        .frame(Size::new(300.0, 18.76)),
    );
    list.pop_transform();
    list
}

/// Sharing masks within a rounding bucket must not move text off the CPU's
/// rows: sweep the scroll through every rounding boundary at three scales.
#[test]
fn shared_masks_keep_cpu_rows_across_a_scroll_sweep() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    for scale in [1.0_f32, 1.5, 2.0] {
        let (w, h) = ((320.0 * scale) as u32, (80.0 * scale) as u32);
        gpu.resize_surface(w, h);
        let mut arena = PaintArena::new();
        for step in 0..40 {
            let scroll = step as f32 * 0.13 / scale;
            let mut cpu = zelo_cpu::CpuRenderer::new(w, h);
            {
                let list = parity_scene(&mut arena, scale, scroll);
                assert_eq!(
                    gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
                    Ok(())
                );
            }
            {
                let list = parity_scene(&mut arena, scale, scroll);
                assert_eq!(
                    cpu.render(&list, &DirtyRegions::new(), Color::WHITE),
                    Ok(())
                );
            }
            let rows = |s: &SurfaceBuffer| -> Vec<u32> {
                (0..s.height())
                    .filter(|&y| {
                        (0..s.width()).any(|x| s.pixel_at(x, y).is_some_and(|p| p.r < 200))
                    })
                    .collect()
            };
            assert_eq!(
                rows(gpu.surface()),
                rows(cpu.surface()),
                "scale {scale}, scroll {scroll}: GPU text rows differ from the CPU"
            );
        }
    }
}
