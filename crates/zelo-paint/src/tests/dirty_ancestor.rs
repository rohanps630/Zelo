//! A moved ancestor must dirty the previous screen pixels of its descendants.

use zelo_core::{Color, DirtyFlags, FramePhase, Node, Overflow, PhaseError, Point, Rect};

use super::*;

#[test]
fn a_moved_visible_ancestor_dirties_an_overflowing_childs_old_pixels() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            overflow: Overflow::Visible,
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let child = arena.insert(Node {
        bg_color: Some(Color::rgb(255, 0, 0)),
        layout: LayoutStyle {
            overflow: Overflow::Visible,
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    arena.append_child(root, child)?;
    if let Some(node) = arena.get_mut(root)? {
        node.bounds = Rect::new(0.0, 0.0, 100.0, 100.0);
    }
    if let Some(node) = arena.get_mut(child)? {
        // Outside the parent's box: visible overflow, so pixels land on the
        // canvas below and must be erased when the ancestor moves.
        node.bounds = Rect::new(80.0, 20.0, 60.0, 20.0);
    }
    arena.commit_paint()?;

    let mut paint = PaintArena::new();
    arena.transition_phase(FramePhase::LayoutFlush)?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    {
        let mut list = paint.begin_frame(1.0);
        let _ = emit_arena_regions(&arena, root, &mut list);
    }
    arena.transition_phase(FramePhase::InputMutation)?;

    arena.mark_dirty(child, DirtyFlags::PAINT)?;
    if let Some(node) = arena.get_mut(root)? {
        node.offset = Point::new(30.0, 0.0);
    }
    arena.transition_phase(FramePhase::LayoutFlush)?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    let mut list = paint.begin_frame(1.0);
    let regions = emit_arena_regions(&arena, root, &mut list);
    let dirty = regions.bounding_rect();

    assert!(
        dirty.contains(Point::new(82.0, 25.0)),
        "the child's old (unmoved) screen pixels are dirtied: {dirty:?}"
    );
    assert!(
        dirty.contains(Point::new(112.0, 25.0)),
        "the child's new (moved) screen pixels are dirtied: {dirty:?}"
    );
    Ok(())
}
