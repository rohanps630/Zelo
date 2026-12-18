//! GPU backend tests: fallback correctness through the public constructor,
//! and GPU/CPU pixel parity (exact in flat interiors, tolerant only on
//! anti-aliased edges).

use super::*;
use crate::{
    encode::finalize_uniforms,
    helpers::{text_mask_and_tint, text_run_needs_work},
};
use zelo_core::{
    Color, GradientStop, LinearGradient, PathData, PathSegment, PathStyle, Point, Rect,
};
use zelo_cpu::{CpuRenderer, RenderBackend as _};
use zelo_paint::{PaintArena, PaintList, Renderer as _, TextRunSpec};

fn scene<'a>(arena: &'a mut PaintArena, path: Option<zelo_core::PathId>) -> PaintList<'a> {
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
        &LinearGradient::two_stop(0.0, Color::rgb(255, 0, 0), Color::rgb(0, 0, 255)),
    );
    list.push_text_run(
        TextRunSpec::new(Point::new(100.0, 12.0), "Zelo", 16.0, Color::BLACK)
            .frame(zelo_core::Size::new(90.0, 24.0)),
    );
    if let Some(path) = path {
        list.push_path(Point::new(100.0, 50.0), path);
    }
    list
}

#[test]
fn new_surface_renders_the_scene_exactly_in_flat_areas() {
    let mut gpu = GpuRenderer::new_surface(200, 140);
    let mut arena = PaintArena::new();
    {
        let list = scene(&mut arena, None);
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    let surface = gpu.surface();
    assert_eq!(
        surface.pixel_at(50, 30),
        Some(Color::rgb(40, 120, 240)),
        "fill interior"
    );
    assert_eq!(
        surface.pixel_at(11, 30),
        Some(Color::rgb(20, 20, 20)),
        "border interior"
    );
    let mid = surface.pixel_at(50, 60).unwrap_or(Color::WHITE);
    assert!(
        (i32::from(mid.r) - 126).abs() <= 3 && (i32::from(mid.b) - 129).abs() <= 3,
        "gradient midpoint: {mid:?}"
    );
}

/// `Some` renderer on an adapter-ful machine. Adapter-less environments
/// skip explicitly (never silently green): set `ZELO_REQUIRE_GPU_TESTS=1`
/// (CI does, on macOS runners) to turn a missing adapter into a failure.
pub(super) fn try_gpu_or_report() -> Option<GpuRenderer> {
    match GpuRenderer::try_new(200, 140) {
        Some(gpu) => Some(gpu),
        None => {
            assert!(
                std::env::var_os("ZELO_REQUIRE_GPU_TESTS").is_none(),
                "ZELO_REQUIRE_GPU_TESTS is set but no GPU adapter exists"
            );
            eprintln!("skipping GPU parity: no adapter in this environment");
            None
        }
    }
}

#[test]
fn gpu_cpu_parity_is_exact_off_edges_and_tolerant_on_them() {
    let Some(mut gpu) = try_gpu_or_report() else {
        return;
    };
    assert!(gpu.is_gpu());
    let wave = PathData::new(
        vec![
            PathSegment::MoveTo(Point::new(5.0, 25.0)),
            PathSegment::QuadTo(Point::new(25.0, 5.0), Point::new(45.0, 25.0)),
        ],
        PathStyle::Stroke {
            color: Color::rgb(0, 0, 240),
            width: 2.0,
        },
    );
    let gpu_path = gpu.insert_path(wave.clone());
    let mut cpu = CpuRenderer::new(200, 140);
    let cpu_path = cpu.insert_path(wave);
    let mut arena = PaintArena::new();
    {
        let list = scene(&mut arena, gpu_path);
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    {
        let list = scene(&mut arena, cpu_path);
        assert_eq!(
            cpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }

    let gpu_surface = gpu.surface();
    let cpu_surface = cpu.surface();
    let channel_delta = |a: Color, b: Color| {
        (i32::from(a.r) - i32::from(b.r))
            .abs()
            .max((i32::from(a.g) - i32::from(b.g)).abs())
            .max((i32::from(a.b) - i32::from(b.b)).abs())
    };
    let is_edge = |x: u32, y: u32| {
        let here = cpu_surface.pixel_at(x, y).unwrap_or(Color::WHITE);
        [(1_u32, 0_u32), (0, 1), (u32::MAX, 0), (0, u32::MAX)]
            .iter()
            .any(|&(dx, dy)| {
                let nx = if dx == u32::MAX {
                    x.wrapping_sub(1)
                } else {
                    x + dx
                };
                let ny = if dy == u32::MAX {
                    y.wrapping_sub(1)
                } else {
                    y + dy
                };
                cpu_surface
                    .pixel_at(nx, ny)
                    .is_some_and(|other| channel_delta(here, other) > 8)
            })
    };
    let mut worst_edge = 0i32;
    for y in 0..140 {
        for x in 0..200 {
            let a = gpu_surface.pixel_at(x, y).unwrap_or(Color::TRANSPARENT);
            let b = cpu_surface.pixel_at(x, y).unwrap_or(Color::TRANSPARENT);
            assert!(
                gpu_surface.pixel_at(x, y).is_some() && cpu_surface.pixel_at(x, y).is_some(),
                "both surfaces cover ({x},{y})"
            );
            let delta = channel_delta(a, b);
            if is_edge(x, y) {
                worst_edge = worst_edge.max(delta);
            } else {
                assert!(
                    delta <= 2,
                    "flat-area parity at ({x},{y}): gpu={a:?} cpu={b:?} delta={delta}"
                );
            }
        }
    }
    // AA edge pixels may legitimately differ by a few coverage steps; the
    // 24/255 bound (≈ one coverage eighth at full contrast) is the ceiling.
    assert!(worst_edge <= 24, "edge parity worst delta: {worst_edge}");
}

#[test]
fn gpu_cpu_parity_covers_gradients_beyond_eight_stops() {
    let Some(mut gpu) = try_gpu_or_report() else {
        return;
    };
    // 12 stops inside the shared MAX_GRADIENT_STOPS=32 both backends
    // honour. A regression to per-backend caps shows up here as a
    // CPU/GPU midpoint divergence.
    let stops: Vec<_> = (0..12)
        .map(|index| {
            let t = index as f32 / 11.0;
            GradientStop::new(
                t,
                Color::rgb((40.0 + 200.0 * t) as u8, 120, (240.0 - 200.0 * t) as u8),
            )
        })
        .collect();
    let gradient = LinearGradient {
        angle_degrees: 90.0,
        stops: stops.into_iter().collect(),
    };
    let mut cpu = CpuRenderer::new(200, 140);
    let mut arena = PaintArena::new();
    {
        let mut list = arena.begin_frame(1.0);
        list.push_linear_gradient(Rect::new(10.0, 10.0, 180.0, 120.0), 0.0, &gradient);
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
        assert_eq!(
            cpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    for x in [30_u32, 80, 100, 130, 170] {
        let a = gpu.surface().pixel_at(x, 70).unwrap_or(Color::TRANSPARENT);
        let b = cpu.surface().pixel_at(x, 70).unwrap_or(Color::TRANSPARENT);
        let delta = (i32::from(a.r) - i32::from(b.r)).abs()
            + (i32::from(a.g) - i32::from(b.g)).abs()
            + (i32::from(a.b) - i32::from(b.b)).abs();
        assert!(
            delta <= 6,
            "12-stop gradient parity at x={x}: gpu={a:?} cpu={b:?}"
        );
    }
    // Whole-rectangle parity (T31l): the 5-point probe above can miss a
    // stop-band regression; count every differing pixel in the rect.
    let mut differing = 0usize;
    for y in 10..130_u32 {
        for x in 10..190_u32 {
            let a = gpu.surface().pixel_at(x, y).unwrap_or(Color::TRANSPARENT);
            let b = cpu.surface().pixel_at(x, y).unwrap_or(Color::TRANSPARENT);
            let delta = (i32::from(a.r) - i32::from(b.r)).abs()
                + (i32::from(a.g) - i32::from(b.g)).abs()
                + (i32::from(a.b) - i32::from(b.b)).abs();
            if delta > 12 {
                differing += 1;
            }
        }
    }
    assert!(
        differing == 0,
        "12-stop gradient diverges across the rect: {differing} px"
    );
}

/// Builds a direct-present renderer on a pre-installed shared device at
/// `format`, or `None` when this environment has no adapter (or the strict
/// test gate demands one — see `try_gpu_or_report`).
pub(super) fn shared_renderer(
    format: wgpu::TextureFormat,
) -> Option<(GpuRenderer, std::sync::Arc<SharedGpu>)> {
    try_gpu_or_report()?;
    let (device, queue) = require_device_or_report()?;
    let shared = std::sync::Arc::new(SharedGpu::new());
    shared.install(device, queue, format);
    Some((GpuRenderer::with_shared(shared.clone(), 200, 140), shared))
}

/// Required-GPU device fixture constructor (F20): a failure of the actual
/// device creation after the adapter probe is a failure under
/// `ZELO_REQUIRE_GPU_TESTS`, never a silent skip. `None` otherwise.
pub(super) fn required_gpu_fixture<T>(result: Option<T>, required: bool) -> Option<T> {
    assert!(
        !(result.is_none() && required),
        "ZELO_REQUIRE_GPU_TESTS is set but GPU device creation failed"
    );
    result
}

pub(super) fn require_device_or_report() -> Option<(wgpu::Device, wgpu::Queue)> {
    let required = std::env::var_os("ZELO_REQUIRE_GPU_TESTS").is_some();
    let result = required_gpu_fixture(create_device(), required);
    if result.is_none() {
        eprintln!("skipping GPU test: device creation failed");
    }
    result
}

#[test]
fn required_gpu_rejects_fixture_creation_failure() {
    let failed = std::panic::catch_unwind(|| required_gpu_fixture::<()>(None, true));
    assert!(
        failed.is_err(),
        "required gate must reject a failed fixture"
    );
    let skipped = required_gpu_fixture::<()>(None, false);
    assert!(skipped.is_none(), "optional gate skips a failed fixture");
}

#[test]
fn gpu_cpu_parity_direct_present_bgra_matches_headless() {
    let Some((mut gpu, shared)) = shared_renderer(wgpu::TextureFormat::Bgra8Unorm) else {
        return;
    };
    let mut arena = PaintArena::new();
    {
        let list = scene(&mut arena, None);
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    // P1-13: a missing target is a parity failure, never a silent pass
    // (the old branch accepted `None` and returned green).
    let source = shared.require_source();
    assert!(
        source.is_ok(),
        "direct mode must hand over its target: {source:?}"
    );
    let Some(source) = source.ok() else {
        return;
    };
    assert_eq!(source.format(), wgpu::TextureFormat::Bgra8Unorm);
    assert!(
        shared.take_source().is_none(),
        "presenter drains the source exactly once"
    );
    // Manual readback (the headless diagnostic path) swizzles BGRA→RGBA.
    assert_eq!(gpu.readback(), Ok(()));
    assert_eq!(
        gpu.surface().pixel_at(50, 30),
        Some(Color::rgb(40, 120, 240)),
        "BGRA target reads back as the CPU blue"
    );
    assert_eq!(gpu.surface().pixel_at(2, 2), Some(Color::WHITE));
}

#[test]
fn gpu_cpu_parity_direct_present_srgb_matches_headless() {
    let Some((mut gpu, shared)) = shared_renderer(wgpu::TextureFormat::Rgba8UnormSrgb) else {
        return;
    };
    let mut arena = PaintArena::new();
    {
        let list = scene(&mut arena, None);
        // Dark clear colour exercises the linear clear conversion.
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::rgb(20, 20, 24)),
            Ok(())
        );
    }
    assert!(
        shared.take_source().is_some(),
        "direct mode hands over its target"
    );
    assert_eq!(gpu.readback(), Ok(()));
    let corner = gpu.surface().pixel_at(2, 2).unwrap_or(Color::TRANSPARENT);
    assert!(
        (i32::from(corner.r) - 20).abs() <= 2
            && (i32::from(corner.g) - 20).abs() <= 2
            && (i32::from(corner.b) - 24).abs() <= 2,
        "sRGB clear converts round-trip: {corner:?}"
    );
    let fill = gpu.surface().pixel_at(50, 30).unwrap_or(Color::TRANSPARENT);
    assert!(
        (i32::from(fill.r) - 40).abs() <= 3
            && (i32::from(fill.g) - 120).abs() <= 3
            && (i32::from(fill.b) - 240).abs() <= 3,
        "sRGB shaded fill matches CPU bytes: {fill:?}"
    );
}

#[test]
fn colored_spans_are_not_multiplied_by_the_base_text_tint() {
    let base = Color::rgb(255, 0, 0);
    let (mask, tint) = text_mask_and_tint(base, true);
    assert_eq!(mask, base, "the base colour belongs in the coloured mask");
    assert_eq!(tint, [1.0, 1.0, 1.0, 1.0], "identity draw tint");

    let (mask, tint) = text_mask_and_tint(base, false);
    assert_eq!(mask, Color::WHITE, "uncolored runs share one white mask");
    assert_eq!(tint, rgba(base), "uncolored runs tint at draw time");
}

#[test]
fn transparent_text_keeps_its_selection_and_caret_draws() {
    let transparent = Color::TRANSPARENT;
    assert!(
        !text_run_needs_work(transparent, false, false),
        "invisible text with no decoration does no work"
    );
    assert!(
        text_run_needs_work(transparent, false, true),
        "a transparent input still draws its selection/caret"
    );
    assert!(
        text_run_needs_work(transparent, true, false),
        "coloured spans paint even with a transparent base tint"
    );
    assert!(text_run_needs_work(Color::WHITE, false, false));
}

#[test]
fn a_transparent_tint_survives_uniform_finalization() {
    let uniforms = finalize_uniforms(
        DrawUniforms {
            kind: 3.0,
            fill: [0.0; 4],
            ..DrawUniforms::default()
        },
        false,
    );
    assert_eq!(
        uniforms.fill, [0.0; 4],
        "Color::TRANSPARENT must never be rewritten to an opaque white tint"
    );
    assert_eq!(uniforms.uv, [0.0, 0.0, 1.0, 1.0]);
}
