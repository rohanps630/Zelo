//! Keyed in-place reconciliation: folds a rebuilt view into the live arena.
//!
//! A rebuild no longer tears the tree down and remounts it. Each planned node is
//! matched to a live node by [`NodeKey`], updated in place, and dirtied only when
//! a property really changed, so hovering a button repaints that button instead
//! of the whole window.

use std::collections::HashMap;

use zelo_core::{Arena, Node, NodeId, NodeKey, PhaseError};
use zelo_kit::PlannedNode;

/// What one rebuild did to the live tree, for perf assertions and `zelo bench`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ReconcileStats {
    /// Live nodes updated in place; their `NodeId` survived the rebuild.
    pub reused: usize,
    /// Fresh nodes mounted because no live node carried their key.
    pub inserted: usize,
    /// Live nodes unmounted because the view no longer contains them.
    pub removed: usize,
    /// Nodes whose properties actually changed this rebuild.
    pub dirty: usize,
}

/// Folds `plan` into the live tree rooted at `root`, reusing nodes by key.
///
/// A failed step leaves the earlier updates in place, which is safe: the tree is
/// still structurally valid, only stale for one frame.
pub fn reconcile(
    arena: &mut Arena,
    root: NodeId,
    mut plan: PlannedNode,
) -> Result<ReconcileStats, PhaseError> {
    let mut stats = ReconcileStats::default();
    // `take`/`replace`: `PlannedNode` implements `Drop`.
    let flags = match arena.get_mut(root)? {
        Some(node) => node.reuse(std::mem::replace(&mut plan.node, Node::default())),
        None => return Ok(stats),
    };
    if !flags.is_empty() {
        stats.dirty = stats.dirty.saturating_add(1);
        arena.mark_dirty(root, flags)?;
    }
    stats.reused = stats.reused.saturating_add(1);
    reconcile_children(arena, root, std::mem::take(&mut plan.children), &mut stats)?;
    Ok(stats)
}

