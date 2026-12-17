//! Incremental dirty-node accounting and local dirty marking.

use super::{Arena, DirtyFlags, FramePhase, Node, NodeId, PhaseError};

impl Arena {
    /// Reuses a retained node and schedules only the differences returned
    /// by [`Node::reuse`]. A stale ID returns `None`. Unlike unrestricted
    /// mutable access, this preserves incremental dirty accounting.
    pub fn reuse_node(&mut self, id: NodeId, next: Node) -> Result<Option<DirtyFlags>, PhaseError> {
        if self.phase == FramePhase::PaintReadOnly {
            return Err(PhaseError::MutationDuringPaint);
        }
        let Some(node) = self.nodes.get_mut(id) else {
            return Ok(None);
        };
        let flags = node.reuse(next);
        if !flags.is_empty() {
            self.mark_dirty(id, flags)?;
        }
        Ok(Some(flags))
    }

    /// Constant-time dirty check. After unrestricted [`Self::get_mut`]
    /// access this conservatively returns true until commit or clear.
    #[must_use]
    pub fn has_dirty(&self) -> bool {
        self.unknown_dirty || self.dirty_nodes > 0
    }

    /// Marks `id`'s node dirty without ancestor bubbling, keeping the
    /// incremental dirty-node count exact. Returns `false` for a stale id.
    pub fn mark_dirty_local(&mut self, id: NodeId, flags: DirtyFlags) -> bool {
        if self.phase == FramePhase::PaintReadOnly || flags.is_empty() {
            return false;
        }
        let Some(node) = self.nodes.get_mut(id) else {
            return false;
        };
        let was_clean = node.dirty.is_empty();
        node.dirty.insert(flags);
        if flags.contains(DirtyFlags::LAYOUT) {
            self.layout_epoch = self.layout_epoch.wrapping_add(1);
        }
        if was_clean {
            self.dirty_nodes = self.dirty_nodes.saturating_add(1);
            self.dirty_queue.push(id);
            self.dirty_commit_queue.push(id);
        }
        true
    }
}
