//! `Arena::reorder_children` must report cycle-forming and duplicate
//! orders instead of silently succeeding (V6-24): both would corrupt
//! the parent pointers every ancestor walk relies on.

use zelo_core::{Arena, Node, NodeId, PhaseError};

fn children_of(arena: &Arena, id: NodeId) -> Vec<NodeId> {
    arena
        .get(id)
        .map_or_else(Vec::new, |node| node.children.iter().copied().collect())
}

#[test]
fn reorder_listing_the_parent_or_an_ancestor_errors() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    let parent = arena.insert(Node::default())?;
    let child = arena.insert(Node::default())?;
    arena.append_child(root, parent)?;
    arena.append_child(parent, child)?;

    assert_eq!(
        arena.reorder_children(parent, &[parent]),
        Err(PhaseError::CycleOrDepthLimit),
        "listing the parent itself must be reported"
    );
    assert_eq!(
        arena.reorder_children(parent, &[root]),
        Err(PhaseError::CycleOrDepthLimit),
        "listing an ancestor must be reported"
    );
    assert_eq!(
        children_of(&arena, parent),
        vec![child],
        "a rejected reorder leaves the child order untouched"
    );
    Ok(())
}

#[test]
fn reorder_with_duplicates_errors() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    let first = arena.insert(Node::default())?;
    let second = arena.insert(Node::default())?;
    arena.append_child(root, first)?;
    arena.append_child(root, second)?;

    assert_eq!(
        arena.reorder_children(root, &[first, first]),
        Err(PhaseError::CycleOrDepthLimit),
        "a duplicated child must be reported"
    );
    assert_eq!(
        children_of(&arena, root),
        vec![first, second],
        "a rejected reorder leaves the child order untouched"
    );
    Ok(())
}

#[test]
fn a_valid_reorder_still_succeeds() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    let mut ids = Vec::new();
    for _ in 0..3 {
        let child = arena.insert(Node::default())?;
        arena.append_child(root, child)?;
        ids.push(child);
    }
    let (a, b, c) = (ids[0], ids[1], ids[2]);

    arena.reorder_children(root, &[c, a, b])?;
    assert_eq!(children_of(&arena, root), vec![c, a, b]);
    assert_eq!(arena.get(c).and_then(|node| node.parent), Some(root));

    // Re-applying the same order again is a no-op success.
    arena.reorder_children(root, &[c, a, b])?;
    assert_eq!(children_of(&arena, root), vec![c, a, b]);
    Ok(())
}
