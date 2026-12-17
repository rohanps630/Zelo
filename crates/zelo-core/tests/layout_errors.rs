//! P1-11 layout error-caching tests: the layout cache state (root,
//! epochs, viewport, scale) is published only after a clean pass, so a
//! backend error — compute, restyle, or write-back — retries the same
//! inputs on the next call instead of trusting a failed layout.

use zelo_core::{Arena, DirtyFlags, LayoutEngine, Node, PhaseError, Size};

fn tree() -> Result<(Arena, zelo_core::NodeId), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    let child = arena.insert(Node::default())?;
    arena.append_child(root, child)?;
    Ok((arena, root))
}

#[test]
fn backend_compute_error_does_not_publish_cache_epoch() -> Result<(), PhaseError> {
    let (mut arena, root) = tree()?;
    let mut engine = LayoutEngine::new();
    let viewport = Size::new(100.0, 100.0);
    engine.compute(&mut arena, root, viewport)?;
    assert!(engine.take_layout_error().is_none());
    assert_eq!(engine.pass_count(), 1);

    arena.mark_dirty(root, DirtyFlags::LAYOUT)?;
    engine.inject_backend_failure_for_test(true);
    engine.compute(&mut arena, root, viewport)?;
    assert!(
        engine.take_layout_error().is_some(),
        "the injected backend error is reported"
    );
    assert_eq!(engine.pass_count(), 2);

    // The failed pass published nothing: an identical call with no new
    // dirt recomputes instead of returning early from the cache.
    engine.inject_backend_failure_for_test(false);
    engine.compute(&mut arena, root, viewport)?;
    assert!(engine.take_layout_error().is_none());
    assert_eq!(
        engine.pass_count(),
        3,
        "the failed pass must not be cached as fresh"
    );
    Ok(())
}

#[test]
fn backend_writeback_error_retries_same_inputs() -> Result<(), PhaseError> {
    let (mut arena, root) = tree()?;
    let mut engine = LayoutEngine::new();
    let viewport = Size::new(100.0, 100.0);
    engine.compute(&mut arena, root, viewport)?;
    assert!(engine.take_layout_error().is_none());

    arena.mark_dirty(root, DirtyFlags::LAYOUT)?;
    engine.inject_writeback_failure_for_test(true);
    engine.compute(&mut arena, root, viewport)?;
    assert!(
        engine.take_layout_error().is_some(),
        "a write-back error is reported"
    );
    let passes = engine.pass_count();

    engine.inject_writeback_failure_for_test(false);
    engine.compute(&mut arena, root, viewport)?;
    assert!(engine.take_layout_error().is_none());
    assert_eq!(
        engine.pass_count(),
        passes + 1,
        "the same inputs recompute after the write-back failed"
    );
    Ok(())
}

#[test]
fn failed_restyle_does_not_mark_layout_fresh() -> Result<(), PhaseError> {
    let (mut arena, root) = tree()?;
    let mut engine = LayoutEngine::new();
    let viewport = Size::new(100.0, 100.0);
    engine.compute(&mut arena, root, viewport)?;
    assert!(engine.take_layout_error().is_none());

    // A style-only change takes the restyle path (the structure epoch is
    // unchanged); the injected error means that pass must not be cached.
    arena.mark_dirty(root, DirtyFlags::LAYOUT)?;
    engine.inject_backend_failure_for_test(true);
    engine.compute(&mut arena, root, viewport)?;
    assert!(engine.take_layout_error().is_some());
    let passes = engine.pass_count();

    engine.inject_backend_failure_for_test(false);
    engine.compute(&mut arena, root, viewport)?;
    assert_eq!(engine.pass_count(), passes + 1);
    Ok(())
}

#[test]
fn successful_retry_restores_expected_geometry() -> Result<(), PhaseError> {
    let (mut arena, root) = tree()?;
    let mut engine = LayoutEngine::new();
    let viewport = Size::new(120.0, 80.0);
    engine.compute(&mut arena, root, viewport)?;
    let expected = arena.get(root).map(|node| node.bounds);

    arena.mark_dirty(root, DirtyFlags::LAYOUT)?;
    engine.inject_backend_failure_for_test(true);
    engine.compute(&mut arena, root, viewport)?;
    assert!(engine.take_layout_error().is_some());
    engine.inject_backend_failure_for_test(false);
    engine.compute(&mut arena, root, viewport)?;
    assert!(engine.take_layout_error().is_none());
    assert_eq!(
        arena.get(root).map(|node| node.bounds),
        expected,
        "the retry lands on the geometry a clean pass produces"
    );
    Ok(())
}

#[test]
fn persistent_layout_failure_remains_diagnostic() -> Result<(), PhaseError> {
    let (mut arena, root) = tree()?;
    let mut engine = LayoutEngine::new();
    let viewport = Size::new(100.0, 100.0);
    engine.compute(&mut arena, root, viewport)?;
    engine.inject_backend_failure_for_test(true);
    for _ in 0..3 {
        arena.mark_dirty(root, DirtyFlags::LAYOUT)?;
        engine.compute(&mut arena, root, viewport)?;
        assert!(
            engine.take_layout_error().is_some(),
            "every failed pass reports its own diagnostic"
        );
    }
    assert!(
        engine.take_layout_error().is_none(),
        "take_layout_error drains the diagnostic once"
    );
    Ok(())
}
