//! Detached-subtree dirty tracking: pixels a removed subtree painted
//! outside its parent's bounds would otherwise ghost on screen (T6b).

use super::*;

fn clips_content(node: &Node) -> bool {
    matches!(
        node.layout.overflow,
        crate::layout::Overflow::Hidden
            | crate::layout::Overflow::Clip
            | crate::layout::Overflow::Scroll
    )
}

fn prev_clips_content(node: &Node) -> bool {
    matches!(
        node.prev_overflow,
        crate::layout::Overflow::Hidden
            | crate::layout::Overflow::Clip
            | crate::layout::Overflow::Scroll
    )
}

/// Intersects `clip` with `bounds` translated by `offset`.
fn clip_with(clip: Option<Rect>, bounds: Rect, offset: Point) -> Option<Rect> {
    let screen = bounds.translated(offset);
    Some(match clip {
        Some(clip) => clip.intersect(screen),
        None => screen,
    })
}

impl Arena {
    /// Drains screen-space rects painted by subtrees removed since the
    /// last drain. The runtime merges them into the next frame's dirty
    /// regions so the repaint clears exactly those pixels.
    pub fn take_detached_dirty(&mut self) -> Vec<Rect> {
        std::mem::take(&mut self.detached_dirty)
    }

    /// Records the painted rects of the subtree at `root` (bounds union
    /// previous bounds, shadow reach, ancestor-clipped) before removal.
    ///
    /// F08: previous-frame pixels use the committed ancestor offsets,
    /// bounds and overflow clips; current-frame pixels use the live ones.
    /// When a parent moves and an overflowing shadowed child disappears in
    /// the same rebuild, both old and new locations are dirtied.
    pub fn record_detached_dirty(&mut self, root: NodeId) {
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
        let mut prev_offset = Point::ZERO;
        let mut prev_clip: Option<Rect> = None;
        let mut cur_offset = Point::ZERO;
        let mut cur_clip: Option<Rect> = None;
        for &id in chain.iter().rev() {
            let Some(node) = self.nodes.get(id) else {
                continue;
            };
            prev_offset = prev_offset + node.prev_offset;
            cur_offset = cur_offset + node.offset;
            if prev_clips_content(node) && !node.prev_bounds.is_empty() {
                prev_clip = clip_with(prev_clip, node.prev_bounds, prev_offset);
            }
            if clips_content(node) && !node.bounds.is_empty() {
                cur_clip = clip_with(cur_clip, node.bounds, cur_offset);
            }
        }

        let mut stack = vec![(root, prev_offset, prev_clip, cur_offset, cur_clip)];
        while let Some((id, prev_accum, prev_clip, cur_accum, cur_clip)) = stack.pop() {
            let Some(node) = self.nodes.get(id) else {
                continue;
            };
            let prev_total = prev_accum + node.prev_offset;
            let cur_total = cur_accum + node.offset;
            // Pixels painted last frame at the historical transform.
            for (base, total, clip) in [
                (node.prev_bounds, prev_total, prev_clip),
                (node.bounds, cur_total, cur_clip),
            ] {
                if base.is_empty() {
                    continue;
                }
                let mut region = base.translated(total);
                // Every outer layer — current and previously committed —
                // reaches past the node's bounds (P1-02).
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
            let child_prev_clip = if prev_clips_content(node) && !node.prev_bounds.is_empty() {
                clip_with(prev_clip, node.prev_bounds, prev_total)
            } else {
                prev_clip
            };
            let child_cur_clip = if clips_content(node) && !node.bounds.is_empty() {
                clip_with(cur_clip, node.bounds, cur_total)
            } else {
                cur_clip
            };
            let children: Vec<NodeId> = node.children.iter().copied().collect();
            for child in children {
                stack.push((
                    child,
                    prev_total,
                    child_prev_clip,
                    cur_total,
                    child_cur_clip,
                ));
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
