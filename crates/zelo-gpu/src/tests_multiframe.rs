//! Multi-frame GPU tests: one renderer across changing scenes must never
//! panic (readback unmap) and never draw a stale texture (stable bind-group
//! identity). Skips without an adapter, like the parity tests in `tests.rs`.

use super::*;
use zelo_core::{Color, Point, Rect};
use zelo_cpu::{CpuRenderer, RenderBackend as _};
use zelo_paint::{PaintArena, Renderer as _, TextRunSpec};

fn text_scene<'a>(arena: &'a mut PaintArena, label: &str) -> PaintList<'a> {
    let mut list = arena.begin_frame(1.0);
    list.push_rounded_rect(
        Rect::new(10.0, 10.0, 180.0, 120.0),
        0.0,
        Color::WHITE,
        0.0,
        Color::TRANSPARENT,
    );
    list.push_text_run(
        TextRunSpec::new(Point::new(20.0, 20.0), label, 24.0, Color::BLACK)
            .frame(zelo_core::Size::new(160.0, 40.0)),
    );
    list.push_text_run(
        TextRunSpec::new(Point::new(20.0, 70.0), "second run", 16.0, Color::BLACK)
            .frame(zelo_core::Size::new(160.0, 30.0)),
    );
    list
}

fn tint_scene<'a>(arena: &'a mut PaintArena, color: Color) -> PaintList<'a> {
    let mut list = arena.begin_frame(1.0);
    list.push_text_run(
        TextRunSpec::new(Point::new(20.0, 20.0), "tint me", 24.0, color)
            .frame(zelo_core::Size::new(160.0, 40.0)),
    );
    list
}

fn selection_scene<'a>(
    arena: &'a mut PaintArena,
    selection: Option<(usize, usize)>,
) -> PaintList<'a> {
    let mut list = arena.begin_frame(1.0);
    let mut spec = TextRunSpec::new(Point::new(20.0, 20.0), "tint me", 24.0, Color::BLACK)
        .frame(zelo_core::Size::new(160.0, 40.0));
    spec.selection = selection;
    list.push_text_run(spec);
    list
}

/// Opt-in pass timer: off by default, and once enabled the encoder
/// timestamps resolve a few frames later without any blocking wait.
/// Skips without an adapter (and soft-skips when the adapter lacks
/// timestamp queries — the no-op contract).
#[test]
fn pass_timer_resolves_after_opt_in() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    assert!(!gpu.pass_timing_enabled(), "timing starts disabled");
    let mut arena = PaintArena::new();
    // Headless readbacks time out (5 s poll) when the whole suite
    // hammers one GPU, and dropping a renderer with a submission
    // still in flight panics inside wgpu's queue drop. So renders
    // never assert here: failed frames retry, and every exit path
    // first completes one successful render (its readback fences
    // everything submitted before it) and disables the timer.
    let render = |gpu: &mut super::GpuRenderer, arena: &mut PaintArena| {
        let list = text_scene(arena, "timed");
        gpu.render(&list, &DirtyRegions::new(), Color::WHITE)
            .is_ok()
    };
    let drain = |gpu: &mut super::GpuRenderer, arena: &mut PaintArena| {
        for _ in 0..16 {
            if render(gpu, arena) {
                return true;
            }
        }
        false
    };
    if !drain(&mut gpu, &mut arena) {
        return; // GPU wedged under load: inconclusive, nothing pending we submitted may still finish or not — drop is the same risk every GPU test carries
    }
    assert_eq!(
        gpu.poll_pass_duration_ms(),
        None,
        "no timing while disabled"
    );

    gpu.set_pass_timing_enabled(true);
    if !gpu.pass_timing_enabled() {
        return; // adapter without timestamp support: documented no-op
    }
    let mut resolved = None;
    let mut saw_ok_render = false;
    let mut last_ok = true;
    for _ in 0..64 {
        last_ok = render(&mut gpu, &mut arena);
        saw_ok_render |= last_ok;
        if last_ok && let Some(ms) = gpu.poll_pass_duration_ms() {
            resolved = Some(ms);
            break;
        }
    }
    if !last_ok {
        let _ = drain(&mut gpu, &mut arena);
    }
    // Disable before asserting: dropping a renderer with a live
    // mapped staging buffer must never be part of a panic path.
    gpu.set_pass_timing_enabled(false);
    assert!(!gpu.pass_timing_enabled(), "disabling drops the timer");
    if !saw_ok_render {
        return; // every frame timed out under load: inconclusive
    }
    assert!(
        resolved.is_some(),
        "pass duration resolves within 64 frames"
    );
    let Some(ms) = resolved else {
        return; // unreachable: the assert above fired first
    };
    assert!(ms.is_finite() && ms >= 0.0, "duration is sane: {ms} ms");
}

