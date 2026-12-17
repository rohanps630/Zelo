//! P0-01 direct-present hand-off tests: an unchanged frame keeps the last
//! GPU target and re-presents it (never the unallocated CPU mirror), a
//! CPU-fallback frame says so explicitly, and a presenter rebuild drops
//! the old generation's target. Skips without an adapter, like the parity
//! tests.

use super::*;
use crate::shared_gpu::PresentHandoff;
use zelo_core::{Color, Point, Rect, Size};
use zelo_cpu::RenderBackend as _;
use zelo_paint::{PaintArena, Renderer as _, TextRunSpec};

/// A small scene with a shaded rounded rect and a text run.
pub(super) fn handoff_scene(arena: &mut PaintArena) -> PaintList<'_> {
    let mut list = arena.begin_frame(1.0);
    list.push_rounded_rect(
        Rect::new(10.0, 10.0, 80.0, 40.0),
        8.0,
        Color::rgb(40, 120, 240),
        2.0,
        Color::rgb(20, 20, 20),
    );
    list.push_text_run(
        TextRunSpec::new(Point::new(100.0, 12.0), "Zelo", 16.0, Color::BLACK)
            .frame(Size::new(90.0, 24.0)),
    );
    list
}

/// A direct-present renderer on an installed shared cell, or `None` when
/// this environment has no adapter (or the strict gate demands one).
pub(super) fn shared_gpu() -> Option<(GpuRenderer, std::sync::Arc<SharedGpu>)> {
    super::tests::try_gpu_or_report()?;
    let (device, queue) = create_device()?;
    let shared = std::sync::Arc::new(SharedGpu::new());
    shared.install(device, queue, wgpu::TextureFormat::Rgba8Unorm);
    Some((GpuRenderer::with_shared(shared.clone(), 200, 140), shared))
}

#[test]
fn direct_present_clean_redraw_preserves_last_texture() {
    let Some((mut gpu, shared)) = shared_gpu() else {
        return;
    };
    let mut arena = PaintArena::new();
    {
        let list = handoff_scene(&mut arena);
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    let first = shared.take_present();
    assert!(
        matches!(&first, PresentHandoff::Fresh(_)),
        "a rendered frame is handed over fresh, got {first:?}"
    );
    // A clean redraw does not render: the retained target is presented
    // again instead of falling back to the unallocated CPU mirror.
    gpu.frame_unchanged();
    let second = shared.take_present();
    assert!(
        matches!(&second, PresentHandoff::Retained(_)),
        "a clean redraw must re-present the retained target, got {second:?}"
    );
    if let PresentHandoff::Retained(texture) = &second {
        assert_eq!(
            (texture.width(), texture.height()),
            (200, 140),
            "the retained target is the frame that was rendered"
        );
    }
}

#[test]
fn direct_present_100_clean_redraws_do_not_exit() {
    let Some((mut gpu, shared)) = shared_gpu() else {
        return;
    };
    let mut arena = PaintArena::new();
    {
        let list = handoff_scene(&mut arena);
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    assert!(matches!(shared.take_present(), PresentHandoff::Fresh(_)));
    // 100 unchanged redraws: every single one must present the retained
    // target — the fatal path was a clean redraw with no hand-over, which
    // fell through to staging the 1x1 mirror and failed the frame length.
    for tick in 0..100 {
        gpu.frame_unchanged();
        let handoff = shared.take_present();
        assert!(
            matches!(&handoff, PresentHandoff::Retained(_)),
            "clean redraw {tick} must re-present the retained target, got {handoff:?}"
        );
    }
    assert!(gpu.is_gpu(), "still GPU-backed after 100 clean redraws");
}

#[test]
fn direct_present_clean_redraw_never_stages_placeholder_mirror() {
    let Some((mut gpu, shared)) = shared_gpu() else {
        return;
    };
    assert_eq!(
        (gpu.surface().width(), gpu.surface().height()),
        (1, 1),
        "direct mode leaves the CPU mirror unallocated (1x1)"
    );
    let mut arena = PaintArena::new();
    {
        let list = handoff_scene(&mut arena);
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    assert!(matches!(shared.take_present(), PresentHandoff::Fresh(_)));
    gpu.frame_unchanged();
    let handoff = shared.take_present();
    assert!(
        !matches!(&handoff, PresentHandoff::Cpu | PresentHandoff::Skip),
        "a clean redraw must never ask for the CPU mirror, got {handoff:?}"
    );
    assert_eq!(
        (gpu.surface().width(), gpu.surface().height()),
        (1, 1),
        "the clean redraw never materialised a placeholder mirror"
    );
}

#[test]
fn direct_present_device_rebuild_discards_old_generation() {
    let Some((mut gpu, shared)) = shared_gpu() else {
        return;
    };
    let mut arena = PaintArena::new();
    {
        let list = handoff_scene(&mut arena);
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    assert!(matches!(shared.take_present(), PresentHandoff::Fresh(_)));
    // Simulate a presenter rebuild: a fresh install bumps the generation
    // (V6-14) and drops the old device's retained target.
    let Some((device, queue)) = create_device() else {
        assert!(
            std::env::var_os("ZELO_REQUIRE_GPU_TESTS").is_none(),
            "ZELO_REQUIRE_GPU_TESTS is set but no GPU adapter exists"
        );
        return;
    };
    shared.install(device, queue, wgpu::TextureFormat::Rgba8Unorm);
    let handoff = shared.take_present();
    assert!(
        matches!(&handoff, PresentHandoff::Skip),
        "an old generation's target is never presented, got {handoff:?}"
    );
    assert!(
        gpu.surface_stale(),
        "a rebuild makes the runtime render in full instead of idling"
    );
    // The next render re-adopts the rebuilt device and hands over fresh.
    {
        let list = handoff_scene(&mut arena);
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    assert!(matches!(shared.take_present(), PresentHandoff::Fresh(_)));
    assert!(!gpu.surface_stale(), "re-adoption clears the stale surface");
}
