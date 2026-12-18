//! Hidden-subtree dirty tracking (pure-move extraction from
//! `emit.rs` for the LOC ratchet): hiding a node must repaint the
//! pixels its whole subtree painted last frame, not just its own.

use zelo_core::{Arena, NodeId, Overflow, Point, Rect};

use super::helpers::{dirty_bounds, prev_focus_ring_reach, prev_outer_shadows};
use crate::DirtyRegions;

/// Records the previous-frame pixels of the invisible subtree at
/// `root`: each node's `prev_bounds` translated by the accumulated
/// previous offsets (`accum_above` plus every ancestor's
/// `prev_offset` down to the node), expanded by its shadow and focus
/// ring reach and bounded by the previous ancestor clip, refined by
/// clipping descendants' previous bounds along the way.
///
/// After paint commits, a hidden node's `prev_bounds` is its
/// post-hide (empty) bounds, so later frames dirty nothing here.
pub(super) fn dirty_hidden_subtree(
    arena: &Arena,
    root: NodeId,
    accum_above: Point,
    clip_above: Option<Rect>,
    dirty: &mut DirtyRegions,
) {
    let mut stack = vec![(root, accum_above, clip_above)];
    while let Some((id, accum, clip)) = stack.pop() {
        let Some(node) = arena.get(id) else {
            continue;
        };
        let total = accum + node.prev_offset;
        dirty_bounds(
            node.prev_bounds.translated(total),
            prev_outer_shadows(node),
            // F09: a removed or shrunk focus ring erases its previous extent.
            prev_focus_ring_reach(node),
            clip,
            dirty,
        );
        // F09: previous-frame pixels were clipped by the previous overflow.
        let child_clip = if matches!(
            node.prev_overflow,
            Overflow::Hidden | Overflow::Clip | Overflow::Scroll
        ) && !node.prev_bounds.is_empty()
        {
            let screen = node.prev_bounds.translated(total);
            Some(match clip {
                Some(clip) => clip.intersect(screen),
                None => screen,
            })
        } else {
            clip
        };
        for &child in node.children.iter().rev() {
            stack.push((child, total, child_clip));
        }
    }
}
