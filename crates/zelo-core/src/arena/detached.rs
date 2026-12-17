//! Detached-subtree dirty tracking: pixels a removed subtree painted
//! outside its parent's bounds would otherwise ghost on screen (T6b).

use super::*;

impl Arena {
    /// Drains screen-space rects painted by subtrees removed since the
    /// last drain. The runtime merges them into the next frame's dirty
    /// regions so the repaint clears exactly those pixels.
    pub fn take_detached_dirty(&mut self) -> Vec<Rect> {
        std::mem::take(&mut self.detached_dirty)
    }

    /// Records the painted rects of the subtree at `root` (bounds union
    /// previous bounds, shadow reach, ancestor-clipped) before removal.
    pub fn record_detached_dirty(&mut self, root: NodeId) {
        // Ancestor screen-space offset and clip. Collect the chain
        // upward first, then walk it top-down: an ancestor's clip must
        // be translated by its own offset plus every offset above it,
        // which a bottom-up accumulation cannot know yet when it
        // reaches that ancestor.
        let mut chain: Vec<NodeId> = Vec::new();
        let mut cursor = self.nodes.get(root).and_then(|node| node.parent);
        while let Some(id) = cursor {
            if chain.len() > self.nodes.len() {
                break;
            }
            let Some(node) = self.nodes.get(id) else {
                break;
            };
            chain.push(id);
            cursor = node.parent;
        }
        let mut base_offset = Point::ZERO;
        let mut base_clip: Option<Rect> = None;
        for &id in chain.iter().rev() {
            let Some(node) = self.nodes.get(id) else {
                continue;
            };
            base_offset = base_offset + node.offset;
            if matches!(
                node.layout.overflow,
                crate::layout::Overflow::Hidden
                    | crate::layout::Overflow::Clip
                    | crate::layout::Overflow::Scroll
            ) && !node.bounds.is_empty()
            {
                let screen = node.bounds.translated(base_offset);
                base_clip = Some(match base_clip {
                    Some(clip) => clip.intersect(screen),
                    None => screen,
                });
            }
        }

        let mut stack = vec![(root, base_offset, base_clip)];
        while let Some((id, accum, clip)) = stack.pop() {
            let Some(node) = self.nodes.get(id) else {
                continue;
            };
            let total = accum + node.offset;
            let region = node
                .prev_bounds
                .translated(total)
                .union(node.bounds.translated(total));
            if !region.is_empty() {
                // Every outer layer — the current primary and secondary
                // shadows and the ones the last frame committed — reaches
                // past the node's bounds (P1-02). Inset layers stay
                // inside the surface and add no reach.
                let mut region = region;
                for shadow in [
                    node.shadow,
                    node.shadow_secondary,
                    node.prev_shadow,
                    node.prev_shadow_secondary,
                ]
                .into_iter()
                .flatten()
                .filter(|layer| !layer.inset)
                {
                    let (left, top, right, bottom) = shadow.reach();
                    region = Rect::new(
                        region.x - left,
                        region.y - top,
                        region.width + left + right,
                        region.height + top + bottom,
                    );
                }
                let region = match clip {
                    Some(clip) => region.intersect(clip),
                    None => region,
                };
                if !region.is_empty() {
                    self.detached_dirty.push(region);
                }
            }
            let child_clip = if matches!(
                node.layout.overflow,
                crate::layout::Overflow::Hidden
                    | crate::layout::Overflow::Clip
                    | crate::layout::Overflow::Scroll
            ) && !node.bounds.is_empty()
            {
                let screen = node.bounds.translated(total);
                Some(match clip {
                    Some(clip) => clip.intersect(screen),
                    None => screen,
                })
            } else {
                clip
            };
            let children: Vec<NodeId> = node.children.iter().copied().collect();
            for child in children {
                stack.push((child, total, child_clip));
            }
        }
    }
    pub fn drain_dirty(&mut self) -> Vec<NodeId> {
        std::mem::take(&mut self.dirty_queue)
    }

    pub fn clear_all_dirty(&mut self) -> Result<(), PhaseError> {
        if self.phase == FramePhase::PaintReadOnly {
            return Err(PhaseError::MutationDuringPaint);
        }
        if self.unknown_dirty {
            // Direct mutable access can bypass the queues before commit.
            for (_, node) in self.nodes.iter_mut() {
                node.dirty.clear();
            }
        } else {
            for id in self.dirty_commit_queue.iter().copied() {
                if let Some(node) = self.nodes.get_mut(id) {
                    node.dirty.clear();
                }
            }
        }
        self.dirty_queue.clear();
        self.dirty_commit_queue.clear();
        self.dirty_nodes = 0;
        self.unknown_dirty = false;
        Ok(())
    }
}
