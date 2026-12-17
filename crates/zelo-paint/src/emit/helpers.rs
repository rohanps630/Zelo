//! Focus-ring/shadow reach and dirty-region helpers for emission
//! (pure-move extraction from `emit.rs` for the LOC ratchet).

use zelo_core::{BoxShadow, Color, Node, Rect};

use crate::DirtyRegions;

/// The node's outer focus ring, if declared: `(reach, width, color)` where
/// `reach` is how far past the bounds the ring paints (gap + width). The
/// gap defaults to 1px (matching `Theme::focus_gap`) so widgets that
/// only set width+colour still get the standard clear space (Phase 3
/// focus system, `docs/INTERACTION.md`; tightened from 2px in the
/// visual polish pass — a 2px moat read as a doubled sticker outline).
pub(super) fn focus_ring_of(node: &Node) -> Option<(f32, f32, Color)> {
    let styles = node.interaction_styles.as_deref()?;
    let width = styles.focus_ring_width?;
    let color = styles.focus_ring_color?;
    if width <= 0.0 || color.a == 0 || !width.is_finite() {
        return None;
    }
    let gap = styles.focus_ring_gap.unwrap_or(1.0);
    let gap = if gap.is_finite() && gap >= 0.0 {
        gap
    } else {
        1.0
    };
    Some((gap + width, width, color))
}

/// How far a shadow paints past each surface edge, in logical pixels.
/// The shadow box sits at `rect + offset` spread by `spread` and blurred by
/// `blur`, so reach is asymmetric: it extends further on the offset side.
fn shadow_reach(shadow: BoxShadow) -> (f32, f32, f32, f32) {
    let base = shadow.blur.max(0.0) + shadow.spread;
    (
        (base - shadow.offset_x).max(0.0),
        (base - shadow.offset_y).max(0.0),
        (base + shadow.offset_x).max(0.0),
        (base + shadow.offset_y).max(0.0),
    )
}

/// Records the pixels `bounds` used to occupy, including elevation, the
/// outer focus ring's reach, and clip. The ring reach is included whether
/// or not the ring paints this frame, so the frame that *loses* focus
/// still repaints (and erases) the ring's previous pixels.
pub(super) fn dirty_bounds(
    bounds: Rect,
    shadow: Option<BoxShadow>,
    ring_reach: f32,
    clip: Option<Rect>,
    dirty: &mut DirtyRegions,
) {
    if bounds.is_empty() {
        return;
    }
    let mut region = bounds;
    if ring_reach > 0.0 {
        region = Rect::new(
            region.x - ring_reach,
            region.y - ring_reach,
            region.width + ring_reach * 2.0,
            region.height + ring_reach * 2.0,
        );
    }
    // Elevation paints outside the surface, so its reach repaints too.
    if let Some(shadow) = shadow {
        let (left, top, right, bottom) = shadow_reach(shadow);
        region = Rect::new(
            region.x - left,
            region.y - top,
            region.width + left + right,
            region.height + top + bottom,
        );
    }
    // Pixels outside an ancestor's clip were never on screen, so the region
    // never has to reach past it.
    if let Some(clip) = clip {
        region = region.intersect(clip);
    }
    dirty.push(region);
}
