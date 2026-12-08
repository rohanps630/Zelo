//! Keyed in-place reconciliation: folds a rebuilt view into the live arena.
//!
//! A rebuild no longer tears the tree down and remounts it. Each planned node is
//! matched to a live node by [`NodeKey`], updated in place, and dirtied only when
//! a property really changed, so hovering a button repaints that button instead
//! of the whole window.

use std::collections::HashMap;

use zelo_core::{Arena, NodeId, NodeKey, PhaseError};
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
    plan: PlannedNode,
) -> Result<ReconcileStats, PhaseError> {
    let mut stats = ReconcileStats::default();
    let flags = match arena.get_mut(root)? {
        Some(node) => node.reuse(plan.node),
        None => return Ok(stats),
    };
    if !flags.is_empty() {
        stats.dirty = stats.dirty.saturating_add(1);
        arena.mark_dirty(root, flags)?;
    }
    stats.reused = stats.reused.saturating_add(1);
    reconcile_children(arena, root, plan.children, &mut stats)?;
    Ok(stats)
}

fn reconcile_children(
    arena: &mut Arena,
    parent: NodeId,
    planned: Vec<PlannedNode>,
    stats: &mut ReconcileStats,
) -> Result<(), PhaseError> {
    // Index the live children by key once, so matching is O(N) instead of the
    // O(N²) label scan that made a 4,000-node rebuild superlinear.
    let mut live: HashMap<NodeKey, NodeId> = HashMap::new();
    if let Some(node) = arena.get(parent) {
        for &child in &node.children {
            if let Some(key) = arena.get(child).and_then(|node| node.key) {
                let _ = live.insert(key, child);
            }
        }
    }

    let mut order: Vec<NodeId> = Vec::with_capacity(planned.len());
    for child in planned {
        match live.remove(&child.key) {
            Some(id) => {
                if let Some(node) = arena.get_mut(id)? {
                    let flags = node.reuse(child.node);
                    if !flags.is_empty() {
                        stats.dirty = stats.dirty.saturating_add(1);
                        arena.mark_dirty(id, flags)?;
                    }
                    stats.reused = stats.reused.saturating_add(1);
                }
                reconcile_children(arena, id, child.children, stats)?;
                order.push(id);
            }
            None => {
                stats.inserted = stats.inserted.saturating_add(child.node_count());
                order.push(child.mount(arena)?);
            }
        }
    }

    // Whatever is left in `live` is gone from the view: unmount it entirely,
    // which also releases every scoped subscription inside it.
    for (_, id) in live {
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
        Ok(())
    }
}
