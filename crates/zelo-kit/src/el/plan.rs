//! The reconcilable plan a view tree turns into: stable keys, node
//! counts, and mounting into the arena.
//!
//! Every walk here is iterative (explicit stack): plan trees can be as
//! deep as `MAX_EL_DEPTH`, and recursive walks overflow a test-thread
//! stack well before that in debug builds.

use super::{El, MAX_EL_DEPTH};
use zelo_core::{Arena, Node, NodeId, NodeKey, PhaseError};

/// A view element that has not been mounted yet, ready for reconciliation.
#[derive(Debug, Clone)]
pub struct PlannedNode {
    pub node: Node,
    /// Stable identity used to match this element against a live node.
    pub key: NodeKey,
    pub children: Vec<Self>,
    /// True when this subtree lost children to the `MAX_EL_DEPTH` cap
    /// (content dropped, never silently — T10b).
    pub truncated: bool,
    /// Duplicate sibling keys found in this subtree and deterministically
    /// re-keyed positionally by `into_plan` (T10a).
    pub duplicate_keys: usize,
    /// First duplicated key, for error reporting.
    pub duplicate_example: Option<NodeKey>,
}

impl Drop for PlannedNode {
    /// Iterative teardown, for the same reason as `El`'s: deep plans must
    /// not drop recursively.
    fn drop(&mut self) {
        let mut stack = std::mem::take(&mut self.children);
        while let Some(mut child) = stack.pop() {
            stack.append(&mut child.children);
        }
    }
}

impl PlannedNode {
    /// Number of nodes this subtree would mount.
    #[must_use]
    pub fn node_count(&self) -> usize {
        let mut count = 0_usize;
        let mut stack = vec![self];
        while let Some(node) = stack.pop() {
            count += 1;
            stack.extend(node.children.iter());
        }
        count
    }

    /// Mounts this subtree as fresh nodes, keeping the planned keys.
    pub fn mount(self, arena: &mut Arena) -> Result<NodeId, PhaseError> {
        // Pre-order with an explicit stack; children are pushed reversed
        // so append order (and thus child order) matches the recursive walk.
        let mut stack: Vec<(PlannedNode, Option<NodeId>)> = vec![(self, None)];
        let mut root_id: Option<NodeId> = None;
        while let Some((node, parent)) = stack.pop() {
            let mut node = std::mem::ManuallyDrop::new(node);
            let children = std::mem::take(&mut node.children);
            let planned_node = std::mem::take(&mut node.node);
            let id = arena.insert(planned_node)?;
            if let Some(parent) = parent {
                arena.append_child(parent, id)?;
            } else {
                root_id = Some(id);
            }
            for child in children.into_iter().rev() {
                stack.push((child, Some(id)));
            }
        }
        debug_assert!(root_id.is_some(), "mount stack emptied without a root");
        match root_id {
            Some(id) => Ok(id),
            None => Err(PhaseError::MutationDuringPaint),
        }
    }
}

impl El {
    /// Turns the view into a reconcilable plan, assigning stable keys.
    ///
    /// An explicit `El::key(..)` is scoped under its parent's key so sibling
    /// containers can reuse the same local key without colliding; anything else
    /// falls back to its parent's key plus its position.
    #[must_use]
    pub fn into_plan(mut self) -> PlannedNode {
        // Iterative walk with an explicit stack: recursive planning blew a
        // 2 MiB test-thread stack well before MAX_EL_DEPTH in debug builds.
        // `take`/`replace` rather than moves throughout: `El` implements `Drop`.
        struct Frame {
            el: El,
            key: NodeKey,
            depth: usize,
            next_child: usize,
            built: Vec<PlannedNode>,
            truncated: bool,
        }
        let root_key = match self.node.key {
            Some(local) => NodeKey::scoped(None, local),
            None => NodeKey::child(None, 0),
        };
        self.node.key = Some(root_key);
        let mut stack = vec![Frame {
            el: self,
            key: root_key,
            depth: 0,
            next_child: 0,
            built: Vec::new(),
            truncated: false,
        }];
        loop {
            let top = stack.len() - 1;
            if stack[top].depth >= MAX_EL_DEPTH
                && stack[top].next_child < stack[top].el.children.len()
            {
                stack[top].truncated = true;
            }
            let descend = stack[top].depth < MAX_EL_DEPTH
                && stack[top].next_child < stack[top].el.children.len();
            if descend {
                let index = stack[top].next_child;
                stack[top].next_child += 1;
                let parent_key = stack[top].key;
                let mut child = std::mem::take(&mut stack[top].el.children[index]);
                let key = match child.node.key {
                    Some(local) => NodeKey::scoped(Some(parent_key), local),
                    None => NodeKey::child(Some(parent_key), index),
                };
                child.node.key = Some(key);
                // A leaf has no descendants to truncate or de-duplicate.
                // Its parent still validates the sibling key on completion.
                if child.children.is_empty() {
                    let leaf = PlannedNode {
                        node: std::mem::take(&mut child.node),
                        key,
                        children: Vec::new(),
                        truncated: false,
                        duplicate_keys: 0,
                        duplicate_example: None,
                    };
                    stack[top].built.push(leaf);
                    continue;
                }
                let depth = stack[top].depth + 1;
                stack.push(Frame {
                    el: child,
                    key,
                    depth,
                    next_child: 0,
                    built: Vec::new(),
                    truncated: false,
                });
                continue;
            }
            let Some(mut frame) = stack.pop() else {
                // Unreachable: a return happens when the root frame pops.
                return PlannedNode {
                    node: Node::default(),
                    key: root_key,
                    children: Vec::new(),
                    truncated: false,
                    duplicate_keys: 0,
                    duplicate_example: None,
                };
            };
            // Duplicate sibling keys under this parent (T10a): first
            // occurrence keeps its key; later duplicates get the stable
            // positional fallback for their index, counted for reporting.
            let mut seen: std::collections::HashSet<NodeKey> =
                std::collections::HashSet::with_capacity(frame.built.len());
            let mut dup_count = 0usize;
            let mut dup_example: Option<NodeKey> = None;
            for (index, child) in frame.built.iter_mut().enumerate() {
                if !seen.insert(child.key) {
                    dup_count += 1;
                    if dup_example.is_none() {
                        dup_example = Some(child.key);
                    }
                    let fallback = NodeKey::child(Some(frame.key), index);
                    child.key = fallback;
                    child.node.key = Some(fallback);
                    seen.insert(fallback);
                }
            }
            let truncated = frame.truncated || frame.built.iter().any(|child| child.truncated);
            let duplicate_keys = dup_count
                + frame
                    .built
                    .iter()
                    .map(|child| child.duplicate_keys)
                    .sum::<usize>();
            let duplicate_example = dup_example
                .or_else(|| frame.built.iter().find_map(|child| child.duplicate_example));
            let planned = PlannedNode {
                node: std::mem::take(&mut frame.el.node),
                key: frame.key,
                children: std::mem::take(&mut frame.built),
                truncated,
                duplicate_keys,
                duplicate_example,
            };
            match stack.last_mut() {
                Some(parent) => parent.built.push(planned),
                None => return planned,
            }
        }
    }
}

impl Default for El {
    fn default() -> Self {
        Self::new()
    }
}
