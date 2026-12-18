//! Paint-baseline commit (moved from `arena.rs` for the LOC ratchet).

use super::*;

impl Arena {
    /// Records the painted bounds as the new baseline for the next frame's dirty rects.
    ///
    /// Called after a frame is presented, so an untouched node contributes nothing
    /// to the next frame's dirty regions.
    pub fn commit_paint(&mut self) -> Result<(), PhaseError> {
        if self.phase == FramePhase::PaintReadOnly {
            return Err(PhaseError::MutationDuringPaint);
        }
        if self.unknown_dirty {
            self.dirty_nodes = 0;
            self.dirty_commit_queue.clear();
            for (id, node) in self.nodes.iter_mut() {
                if !node.dirty.is_empty() {
                    self.dirty_commit_queue.push(id);
                    self.dirty_nodes = self.dirty_nodes.saturating_add(1);
                }
                node.prev_bounds = node.bounds;
                node.prev_offset = node.offset;
                node.prev_shadow = node.shadow;
                node.prev_shadow_secondary = node.shadow_secondary;
                node.prev_overflow = node.layout.overflow;
                node.prev_interaction_styles = node.interaction_styles.clone();
            }
            self.unknown_dirty = false;
        } else {
            for id in self.dirty_commit_queue.iter().copied() {
                if let Some(node) = self.nodes.get_mut(id) {
                    node.prev_bounds = node.bounds;
                    node.prev_offset = node.offset;
                    node.prev_shadow = node.shadow;
                    node.prev_shadow_secondary = node.shadow_secondary;
                    node.prev_overflow = node.layout.overflow;
                    node.prev_interaction_styles = node.interaction_styles.clone();
                }
            }
        }
        Ok(())
    }
}
