//! Keyed in-place reconciliation: folds a rebuilt view into the live arena.
//!
//! A rebuild no longer tears the tree down and remounts it. Each planned node is
//! matched to a live node by [`NodeKey`], updated in place, and dirtied only when
//! a property really changed, so hovering a button repaints that button instead
//! of the whole window.

use std::collections::HashMap;

use zelo_core::{Arena, DirtyFlags, NodeId, NodeKey, PhaseError, SemanticRole};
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
    /// Sibling keys that occurred more than once under one parent and
    /// were deterministically re-keyed positionally (T10a).
    pub duplicate_keys: usize,
    /// First duplicated key seen, for the runtime's `last_error` report.
    pub first_duplicate_key: Option<NodeKey>,
    /// First parent whose unkeyed child count changed while a focused or
    /// live (motion/interaction) node sat among those siblings, so
    /// positional identity shifted under it (debug builds only, Task 7).
    pub positional_shift_parent: Option<NodeKey>,
    /// Role of that parent, for the runtime's warning message.
    pub positional_shift_role: Option<SemanticRole>,
    /// The parent node itself, so the warning can carry its site (D11).
    pub positional_shift_node: Option<NodeId>,
}

/// Folds `plan` into the live tree rooted at `root`, reusing nodes by key.
///
/// A failed step leaves the earlier updates in place, which is safe: the tree is
/// still structurally valid, only stale for one frame.
/// Folds `plan` into the live tree, plus the runtime's live-node set (in-flight motion and
/// hover/press targets) for the debug positional-identity warning: when an
/// unkeyed parent's child count changes while one of those nodes — or the
/// focused node — sits among its unkeyed siblings, the first such parent is
/// recorded in [`ReconcileStats::positional_shift_parent`]. Debug builds
/// only; release builds record `None` and pay nothing for the check.
pub fn reconcile_sensitive(
    arena: &mut Arena,
    root: NodeId,
    mut plan: PlannedNode,
    sensitive: &[NodeId],
) -> Result<ReconcileStats, PhaseError> {
    let mut stats = ReconcileStats::default();
    let root_old_direction = arena.get(root).map(|node| node.layout.text_direction);
    let root_new_direction = plan.node.layout.text_direction;
    // The node holding focus when the rebuild starts: if it sits among
    // unkeyed siblings whose count changes below, its identity shifts.
    let focused = if cfg!(debug_assertions) {
        arena.focused()
    } else {
        None
    };
    // `take`/`replace`: `PlannedNode` implements `Drop`.
    let Some(flags) = arena.reuse_node(root, std::mem::take(&mut plan.node))? else {
        return Ok(stats);
    };
    if !flags.is_empty() {
        stats.dirty = stats.dirty.saturating_add(1);
    }
    if root_old_direction.is_some_and(|old| old != root_new_direction) {
        mark_subtree_layout(arena, root)?;
    }
    stats.reused = stats.reused.saturating_add(1);
    let root_key = plan.key;
    reconcile_children(
        arena,
        root,
        root_key,
        std::mem::take(&mut plan.children),
        &mut stats,
        focused,
        sensitive,
    )?;
    Ok(stats)
}

/// Marks `root` and its live subtree layout-dirty: used when a node's
/// explicit text direction changed, which changes the *resolved*
/// direction of every `Inherit` descendant (ADR 0008).
fn mark_subtree_layout(arena: &mut Arena, root: NodeId) -> Result<(), PhaseError> {
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        arena.mark_dirty(id, DirtyFlags::LAYOUT)?;
        if let Some(node) = arena.get(id) {
            stack.extend(node.children.iter().copied());
        }
    }
    Ok(())
}

