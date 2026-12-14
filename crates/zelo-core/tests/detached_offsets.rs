//! Detached-subtree clip offsets must be accumulated top-down
//! (PL-0003 phase 7): an ancestor's clip is translated by its own
//! offset plus every offset above it. The old bottom-up walk
//! translated a clipping parent by only the offsets at and below it,
//! so a grandparent `.offset(..)` shifted the clip away from the
//! removed child's on-screen pixels and left a ghost behind.

use zelo_core::{Arena, LayoutStyle, Node, Overflow, Point, Rect};

fn covers(rects: &[Rect], x: f32, y: f32) -> bool {
    rects.iter().any(|rect| rect.contains(Point::new(x, y)))
}

#[test]
fn detached_dirty_translates_clipping_parent_by_grandparent_offset()
-> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    // Grandparent carries the offset; the parent clips.
    let grandparent = arena.insert(Node {
        bounds: Rect::new(0.0, 0.0, 400.0, 400.0),
        prev_bounds: Rect::new(0.0, 0.0, 400.0, 400.0),
        offset: Point::new(50.0, 30.0),
        ..Node::default()
    })?;
    let parent = arena.insert(Node {
        bounds: Rect::new(10.0, 10.0, 100.0, 100.0),
        prev_bounds: Rect::new(10.0, 10.0, 100.0, 100.0),
        offset: Point::new(5.0, 5.0),
        layout: LayoutStyle {
            overflow: Overflow::Hidden,
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    // On screen the child sits at (20+55, 20+35) = (75, 55), 80x80,
    // fully inside the parent's on-screen clip (65, 45, 100x100).
    let child = arena.insert(Node {
        bounds: Rect::new(20.0, 20.0, 80.0, 80.0),
        prev_bounds: Rect::new(20.0, 20.0, 80.0, 80.0),
        ..Node::default()
    })?;
    arena.append_child(grandparent, parent)?;
    arena.append_child(parent, child)?;

    arena.record_detached_dirty(child);
    let rects = arena.take_detached_dirty();

    assert!(
        covers(&rects, 76.0, 56.0),
        "detached dirty must cover the child's on-screen top-left, got {rects:?}"
    );
    // (150, 130) is inside the child's true on-screen rect but outside
    // the wrongly translated clip (15, 15, 100x100): bottom-up
    // accumulation clipped exactly these pixels away.
    assert!(
        covers(&rects, 150.0, 130.0),
        "detached dirty must cover the child's on-screen bottom-right \
         (grandparent offset applied to the parent clip), got {rects:?}"
    );
    Ok(())
}
