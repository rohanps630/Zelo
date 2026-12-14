//! AccessKit bounds must include paint offsets (scroll position,
//! translates), matching the offset-aware rect hit-testing uses
//! (`zelo_core::effective_bounds`) — not the raw layout `bounds`.

use accesskit::Rect as AccessRect;
use zelo::paint::access::{access_bounds, access_node_id, build_tree_update};
use zelo::prelude::*;
use zelo_core::effective_bounds;

type BoxResult<T> = Result<T, Box<dyn std::error::Error>>;

fn find(update: &accesskit::TreeUpdate, id: NodeId) -> Option<&accesskit::Node> {
    update
        .nodes
        .iter()
        .find(|(node_id, _)| *node_id == access_node_id(id))
        .map(|(_, node)| node)
}

fn accesskit_bounds(update: &accesskit::TreeUpdate, id: NodeId) -> BoxResult<AccessRect> {
    find(update, id)
        .and_then(|node| node.bounds())
        .ok_or_else(|| "node missing from access tree or without bounds".into())
}

fn assert_offset_aware_bounds(
    arena: &Arena,
    update: &accesskit::TreeUpdate,
    id: NodeId,
    scale: f32,
) -> BoxResult<()> {
    let effective = effective_bounds(arena, id).ok_or("effective bounds missing for node")?;
    assert_eq!(
        accesskit_bounds(update, id)?,
        access_bounds(effective, scale),
        "AccessKit bounds equal the offset-aware rect at scale {scale}"
    );
    Ok(())
}

#[test]
fn scrolled_child_announces_offset_aware_bounds_and_sibling_is_unchanged() -> BoxResult<()> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        bounds: Rect::new(0.0, 0.0, 400.0, 300.0),
        ..Node::default()
    })?;
    // A scroll container whose content is painted 200px up.
    let scroller = arena.insert(Node {
        role: SemanticRole::ScrollView,
        label: Some("List".to_owned()),
        bounds: Rect::new(0.0, 0.0, 400.0, 100.0),
        offset: Point::new(0.0, -200.0),
        ..Node::default()
    })?;
    let content = arena.insert(Node {
        bounds: Rect::new(0.0, 0.0, 400.0, 600.0),
        offset: Point::new(6.0, 12.0),
        ..Node::default()
    })?;
    let row = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        label: Some("Row one".to_owned()),
        bounds: Rect::new(8.0, 210.0, 200.0, 32.0),
        offset: Point::new(2.0, 3.0),
        ..Node::default()
    })?;
    let sibling = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        label: Some("Outside".to_owned()),
        bounds: Rect::new(8.0, 120.0, 200.0, 32.0),
        ..Node::default()
    })?;
    arena.append_child(scroller, content)?;
    arena.append_child(content, row)?;
    arena.append_child(root, scroller)?;
    arena.append_child(root, sibling)?;

    // Precondition: offsets really move the row's on-screen rect, and
    // the unscrolled sibling's rect is its raw layout bounds.
    let row_raw = arena
        .get(row)
        .map(|node| node.bounds)
        .ok_or("row missing")?;
    let row_effective = effective_bounds(&arena, row).ok_or("row effective missing")?;
    assert_ne!(
        row_effective, row_raw,
        "test setup: paint offsets must move the row"
    );
    let sibling_raw = arena
        .get(sibling)
        .map(|node| node.bounds)
        .ok_or("sibling missing")?;
    assert_eq!(
        effective_bounds(&arena, sibling).ok_or("sibling effective missing")?,
        sibling_raw,
        "test setup: the sibling is unscrolled"
    );

    let scale = 2.0;
    let update = build_tree_update(&arena, root, scale, None);

    // The scrolled subtree (container, content wrapper, and row)
    // publishes offset-aware bounds.
    assert_offset_aware_bounds(&arena, &update, scroller, scale)?;
    assert_offset_aware_bounds(&arena, &update, content, scale)?;
    assert_offset_aware_bounds(&arena, &update, row, scale)?;

    // Explicitly: the row is not reported at its unscrolled layout rect.
    assert_ne!(
        accesskit_bounds(&update, row)?,
        access_bounds(row_raw, scale),
        "the row must not be reported at the unscrolled rect"
    );

    // The unscrolled sibling outside the scroller is unchanged.
    assert_eq!(
        accesskit_bounds(&update, sibling)?,
        access_bounds(sibling_raw, scale)
    );
    assert_offset_aware_bounds(&arena, &update, sibling, scale)?;
    Ok(())
}
