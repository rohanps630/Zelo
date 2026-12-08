//! GPU backend tests: fallback correctness through the public constructor,
//! and GPU/CPU pixel parity (exact in flat interiors, tolerant only on
//! anti-aliased edges).

use super::*;
use zelo_core::{Color, LinearGradient, PathData, PathSegment, PathStyle, Point, Rect};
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

#[test]
fn gpu_cpu_parity_is_exact_off_edges_and_tolerant_on_them() {
    let Some(mut gpu) = GpuRenderer::try_new(200, 140) else {
        // No adapter in this environment: parity has nothing to compare.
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
