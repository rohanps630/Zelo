//! Regression tests for the phase-4 GPU audit findings: box-shadow radius
//! under negative spread (the CPU clamps the shadow radius at 0; the GPU
//! must too) and the single shared shaded bind group (one group for every
//! shaded draw, because the per-draw uniform offset is dynamic). Skips
//! without an adapter, like the parity tests in `tests.rs`.

use super::*;
use zelo_core::{BoxShadow, Color, Point, Rect};
use zelo_cpu::{CpuRenderer, RenderBackend as _};
use zelo_paint::{PaintArena, Renderer as _, TextRunSpec};

fn differing_beyond(gpu: &SurfaceBuffer, cpu: &SurfaceBuffer, tol: u8) -> usize {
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

fn shadow_scene<'a>(arena: &'a mut PaintArena, radius: f32, shadow: BoxShadow) -> PaintList<'a> {
    let mut list = arena.begin_frame(1.0);
    list.push_box_shadow(Rect::new(40.0, 30.0, 120.0, 80.0), radius, shadow);
    list
}

fn render_both(
    gpu: &mut GpuRenderer,
    cpu: &mut CpuRenderer,
    arena: &mut PaintArena,
    radius: f32,
    shadow: BoxShadow,
) {
    {
        let list = shadow_scene(arena, radius, shadow);
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    {
        let list = shadow_scene(arena, radius, shadow);
        assert_eq!(
            cpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
}

/// Negative spread larger than the corner radius: the CPU shadow radius is
/// `(radius + spread).max(0)`, so the GPU must clamp identically instead of
/// feeding a negative radius into the SDF (which inverts the corners).
#[test]
fn shadow_radius_clamps_at_zero_under_negative_spread() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    let mut cpu = CpuRenderer::new(200, 140);
    let mut arena = PaintArena::new();
    let shadow = BoxShadow::new(0.0, 8.0, 3.0, -36.0, Color::rgba(0, 0, 0, 180));
    render_both(&mut gpu, &mut cpu, &mut arena, 16.0, shadow);
    let d = differing_beyond(gpu.surface(), cpu.surface(), 24);
    assert_eq!(
        d, 0,
        "spread -36 with radius 16: GPU shadow diverges from CPU in {d} px"
    );
}

/// Negative spread past the box half-size: the expanded shadow rect inverts
/// (width and height go negative) and only its blur band still paints, as a
/// degenerate box around the centre. The shader's rounded-box distance must
/// clamp half-extents and radius like the CPU's, not go negative.
#[test]
fn shadow_with_inverted_spread_rect_matches_cpu() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    let mut cpu = CpuRenderer::new(200, 140);
    let mut arena = PaintArena::new();
    let shadow = BoxShadow::new(0.0, 0.0, 40.0, -70.0, Color::rgba(0, 0, 0, 180));
    render_both(&mut gpu, &mut cpu, &mut arena, 8.0, shadow);
    let d = differing_beyond(gpu.surface(), cpu.surface(), 24);
    assert_eq!(
        d, 0,
        "spread -70 inverts the shadow rect: GPU diverges from CPU in {d} px"
    );
}

/// A frame of 64 shaded rects must hold exactly one shaded bind group:
/// the group is identical for every shaded draw because the per-draw
/// uniform offset is dynamic, so a per-draw group Vec (one entry per draw)
/// is pure waste. The pixels must still match the CPU.
#[test]
fn many_shaded_rects_share_one_bind_group() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    gpu.resize_surface(400, 300);
    let mut cpu = CpuRenderer::new(400, 300);
    let mut arena = PaintArena::new();
    fn rects_scene<'a>(arena: &'a mut PaintArena) -> PaintList<'a> {
        let mut list = arena.begin_frame(1.0);
        for index in 0..64_u32 {
            let col = index % 8;
            let row = index / 8;
            let rect = Rect::new(
                10.0 + (col * 48) as f32,
                10.0 + (row * 36) as f32,
                36.0,
                24.0,
            );
            let fill = Color::rgb(
                (40 + index * 3) as u8,
                (200 - index * 2) as u8,
                (90 + index) as u8,
            );
            list.push_rounded_rect(rect, 4.0, fill, 0.0, Color::TRANSPARENT);
        }
        list
    }
    {
        let list = rects_scene(&mut arena);
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    {
        let list = rects_scene(&mut arena);
        assert_eq!(
            cpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    assert_eq!(
        gpu.shaded_group_count(),
        1,
        "64 shaded draws must share exactly one bind group"
    );
    let d = differing_beyond(gpu.surface(), cpu.surface(), 24);
    assert_eq!(
        d, 0,
        "64 shaded rects through one bind group diverge from CPU in {d} px"
    );
}

#[test]
fn evicted_texture_gets_no_cached_bind_group() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    // One 160x30 mask costs ~19 KiB; a 20 KiB budget keeps only the newest.
    gpu.resize_surface(200, 260);
    gpu.textures = super::cache::TextureCache::new(20_000);
    let mut arena = PaintArena::new();
    {
        let mut list = arena.begin_frame(1.0);
        for (index, label) in ["AAAA", "BBBB", "CCCC", "DDDD", "EEEE", "FFFF"]
            .iter()
            .enumerate()
        {
            list.push_text_run(
                TextRunSpec::new(
                    Point::new(20.0, 10.0 + index as f32 * 40.0),
                    label,
                    24.0,
                    Color::BLACK,
                )
                .frame(zelo_core::Size::new(160.0, 30.0)),
            );
        }
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    let Some(device) = gpu.device.as_mut() else {
        return;
    };
    assert!(
        !device.textured_groups.is_empty(),
        "the surviving mask should have a cached bind group"
    );
    for (id, linear) in device.textured_groups.keys() {
        let key = if *linear {
            super::cache::TextureKey::Image(zelo_core::ImageId::from_raw(*id))
        } else {
            super::cache::TextureKey::Mask(*id)
        };
        assert!(
            gpu.textures.contains(key),
            "bind group cached for evicted texture key {key:?}"
        );
    }
}
