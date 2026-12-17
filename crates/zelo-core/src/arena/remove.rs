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
        if let Some(parent_id) = self.nodes.get(root).and_then(|n| n.parent) {
            if let Some(parent) = self.nodes.get_mut(parent_id) {
                parent.children.retain(|c| *c != root);
            }
            // The removed subtree's pixels must be painted over, so the
            // parent repaints as well as re-flowing (P2-01: counted so an
            // idle frame needs no scan).
            let _ = self.mark_dirty_local(parent_id, DirtyFlags::LAYOUT);
            let _ = self.mark_dirty_local(parent_id, DirtyFlags::PAINT);
        }

        let mut stack = vec![root];
        let mut removed = 0usize;
        while let Some(id) = stack.pop() {
            if let Some(node) = self.nodes.remove(id) {
                removed += 1;
                // P2-01: a removed dirty node no longer counts.
                if !node.dirty.is_empty() {
                    self.dirty_nodes = self.dirty_nodes.saturating_sub(1);
                }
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
