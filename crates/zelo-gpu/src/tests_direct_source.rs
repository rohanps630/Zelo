//! P1-13 direct-present source tests: a direct render must hand over its
//! target, the hand-over drains exactly once, and a missing source fails
//! parity verification instead of passing silently.

use super::tests_present_handoff::{handoff_scene, shared_gpu};
use super::*;
use zelo_core::Color;
use zelo_paint::{PaintArena, Renderer as _};

#[test]
fn bgra_direct_render_requires_source_texture() {
    let Some((mut gpu, shared)) = super::tests::shared_renderer(wgpu::TextureFormat::Bgra8Unorm)
    else {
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
    let source = shared.require_source();
    assert!(
        source.is_ok(),
        "a direct BGRA frame must hand over its target: {source:?}"
    );
    if let Ok(source) = source {
        assert_eq!(source.format(), wgpu::TextureFormat::Bgra8Unorm);
    }
}

#[test]
fn direct_source_is_consumed_exactly_once() {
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
    assert!(
        shared.require_source().is_ok(),
        "the renderer hands its target over once"
    );
    assert!(
        shared.take_source().is_none(),
        "a second take drains nothing: the hand-over is exactly-once"
    );
    // The retained copy is still there for an unchanged frame's
    // re-present (P0-01) — draining the hand-over never drops it.
    let replayed = shared.take_present();
    assert!(
        matches!(&replayed, crate::shared_gpu::PresentHandoff::Retained(_)),
        "a clean redraw re-presents the retained target, got {replayed:?}"
    );
}

#[test]
fn missing_direct_source_fails_parity_verification() {
    let Some((mut gpu, shared)) = shared_gpu() else {
        return;
    };
    // No frame was rendered: the parity check must fail loudly rather
    // than accept a missing target and return green.
    let missing = shared.require_source();
    assert!(
        missing.is_err(),
        "a missing direct source is a parity failure: {missing:?}"
    );
    // The same check passes once a frame hands its target over, so the
    // failure above is the missing texture, not a check that never
    // succeeds.
    let mut arena = PaintArena::new();
    {
        let list = handoff_scene(&mut arena);
        assert_eq!(
            gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    assert!(shared.require_source().is_ok());
}
