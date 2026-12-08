//! Hit-testing and keyboard focus traversal reading directly from the post-layout [`Arena`].

use crate::arena::{Arena, NodeId};
use crate::geometry::Point;

/// Finds the topmost visible node containing `point` (back-to-front paint order).
#[must_use]
pub fn hit_test(arena: &Arena, root: NodeId, point: Point) -> Option<NodeId> {
    let node = arena.get(root)?;
    if !node.visible || !node.bounds.contains(point) {
        return None;
    }
    // Reverse child order so later-painted (topmost) children win.
    for &child_id in node.children.iter().rev() {
        if let Some(hit) = hit_test(arena, child_id, point) {
            return Some(hit);
        }
    }
    Some(root)
}

/// Collects all visible focusable nodes in depth-first document order.
#[must_use]
pub fn collect_focusable(arena: &Arena, root: NodeId) -> Vec<NodeId> {
    let mut out = Vec::new();
    collect_focusable_rec(arena, root, &mut out);
    out
}

fn collect_focusable_rec(arena: &Arena, id: NodeId, out: &mut Vec<NodeId>) {
    let Some(node) = arena.get(id) else {
        return;
    };
    if !node.visible {
        return;
    }
    if node.focusable && !node.bounds.is_empty() {
        out.push(id);
    }
    for &child in &node.children {
        collect_focusable_rec(arena, child, out);
    }
}

/// Returns the next focusable node after `current` (wrapping around).
#[must_use]
pub fn next_focusable(arena: &Arena, root: NodeId, current: Option<NodeId>) -> Option<NodeId> {
    let list = collect_focusable(arena, root);
    if list.is_empty() {
        return None;
    }
    match current.and_then(|cur| list.iter().position(|&id| id == cur)) {
        Some(idx) => list.get((idx + 1) % list.len()).copied(),
        None => list.first().copied(),
    }
}