fn reconcile_children(
    arena: &mut Arena,
    parent: NodeId,
    planned: Vec<PlannedNode>,
    stats: &mut ReconcileStats,
) -> Result<(), PhaseError> {
    let existing_len = arena.get(parent).map_or(0, |node| node.children.len());
    if planned.is_empty() && existing_len == 0 {
        return Ok(());
    }

    // For small containers (<= 4 children) avoid allocating a HashMap; larger
    // lists index by key once so matching stays O(N).
    let mut small_live: Vec<(NodeKey, NodeId)> = Vec::new();
    let mut map_live: HashMap<NodeKey, NodeId> = HashMap::new();
    let mut stale: Vec<NodeId> = Vec::new();
    let use_map = existing_len > 4;
    if let Some(node) = arena.get(parent) {
        if use_map {
            map_live.reserve(existing_len);
        } else {
            small_live.reserve(existing_len);
        }
        for &child in &node.children {
            match arena.get(child).and_then(|node| node.key) {
                Some(key) if use_map => {
                    if let Some(duplicate) = map_live.insert(key, child) {
                        stale.push(duplicate);
                    }
                }
                Some(key) => {
                    if let Some((_, existing)) = small_live.iter_mut().find(|(k, _)| *k == key) {
                        stale.push(*existing);
                        *existing = child;
                    } else {
                        small_live.push((key, child));
                    }
                }
                None => stale.push(child),
            }
        }
    }

    let mut order: Vec<NodeId> = Vec::with_capacity(planned.len());
    for mut child in planned {
        let matched = if use_map {
            map_live.remove(&child.key)
        } else {
            small_live
                .iter()
                .position(|(k, _)| *k == child.key)
                .map(|pos| small_live.swap_remove(pos).1)
        };
        match matched {
            Some(id) => {
                if let Some(node) = arena.get_mut(id)? {
                    let flags = node.reuse(std::mem::replace(&mut child.node, Node::default()));
                    if !flags.is_empty() {
                        stats.dirty = stats.dirty.saturating_add(1);
                        arena.mark_dirty(id, flags)?;
                    }
                    stats.reused = stats.reused.saturating_add(1);
                }
                reconcile_children(arena, id, std::mem::take(&mut child.children), stats)?;
                order.push(id);
            }
            None => {
                stats.inserted = stats.inserted.saturating_add(child.node_count());
                order.push(child.mount(arena)?);
            }
        }
    }

    // Unmount removed, duplicate-keyed, or unkeyed children so no zombie nodes leak.
    for id in stale {
        stats.removed = stats.removed.saturating_add(arena.remove_subtree(id)?);
    }
    for (_, id) in small_live {
        stats.removed = stats.removed.saturating_add(arena.remove_subtree(id)?);
    }
    for (_, id) in map_live {
        stats.removed = stats.removed.saturating_add(arena.remove_subtree(id)?);
    }

    arena.reorder_children(parent, &order)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use zelo_kit::{El, col, text};

    fn plan(theme: bool) -> PlannedNode {
        col()
            .children([
                text("First"),
                text("Second"),
                if theme {
                    text("Dark").bg(zelo_core::Color::BLACK)
                } else {
                    text("Dark").bg(zelo_core::Color::WHITE)
                },
            ])
            .into_plan()
    }

    #[test]
    fn an_unchanged_rebuild_reuses_every_node_and_dirties_nothing() -> Result<(), PhaseError> {
        let mut arena = Arena::new();
        let root = plan(true).mount(&mut arena)?;
        let ids: Vec<NodeId> = arena.iter().map(|(id, _)| id).collect();
        arena.clear_all_dirty()?;

        let stats = reconcile(&mut arena, root, plan(true))?;
        assert_eq!(stats.reused, 4, "every node was reused in place");
        assert_eq!(stats.inserted, 0);
        assert_eq!(stats.removed, 0);
        assert_eq!(stats.dirty, 0, "nothing changed, so nothing dirties");
        let after: Vec<NodeId> = arena.iter().map(|(id, _)| id).collect();
        assert_eq!(after, ids, "the node ids survived the rebuild");
        assert!(arena.iter().all(|(_, node)| node.dirty.is_empty()));
        Ok(())
    }

    #[test]
    fn a_paint_only_change_dirties_paint_without_relayout() -> Result<(), PhaseError> {
        let mut arena = Arena::new();
        let root = plan(true).mount(&mut arena)?;
        arena.clear_all_dirty()?;
        let epoch = arena.layout_epoch();

        let stats = reconcile(&mut arena, root, plan(false))?;
        assert_eq!(stats.dirty, 1, "only the recoloured node dirties");
        assert_eq!(arena.layout_epoch(), epoch, "a recolour never relayouts");
        assert!(
            arena
                .iter()
                .any(|(_, node)| node.dirty == zelo_core::DirtyFlags::PAINT)
        );
        Ok(())
    }

    #[test]
    fn a_removed_child_is_unmounted_and_a_new_one_is_mounted() -> Result<(), PhaseError> {
        let mut arena = Arena::new();
        let root = plan(true).mount(&mut arena)?;
        arena.clear_all_dirty()?;

        let shorter = El::col().children([text("First")]).into_plan();
        let stats = reconcile(&mut arena, root, shorter)?;
        assert_eq!(stats.removed, 2, "the two dropped children are unmounted");
        assert_eq!(stats.reused, 2, "the root and First survive");
        assert_eq!(arena.len(), 2);

        // Inserting a new child wires its parent link and preserves arena.root().
        let grown = El::col()
            .children([text("First").key("a"), text("Added").key("b")])
            .into_plan();
        let _ = reconcile(&mut arena, root, grown)?;
        assert_eq!(arena.root(), Some(root));
        let children = arena
            .get(root)
            .map(|n| n.children.clone())
            .unwrap_or_default();
        assert_eq!(children.len(), 2);
        for child in &children {
            assert_eq!(arena.get(*child).and_then(|n| n.parent), Some(root));
        }

        // Reordering keyed children bumps structure_epoch so LayoutEngine updates order.
        let epoch_before = arena.structure_epoch();
        let swapped = El::col()
            .children([text("Added").key("b"), text("First").key("a")])
            .into_plan();
        let _ = reconcile(&mut arena, root, swapped)?;
        assert_ne!(arena.structure_epoch(), epoch_before);
        Ok(())
    }
}
