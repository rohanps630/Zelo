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

/// Wide orders take the hash-set duplicate scan in `reorder_children`
/// (Phase 6: the linear scan was quadratic at 10k children). The wide
/// branch must keep the same reporting: duplicates and ancestor
/// listings error, and re-applying the current order is a no-op.
#[test]
fn wide_orders_keep_the_same_validation() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    let mut ids = Vec::new();
    for _ in 0..40 {
        let child = arena.insert(Node::default())?;
        arena.append_child(root, child)?;
        ids.push(child);
    }

    // Same order: no-op success, structure epoch unchanged.
    let epoch = arena.structure_epoch();
    arena.reorder_children(root, &ids)?;
    assert_eq!(
        arena.structure_epoch(),
        epoch,
        "re-applying the current wide order changes nothing"
    );
    assert_eq!(children_of(&arena, root), ids);

    // A duplicate late in a wide order is reported and changes nothing.
    let mut duplicated = ids.clone();
    if let Some(last) = duplicated.last_mut() {
        *last = ids[0];
    }
    assert_eq!(
        arena.reorder_children(root, &duplicated),
        Err(PhaseError::CycleOrDepthLimit),
        "a duplicated child in a wide order must be reported"
    );
    assert_eq!(children_of(&arena, root), ids);

    // Listing the parent itself among many children is reported too.
    let mut cyclic = ids.clone();
    if let Some(last) = cyclic.last_mut() {
        *last = root;
    }
    assert_eq!(
        arena.reorder_children(root, &cyclic),
        Err(PhaseError::CycleOrDepthLimit),
        "the parent listed in a wide order must be reported"
    );
    assert_eq!(children_of(&arena, root), ids);
    Ok(())
}

/// The wide (hash-set) branch's success path: a genuinely different
/// wide order (here: reversed, 32 children) is applied verbatim,
/// parent pointers follow, and the structure epoch advances exactly
/// once. Re-applying the new order is then a no-op.
#[test]
fn wide_reversed_order_applies_and_advances_the_epoch() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    let mut ids = Vec::new();
    for _ in 0..32 {
        let child = arena.insert(Node::default())?;
        arena.append_child(root, child)?;
        ids.push(child);
    }

    let mut reversed = ids.clone();
    reversed.reverse();
    let epoch = arena.structure_epoch();
    arena.reorder_children(root, &reversed)?;
    assert_eq!(children_of(&arena, root), reversed, "reversal applied");
    assert_eq!(
        arena.structure_epoch(),
        epoch.wrapping_add(1),
        "a changed wide order advances the structure epoch once"
    );
    for &child in &reversed {
        assert_eq!(
            arena.get(child).and_then(|node| node.parent),
            Some(root),
            "parent pointers follow the new order"
        );
    }

    arena.reorder_children(root, &reversed)?;
    assert_eq!(
        arena.structure_epoch(),
        epoch.wrapping_add(1),
        "re-applying the reversed order is a no-op"
    );
    Ok(())
}