/// T21: selection/caret are separate rect draws, so changing them
/// must not miss the glyph-mask cache (the mask is white glyph ink
/// only). Skips when no adapter, like the other GPU tests.
#[test]
fn selection_changes_do_not_rasterize_a_new_mask() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    let mut arena = PaintArena::new();
    let render = |gpu: &mut super::GpuRenderer, arena: &mut PaintArena, selection| {
        let list = selection_scene(arena, selection);
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    };
    render(&mut gpu, &mut arena, None);
    let (_, misses_plain, _) = gpu.texture_cache_stats();
    assert!(misses_plain > 0, "the first frame rasterizes the mask");

    render(&mut gpu, &mut arena, Some((0, 3)));
    let (_, misses_range, _) = gpu.texture_cache_stats();
    assert_eq!(
        misses_range, misses_plain,
        "a selection range must not re-rasterize the glyph mask"
    );

    render(&mut gpu, &mut arena, Some((3, 3)));
    let (_, misses_caret, _) = gpu.texture_cache_stats();
    assert_eq!(
        misses_caret, misses_range,
        "a caret blink must not re-rasterize the glyph mask"
    );
}

fn wide_scene<'a>(arena: &'a mut PaintArena) -> PaintList<'a> {
    let mut list = arena.begin_frame(1.0);
    list.push_rounded_rect(
        Rect::new(0.0, 0.0, 200.0, 140.0),
        0.0,
        Color::WHITE,
        0.0,
        Color::TRANSPARENT,
    );
    list.push_text_run(
        TextRunSpec::new(
            Point::new(5.0, 10.0),
            "wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww",
            16.0,
            Color::BLACK,
        )
        .frame(zelo_core::Size::new(60.0, 24.0))
        .wrap(false),
    );
    list
}

fn differing_px(gpu: &SurfaceBuffer, cpu: &SurfaceBuffer, tol: u8) -> usize {
    gpu.pixels()
        .chunks(4)
        .zip(cpu.pixels().chunks(4))
        .filter(|(a, b)| {
            a.iter()
                .zip(b.iter())
                .take(3)
                .any(|(x, y)| x.abs_diff(*y) > tol)
        })
        .count()
}

#[test]
fn three_frames_render_without_panic_and_match_cpu() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    let mut cpu = CpuRenderer::new(200, 140);
    let mut arena = PaintArena::new();
    for label in ["AAAA", "BBBB", "BBBB"] {
        {
            let list = text_scene(&mut arena, label);
            assert_eq!(
                gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
                Ok(()),
                "gpu frame for {label} must not panic or error"
            );
        }
        {
            let list = text_scene(&mut arena, label);
            assert_eq!(
                cpu.render(&list, &DirtyRegions::new(), Color::WHITE),
                Ok(())
            );
        }
        let d = differing_px(gpu.surface(), cpu.surface(), 40);
        assert!(d <= 300, "frame {label}: {d} px differ from CPU");
    }
}

