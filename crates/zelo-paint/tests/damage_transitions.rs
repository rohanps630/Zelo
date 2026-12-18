//! F08/F09 incremental damage tests: previous-frame clipping, transforms,
//! shadows and focus rings must be covered when they change or disappear.

use zelo_core::{
    Arena, BoxShadow, Color, DirtyFlags, FramePhase, InteractionStyles, LayoutStyle, Node,
    Overflow, Point, Rect,
};
use zelo_paint::{DirtyRegions, PaintArena, emit_arena};

fn transition_ready(arena: &mut Arena) {
    let _ = arena.transition_phase(FramePhase::InputMutation);
}

fn dirty_for(arena: &Arena, root: zelo_core::NodeId, paint: &mut PaintArena) -> DirtyRegions {
    let mut dirty = DirtyRegions::new();
    let mut list = paint.begin_frame(1.0);
    emit_arena(arena, root, &mut list, &mut dirty);
    dirty
}

fn covers(regions: &DirtyRegions, target: Rect) -> bool {
    regions
        .as_slice()
        .iter()
        .any(|region| region.intersect(target) == target)
}

#[test]
fn moving_parent_and_removing_overflow_shadow_clears_old_pixels()
-> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        bounds: Rect::new(0.0, 0.0, 400.0, 400.0),
        ..Node::default()
    })?;
    let parent = arena.insert(Node {
        bounds: Rect::new(0.0, 0.0, 100.0, 100.0),
        prev_bounds: Rect::new(0.0, 0.0, 100.0, 100.0),
        ..Node::default()
    })?;
    let shadow = BoxShadow::new(0.0, 0.0, 10.0, 0.0, Color::BLACK);
    let child = arena.insert(Node {
        bounds: Rect::new(80.0, 80.0, 20.0, 20.0),
        prev_bounds: Rect::new(80.0, 80.0, 20.0, 20.0),
        shadow: Some(shadow),
        prev_shadow: Some(shadow),
        ..Node::default()
    })?;
    arena.append_child(root, parent)?;
    arena.append_child(parent, child)?;
    arena.commit_paint()?;

    // Parent translates by (100, 100), then the overflowing shadowed child
    // disappears in the same rebuild.
    if let Some(node) = arena.get_mut(parent)? {
        node.offset = Point::new(100.0, 100.0);
    }
    arena.remove_subtree(child)?;
    let mut regions = DirtyRegions::new();
    for rect in arena.take_detached_dirty() {
        regions.push(rect);
    }
    // Old shadow reached to x/y 70; the old transform (0,0) must cover it.
    let old_extent = Rect::new(74.0, 74.0, 4.0, 4.0);
    assert!(
        covers(&regions, old_extent),
        "old shadow location must be dirtied, got {:?}",
        regions.as_slice()
    );
    Ok(())
}

#[test]
fn overflow_visible_to_hidden_erases_previous_child_pixels()
-> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let mut paint = PaintArena::new();
    let root = arena.insert(Node {
        bounds: Rect::new(0.0, 0.0, 400.0, 400.0),
        ..Node::default()
    })?;
    let parent = arena.insert(Node {
        bounds: Rect::new(20.0, 20.0, 60.0, 60.0),
        prev_bounds: Rect::new(20.0, 20.0, 60.0, 60.0),
        layout: LayoutStyle {
            overflow: Overflow::Visible,
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let child = arena.insert(Node {
        bounds: Rect::new(120.0, 30.0, 20.0, 20.0),
        prev_bounds: Rect::new(120.0, 30.0, 20.0, 20.0),
        bg_color: Some(Color::BLACK),
        ..Node::default()
    })?;
    arena.append_child(root, parent)?;
    arena.append_child(parent, child)?;
    // Commit with the child's pixels outside the parent's bounds painted,
    // then clear every default dirty flag so only the overflow change moves.
    arena.commit_paint()?;
    arena.clear_all_dirty()?;
    transition_ready(&mut arena);

    // Visible overflow becomes hidden with unchanged descendant geometry.
    if let Some(node) = arena.get_mut(parent)? {
        node.layout.overflow = Overflow::Hidden;
    }
    arena.mark_dirty(parent, DirtyFlags::PAINT)?;
    let regions = dirty_for(&arena, root, &mut paint);
    let old_overflow_pixels = Rect::new(121.0, 31.0, 10.0, 10.0);
    assert!(
        covers(&regions, old_overflow_pixels),
        "previously painted overflowing pixels must be erased, got {:?}",
        regions.as_slice()
    );
    Ok(())
}

#[test]
fn removed_focus_ring_erases_previous_outer_extent() -> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let mut paint = PaintArena::new();
    let root = arena.insert(Node {
        bounds: Rect::new(0.0, 0.0, 200.0, 200.0),
        ..Node::default()
    })?;
    let styles = InteractionStyles {
        focus_ring_width: Some(2.0),
        focus_ring_gap: Some(2.0),
        focus_ring_color: Some(Color::BLACK),
        ..InteractionStyles::default()
    };
    let button = arena.insert(Node {
        bounds: Rect::new(50.0, 50.0, 40.0, 20.0),
        prev_bounds: Rect::new(50.0, 50.0, 40.0, 20.0),
        paint_focus_ring: true,
        interaction_styles: Some(Box::new(styles)),
        ..Node::default()
    })?;
    arena.append_child(root, button)?;
    arena.commit_paint()?;
    arena.clear_all_dirty()?;
    transition_ready(&mut arena);

    // Remove the focus ring without changing bounds.
    if let Some(node) = arena.get_mut(button)? {
        node.interaction_styles = None;
        node.paint_focus_ring = false;
    }
    arena.mark_dirty(button, DirtyFlags::PAINT)?;
    let regions = dirty_for(&arena, root, &mut paint);
    let old_ring = Rect::new(46.0, 46.0, 2.0, 2.0);
    assert!(
        covers(&regions, old_ring),
        "removed ring's previous outer extent must be erased, got {:?}",
        regions.as_slice()
    );
    Ok(())
}
