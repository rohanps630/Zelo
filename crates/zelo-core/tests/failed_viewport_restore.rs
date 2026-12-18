//! F03 regression: a failed layout write-back must not leave geometry from
//! a different viewport that a stale layout cache stamp then treats as valid.

use zelo_core::{Arena, LayoutEngine, Node, PhaseError, Size};

fn fixed(width: f32, height: f32) -> Node {
    Node {
        layout: zelo_core::LayoutStyle {
            width: Some(width),
            height: Some(height),
            ..zelo_core::LayoutStyle::default()
        },
        ..Node::default()
    }
}

#[test]
fn failed_writeback_then_previous_viewport_restores_geometry() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    // Root width is viewport-relative, so viewport A and B produce different
    // geometry for the same structurally unchanged tree.
    let root = arena.insert(Node {
        layout: zelo_core::LayoutStyle {
            height: Some(50.0),
            ..zelo_core::LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let child = arena.insert(fixed(40.0, 20.0))?;
    arena.append_child(root, child)?;
    let mut engine = LayoutEngine::new();
    let viewport_a = Size::new(100.0, 100.0);
    let viewport_b = Size::new(200.0, 100.0);

    engine.compute(&mut arena, root, viewport_a)?;
    let expected = arena.get(root).map(|node| node.bounds);
    assert_eq!(expected, Some(zelo_core::Rect::new(0.0, 0.0, 100.0, 50.0)));

    // Move to viewport B (viewport-driven reflow, no new dirt) and fail
    // during write-back after geometry changed.
    engine.inject_writeback_failure_for_test(true);
    engine.compute(&mut arena, root, viewport_b)?;
    assert!(engine.take_layout_error().is_some());
    engine.inject_writeback_failure_for_test(false);

    // Returning to viewport A must restore A's geometry, never leave B's.
    engine.compute(&mut arena, root, viewport_a)?;
    assert!(engine.take_layout_error().is_none());
    let restored = arena.get(root).map(|node| node.bounds);
    assert_eq!(
        restored, expected,
        "previous viewport restores its own geometry after a failed pass"
    );
    Ok(())
}