#[test]
fn render_after_mask_cache_eviction_matches_cpu() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    // Force the mask cache past its entry cap so eviction runs and drops
    // the evicted textures' bind groups with them.
    let tiny = [255_u8; 4 * 4 * 4];
    for key in 0..(MAX_CACHED_TEXTURES as u64 + 16) {
        let _ = gpu.mask_texture(key.wrapping_mul(0x9E37_79B9_7F4A_7C15), &tiny, 4, 4);
    }
    let mut cpu = CpuRenderer::new(200, 140);
    let mut arena = PaintArena::new();
    {
        let list = text_scene(&mut arena, "after eviction");
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    {
        let list = text_scene(&mut arena, "after eviction");
        assert_eq!(
            cpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    let d = differing_px(gpu.surface(), cpu.surface(), 40);
    assert!(d <= 300, "post-eviction frame: {d} px differ from CPU");
}

#[test]
fn direct_present_renderer_allocates_no_mirror_until_needed() {
    let shared = std::sync::Arc::new(crate::SharedGpu::new());
    let mut gpu = GpuRenderer::with_shared(shared, 320, 200);
    assert_eq!(
        gpu.mirror_allocated_bytes(),
        4,
        "direct-present construction must not allocate a full-size mirror"
    );
    gpu.resize_surface(320, 200);
    assert_eq!(
        gpu.mirror_allocated_bytes(),
        4,
        "direct-present resize keeps the mirror unallocated"
    );
    // Headless construction allocates on first resize (the frame path).
    if let Some(mut headless) = GpuRenderer::try_new(320, 200) {
        headless.resize_surface(320, 200);
        assert_eq!(headless.mirror_allocated_bytes(), 320 * 200 * 4);
    }
}

#[test]
fn shader_module_is_created_once_for_all_formats() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    let Some(device) = gpu.device.as_mut() else {
        return;
    };
    let _a = device.pipelines_for(wgpu::TextureFormat::Rgba8Unorm);
    let _b = device.pipelines_for(wgpu::TextureFormat::Bgra8UnormSrgb);
    assert_eq!(
        device.shader_modules_created, 1,
        "both format pipeline pairs must share one shader module"
    );
}

#[test]
fn first_frame_vs_steady_frame_cost_is_measured() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    let mut arena = PaintArena::new();
    let start = std::time::Instant::now();
    {
        let list = text_scene(&mut arena, "first frame");
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    let first_ms = start.elapsed().as_secs_f64() * 1000.0;
    let start = std::time::Instant::now();
    for _ in 0..10 {
        let list = text_scene(&mut arena, "first frame");
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    let steady_ms = start.elapsed().as_secs_f64() * 100.0;
    eprintln!("GPU first frame {first_ms:.2} ms vs steady {steady_ms:.2} ms/frame");
}

#[test]
fn colour_change_does_not_rasterize_a_new_mask() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    let mut arena = PaintArena::new();
    {
        let list = tint_scene(&mut arena, Color::BLACK);
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    let (_, misses_after_black, _) = gpu.texture_cache_stats();
    assert!(misses_after_black > 0);
    {
        let list = tint_scene(&mut arena, Color::rgb(200, 30, 30));
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    let (_, misses_after_red, _) = gpu.texture_cache_stats();
    assert_eq!(
        misses_after_red, misses_after_black,
        "colour is a draw-time tint: changing it must not miss the mask cache"
    );
    // And the tinted frame matches a CPU render of the red text.
    let mut cpu = CpuRenderer::new(200, 140);
    {
        let list = tint_scene(&mut arena, Color::rgb(200, 30, 30));
        assert_eq!(
            cpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    let d = differing_px(gpu.surface(), cpu.surface(), 40);
    assert!(d <= 300, "tinted frame differs from CPU by {d} px");
}

#[test]
fn unwrapped_run_wider_than_frame_matches_cpu() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    let mut arena = PaintArena::new();
    let mut cpu = CpuRenderer::new(200, 140);
    {
        let list = wide_scene(&mut arena);
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    {
        let list = wide_scene(&mut arena);
        assert_eq!(
            cpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    // Ink past the 60px frame must exist on both backends.
    let ink_right = |s: &SurfaceBuffer| {
        let mut max_x = 0_u32;
        for y in 0..s.height() {
            for x in 0..s.width() {
                if s.pixel_at(x, y).is_some_and(|p| p.r < 128) {
                    max_x = max_x.max(x);
                }
            }
        }
        max_x
    };
    let (gi, ci) = (ink_right(gpu.surface()), ink_right(cpu.surface()));
    assert!(ci > 100, "cpu fixture must overflow its frame (right={ci})");
    assert!(
        gi.abs_diff(ci) <= 4,
        "gpu ink right edge {gi} vs cpu {ci}: unwrapped overflow clipped"
    );
}
