//! Subtree removal for the arena (extracted from `arena.rs` for the
//! per-file size ratchet; behaviour unchanged).

use super::{Arena, DirtyFlags, FramePhase, NodeId, PhaseError};

impl Arena {
    /// Removes a subtree from the arena in O(k).
    pub fn remove_subtree(&mut self, root: NodeId) -> Result<usize, PhaseError> {
        if self.phase == FramePhase::PaintReadOnly {
            return Err(PhaseError::MutationDuringPaint);
        }
        // Painted pixels outside the parent's bounds (visible overflow,
        // shadows) must repaint after removal or they ghost (T6b).
        self.record_detached_dirty(root);
        if let Some(parent_id) = self.nodes.get(root).and_then(|n| n.parent)
            && let Some(parent) = self.nodes.get_mut(parent_id)
        {
            parent.children.retain(|c| *c != root);
            // The removed subtree's pixels must be painted over, so the parent
            // repaints as well as re-flowing.
            parent.dirty.insert(DirtyFlags::LAYOUT);
            parent.dirty.insert(DirtyFlags::PAINT);
        }

        let mut stack = vec![root];
        let mut removed = 0usize;
        while let Some(id) = stack.pop() {
            if let Some(node) = self.nodes.remove(id) {
                removed += 1;
                // `node.path` is app-owned (PL-0003): unmounting the node
                // must not release the uploaded path, so a re-shown element
                // drawing the same `PathId` still paints. Apps release
                // paths explicitly through `Cx::remove_path`.
                stack.extend(node.children);
            }
        }
        self.structure_epoch = self.structure_epoch.wrapping_add(1);
        self.layout_epoch = self.layout_epoch.wrapping_add(1);
        Ok(removed)
    }
}
