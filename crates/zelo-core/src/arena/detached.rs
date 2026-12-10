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

    /// Drains path ids released by subtree removals since the last drain
    /// (T37c); the runtime forwards them to the renderer's path store.
    pub fn take_detached_paths(&mut self) -> Vec<crate::path::PathId> {
        std::mem::take(&mut self.detached_paths)
    }

    /// Records the painted rects of the subtree at `root` (bounds union
    /// previous bounds, shadow reach, ancestor-clipped) before removal.
    pub fn record_detached_dirty(&mut self, root: NodeId) {
        // Ancestor screen-space offset and clip, accumulated upward.
        let mut base_offset = Point::ZERO;
        let mut base_clip: Option<Rect> = None;
        let mut cursor = self.nodes.get(root).and_then(|node| node.parent);
        let mut steps = 0usize;
        while let Some(id) = cursor {
            steps += 1;
            if steps > self.nodes.len() + 1 {
                break;
            }
            let Some(node) = self.nodes.get(id) else {
                break;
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
            cursor = node.parent;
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
                let region = match node.shadow {
                    Some(shadow) => {
                        let base = shadow.blur.max(0.0) + shadow.spread;
                        let left = (base - shadow.offset_x).max(0.0);
                        let top = (base - shadow.offset_y).max(0.0);
                        let right = (base + shadow.offset_x).max(0.0);
                        let bottom = (base + shadow.offset_y).max(0.0);
                        Rect::new(
                            region.x - left,
                            region.y - top,
                            region.width + left + right,
                            region.height + top + bottom,
                        )
                    }
                    None => region,
                };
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
        for (_, node) in self.nodes.iter_mut() {
            node.dirty.clear();
        }
        self.dirty_queue.clear();
        Ok(())
    }
}