fn reconcile_children(
    arena: &mut Arena,
    parent: NodeId,
    parent_key: NodeKey,
    planned: Vec<PlannedNode>,
    stats: &mut ReconcileStats,
    focused: Option<NodeId>,
    sensitive: &[NodeId],
) -> Result<(), PhaseError> {
    // Iterative frame machine (explicit stack): deep trees must not
    // overflow the call stack (T10c). Processing order, matching, and
    // stats are identical to the recursive fold.
    struct Frame {
        parent: NodeId,
        parent_key: NodeKey,
        planned: std::vec::IntoIter<PlannedNode>,
        index: usize,
        entered: bool,
        use_map: bool,
        same_order: bool,
        small_live: Vec<(NodeKey, NodeId)>,
        map_live: HashMap<NodeKey, NodeId>,
        stale: Vec<NodeId>,
        seen_keys: std::collections::HashSet<NodeKey>,
        order: Vec<NodeId>,
        pending: Option<NodeId>,
        /// Planned children whose key is the positional fallback (debug
        /// positional-identity warning; 0 in release builds).
        planned_unkeyed: usize,
    }
    impl Frame {
        fn new(parent: NodeId, parent_key: NodeKey, planned: Vec<PlannedNode>) -> Self {
            let capacity = planned.len();
            // A planned child is unkeyed exactly when `into_plan` gave it the
            // positional fallback key for its slot under this parent.
            let planned_unkeyed = if cfg!(debug_assertions) {
                planned
                    .iter()
                    .enumerate()
                    .filter(|(index, child)| child.key == NodeKey::child(Some(parent_key), *index))
                    .count()
            } else {
                0
            };
            Self {
                parent,
                parent_key,
                planned: planned.into_iter(),
                index: 0,
                entered: false,
                use_map: false,
                same_order: false,
                small_live: Vec::with_capacity(capacity),
                map_live: HashMap::new(),
                stale: Vec::new(),
                seen_keys: std::collections::HashSet::with_capacity(capacity),
                order: Vec::with_capacity(capacity),
                pending: None,
                planned_unkeyed,
            }
        }
    }

    let mut stack = vec![Frame::new(parent, parent_key, planned)];
    while !stack.is_empty() {
        let top = stack.len() - 1;
        if let Some(id) = stack[top].pending.take() {
            stack[top].order.push(id);
        }
        if !stack[top].entered {
            stack[top].entered = true;
            let frame_parent = stack[top].parent;
            let frame_parent_key = stack[top].parent_key;
            // Debug positional-identity warning: live unkeyed siblings are
            // the children whose key is still the positional fallback for
            // their slot (counted in the scan below).
            let mut live_unkeyed = 0_usize;
            let mut sensitive_among = false;
            let existing_len = arena
                .get(frame_parent)
                .map_or(0, |node| node.children.len());
            if stack[top].planned.len() == 0 && existing_len == 0 {
                stack.pop();
                continue;
            }
            // A wide, unchanged sibling sequence needs no live-key map
            // or reorder. Validate the entire sequence before reusing IDs.
            // Duplicates must still take the ordinary diagnostic path.
            if existing_len > 4
                && existing_len == stack[top].planned.len()
                && let Some(parent) = arena.get(frame_parent)
            {
                let frame = &mut stack[top];
                frame.same_order =
                    parent
                        .children
                        .iter()
                        .zip(frame.planned.as_slice())
                        .all(|(&id, plan)| {
                            arena.get(id).and_then(|n| n.key) == Some(plan.key)
                                && frame.seen_keys.insert(plan.key)
                        });
                if frame.same_order {
                    continue;
                }
                frame.seen_keys.clear();
            }
            stack[top].use_map = existing_len > 4;
            let use_map = stack[top].use_map;
            if let Some(node) = arena.get(frame_parent) {
                if use_map {
                    stack[top].map_live.reserve(existing_len);
                } else {
                    stack[top].small_live.reserve(existing_len);
                }
                for ci in 0..node.children.len() {
                    let child_id = node.children[ci];
                    let child_key = arena.get(child_id).and_then(|n| n.key);
                    if cfg!(debug_assertions)
                        && let Some(key) = child_key
                        && key == NodeKey::child(Some(frame_parent_key), ci)
                    {
                        live_unkeyed += 1;
                        if focused == Some(child_id) || sensitive.contains(&child_id) {
                            sensitive_among = true;
                        }
                    }
                    match child_key {
                        Some(key) if use_map => {
                            if let Some(duplicate) = stack[top].map_live.insert(key, child_id) {
                                stack[top].stale.push(duplicate);
                            }
                        }
                        Some(key) => {
                            if let Some(pos) =
                                stack[top].small_live.iter().position(|(k, _)| *k == key)
                            {
                                let existing = stack[top].small_live[pos].1;
                                stack[top].stale.push(existing);
                                stack[top].small_live[pos].1 = child_id;
                            } else {
                                stack[top].small_live.push((key, child_id));
                            }
                        }
                        None => stack[top].stale.push(child_id),
                    }
                }
            }
            // Same parent, different unkeyed population, and a live node
            // among the old unkeyed siblings: identity shifted by slot.
            // Record the first such parent only; the runtime reports it.
            if cfg!(debug_assertions)
                && stats.positional_shift_parent.is_none()
                && live_unkeyed != stack[top].planned_unkeyed
                && sensitive_among
            {
                stats.positional_shift_parent = Some(frame_parent_key);
                stats.positional_shift_role = arena.get(frame_parent).map(|node| node.role);
                stats.positional_shift_node = Some(frame_parent);
            }
        }

        let Some(mut child) = stack[top].planned.next() else {
            if stack[top].same_order {
                stack.pop();
                continue;
            }
            // Frame finished: unmount leftovers, then reorder children.
            let frame_parent = stack[top].parent;
            let stale = std::mem::take(&mut stack[top].stale);
            let small_live = std::mem::take(&mut stack[top].small_live);
            let map_live = std::mem::take(&mut stack[top].map_live);
            let order = std::mem::take(&mut stack[top].order);
            stack.pop();
            for id in stale {
                stats.removed = stats.removed.saturating_add(arena.remove_subtree(id)?);
            }
            for (_, id) in small_live {
                stats.removed = stats.removed.saturating_add(arena.remove_subtree(id)?);
            }
            for (_, id) in map_live {
                stats.removed = stats.removed.saturating_add(arena.remove_subtree(id)?);
            }
            arena.reorder_children(frame_parent, &order)?;
            continue;
        };
        let index = stack[top].index;
        stack[top].index += 1;
        let frame_parent_key = stack[top].parent_key;
        let use_map = stack[top].use_map;

        // Duplicate sibling keys (T10a): first occurrence keeps the key;
        // later duplicates get the stable positional fallback.
        if !stack[top].same_order && !stack[top].seen_keys.insert(child.key) {
            stats.duplicate_keys = stats.duplicate_keys.saturating_add(1);
            if stats.first_duplicate_key.is_none() {
                stats.first_duplicate_key = Some(child.key);
            }
            let fallback = NodeKey::child(Some(frame_parent_key), index);
            child.key = fallback;
            child.node.key = Some(fallback);
            stack[top].seen_keys.insert(child.key);
        }

        let matched = if stack[top].same_order {
            arena
                .get(stack[top].parent)
                .and_then(|n| n.children.get(index).copied())
        } else if use_map {
            stack[top].map_live.remove(&child.key)
        } else {
            stack[top]
                .small_live
                .iter()
                .position(|(k, _)| *k == child.key)
                .map(|pos| stack[top].small_live.swap_remove(pos).1)
        };
        match matched {
            Some(id) => {
                let old_direction = arena.get(id).map(|node| node.layout.text_direction);
                let new_direction = child.node.layout.text_direction;
                if let Some(flags) = arena.reuse_node(id, std::mem::take(&mut child.node))? {
                    if !flags.is_empty() {
                        stats.dirty = stats.dirty.saturating_add(1);
                    }
                    stats.reused = stats.reused.saturating_add(1);
                }
                if old_direction.is_some_and(|old| old != new_direction) {
                    mark_subtree_layout(arena, id)?;
                }
                // Avoid constructing a traversal frame for a retained leaf.
                // Both sides must be empty so removals still unmount.
                if child.children.is_empty() && arena.get(id).is_some_and(|n| n.children.is_empty())
                {
                    stack[top].order.push(id);
                    continue;
                }
                let child_key = child.key;
                let grandchildren = std::mem::take(&mut child.children);
                stack[top].pending = Some(id);
                stack.push(Frame::new(id, child_key, grandchildren));
            }
            None => {
                stats.inserted = stats.inserted.saturating_add(child.node_count());
                let mounted = child.mount(arena)?;
                stack[top].order.push(mounted);
            }
        }
    }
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

        let stats = reconcile_sensitive(&mut arena, root, plan(true), &[])?;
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

        let stats = reconcile_sensitive(&mut arena, root, plan(false), &[])?;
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
        let stats = reconcile_sensitive(&mut arena, root, shorter, &[])?;
        assert_eq!(stats.removed, 2, "the two dropped children are unmounted");
        assert_eq!(stats.reused, 2, "the root and First survive");
        assert_eq!(arena.len(), 2);

        // Inserting a new child wires its parent link and preserves arena.root().
        let grown = El::col()
            .children([text("First").key("a"), text("Added").key("b")])
            .into_plan();
        let _ = reconcile_sensitive(&mut arena, root, grown, &[])?;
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
        let _ = reconcile_sensitive(&mut arena, root, swapped, &[])?;
        assert_ne!(arena.structure_epoch(), epoch_before);
        Ok(())
    }

    #[test]
    fn reversing_many_keyed_children_with_grandchildren_preserves_plan_order()
    -> Result<(), PhaseError> {
        fn keyed_rows(order: &[&str]) -> PlannedNode {
            let mut root = El::col();
            for label in order {
                root = root.child(
                    El::col()
                        .key(*label)
                        .child(text("cell"))
                        .child(text("cell2")),
                );
            }
            root.into_plan()
        }
        let labels = ["r0", "r1", "r2", "r3", "r4", "r5", "r6", "r7"];
        let mut arena = Arena::new();
        let root = keyed_rows(&labels).mount(&mut arena)?;
        arena.clear_all_dirty()?;
        let initial_ids: Vec<NodeId> = arena
            .get(root)
            .map(|n| n.children.iter().copied().collect())
            .unwrap_or_default();
        assert_eq!(initial_ids.len(), labels.len());
        // initial_ids[i] is the node for labels[i] (mount is preorder).
        let mut reversed = labels;
        reversed.reverse();
        let stats = reconcile_sensitive(&mut arena, root, keyed_rows(&reversed), &[])?;
        assert_eq!(stats.inserted, 0);
        assert_eq!(stats.removed, 0);
        let children: Vec<NodeId> = arena
            .get(root)
            .map(|n| n.children.iter().copied().collect())
            .unwrap_or_default();
        let expected: Vec<NodeId> = labels
            .iter()
            .rev()
            .map(|label| initial_ids[labels.iter().position(|l| l == label).unwrap_or(0)])
            .collect();
        assert_eq!(
            children, expected,
            "children order must follow the reversed plan"
        );
        Ok(())
    }

    #[test]
    fn unkeyed_rows_relabel_in_place_without_scrambling() -> Result<(), PhaseError> {
        fn rows(order: &[&str]) -> PlannedNode {
            let mut root = El::col();
            for label in order {
                root = root.child(El::col().child(text(*label)).child(text("c2")));
            }
            root.into_plan()
        }
        let mut arena = Arena::new();
        let root = rows(&["a", "b", "c", "d", "e", "f", "g", "h"]).mount(&mut arena)?;
        arena.clear_all_dirty()?;
        let _ = reconcile_sensitive(
            &mut arena,
            root,
            rows(&["h", "g", "f", "e", "d", "c", "b", "a"]),
            &[],
        )?;
        let labels: Vec<String> = arena
            .get(root)
            .map(|n| {
                n.children
                    .iter()
                    .filter_map(|id| arena.get(*id))
                    .filter_map(|row| row.children.first())
                    .filter_map(|cell| arena.get(*cell))
                    .filter_map(|n| n.label.clone())
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(
            labels,
            ["h", "g", "f", "e", "d", "c", "b", "a"],
            "positional rows relabel in place, children order preserved"
        );
        Ok(())
    }
}

#[cfg(test)]
mod stable_tests;
