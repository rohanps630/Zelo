//! Ancestor-aware focus gating: a node under a hidden or disabled
//! ancestor must not hold focus, even when its own flags are fine.

use zelo_core::{Arena, Node, NodeId, PhaseError, can_hold_focus, is_effectively_visible};

/// Builds `root -> grandparent -> parent -> child` with the given flags
/// on the grandparent, parent, and child, returning (arena, child).
fn chain(
    grandparent_visible: bool,
    parent_disabled: bool,
    child_focusable: bool,
    child_visible: bool,
    child_disabled: bool,
) -> Result<(Arena, NodeId), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    let grandparent = arena.insert(Node {
        visible: grandparent_visible,
        ..Node::default()
    })?;
    let parent = arena.insert(Node {
        disabled: parent_disabled,
        ..Node::default()
    })?;
    let child = arena.insert(Node {
        focusable: child_focusable,
        visible: child_visible,
        disabled: child_disabled,
        ..Node::default()
    })?;
    arena.append_child(root, grandparent)?;
    arena.append_child(grandparent, parent)?;
    arena.append_child(parent, child)?;
    Ok((arena, child))
}

#[test]
fn all_visible_focusable_chain_can_hold_focus() -> Result<(), PhaseError> {
    let (arena, child) = chain(true, false, true, true, false)?;
    assert!(can_hold_focus(&arena, child));
    assert!(is_effectively_visible(&arena, child));
    Ok(())
}

#[test]
fn hidden_grandparent_blocks_focus() -> Result<(), PhaseError> {
    let (arena, child) = chain(false, false, true, true, false)?;
    assert!(!can_hold_focus(&arena, child));
    assert!(!is_effectively_visible(&arena, child));
    Ok(())
}

#[test]
fn disabled_parent_blocks_focus() -> Result<(), PhaseError> {
    let (arena, child) = chain(true, true, true, true, false)?;
    assert!(!can_hold_focus(&arena, child));
    assert!(!is_effectively_visible(&arena, child));
    Ok(())
}

#[test]
fn hidden_or_disabled_node_itself_blocks_focus() -> Result<(), PhaseError> {
    let (arena, hidden_child) = chain(true, false, true, false, false)?;
    assert!(!can_hold_focus(&arena, hidden_child));
    let (arena, disabled_child) = chain(true, false, true, true, true)?;
    assert!(!can_hold_focus(&arena, disabled_child));
    Ok(())
}

#[test]
fn non_focusable_node_cannot_hold_focus_but_may_be_effectively_visible() -> Result<(), PhaseError> {
    let (arena, child) = chain(true, false, false, true, false)?;
    assert!(!can_hold_focus(&arena, child));
    assert!(is_effectively_visible(&arena, child));
    Ok(())
}

#[test]
fn missing_id_cannot_hold_focus_or_be_effectively_visible() -> Result<(), PhaseError> {
    let (arena, _child) = chain(true, false, true, true, false)?;
    let missing = NodeId::from_raw(999_999);
    assert!(!can_hold_focus(&arena, missing));
    assert!(!is_effectively_visible(&arena, missing));
    Ok(())
}
