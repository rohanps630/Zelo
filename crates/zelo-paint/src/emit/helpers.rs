//! Focus-ring/shadow reach and dirty-region helpers for emission
//! (pure-move extraction from `emit.rs` for the LOC ratchet).

use zelo_core::{BoxShadow, Color, InteractionStyles, Node, Rect};

use crate::DirtyRegions;

/// The node's outer focus ring, if declared: `(reach, width, color)` where
/// `reach` is how far past the bounds the ring paints (gap + width). The
/// gap defaults to 1px (matching `Theme::focus_gap`) so widgets that
/// only set width+colour still get the standard clear space (Phase 3
/// focus system, `docs/INTERACTION.md`; tightened from 2px in the
/// visual polish pass — a 2px moat read as a doubled sticker outline).
pub(super) fn focus_ring_of(node: &Node) -> Option<(f32, f32, Color)> {
    focus_ring_of_styles(node.interaction_styles.as_deref())
}

/// The focus ring a node painted in the last committed frame (F09), so a
/// removed or shrunk ring still erases its previous outer extent.
pub(super) fn prev_focus_ring_reach(node: &Node) -> f32 {
    focus_ring_of_styles(node.prev_interaction_styles.as_deref()).map_or(0.0, |(reach, _, _)| reach)
}

/// Computes an outer focus ring from declarative interaction styles, if
/// declared and visible.
pub(super) fn focus_ring_of_styles(
    styles: Option<&InteractionStyles>,
) -> Option<(f32, f32, Color)> {
    let styles = styles?;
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

/// Radius of the outer focus ring. A pill (`radius >= min(w, h) * 0.5`)
/// grows by the reach on both axes so the ring stays a true capsule instead
/// of acquiring square corners where a plain `radius + reach` would exceed
/// the now-larger half-height.
#[must_use]
pub(super) fn focus_ring_radius(radius: f32, bounds: Rect, reach: f32) -> f32 {
    let short_side = bounds.width.min(bounds.height);
    if radius >= short_side * 0.5 {
        (short_side + reach * 2.0) * 0.5
    } else {
        radius + reach
    }
}

/// The outer shadow layers a node paints this frame (primary and second;
/// inset layers stay inside the surface's own bounds and add no reach).
pub(super) fn outer_shadows(
    shadow: Option<BoxShadow>,
    shadow_secondary: Option<BoxShadow>,
) -> [Option<BoxShadow>; 2] {
    [
        shadow.filter(|layer| !layer.inset),
        shadow_secondary.filter(|layer| !layer.inset),
    ]
}

/// The outer shadow layers the last successful frame committed (P1-02):
/// the bounds of a removed, shrunk, or re-offset shadow are what painted,
/// not the current declaration.
pub(super) fn prev_outer_shadows(node: &Node) -> [Option<BoxShadow>; 2] {
    outer_shadows(node.prev_shadow, node.prev_shadow_secondary)
}

/// Records the pixels `bounds` used to occupy, including every outer
/// shadow layer, the outer focus ring's reach, and clip. The ring reach
/// and each shadow layer are included whether or not they paint this
/// frame, so the frame that *loses* focus, a shadow, or a secondary
/// layer still repaints (and erases) the pixels it used to cover.
pub(super) fn dirty_bounds(
    bounds: Rect,
    shadows: [Option<BoxShadow>; 2],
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
    // Elevation paints outside the surface, so its reach repaints too —
    // every outer layer (primary and secondary), never only the first.
    for shadow in shadows.into_iter().flatten() {
        let (left, top, right, bottom) = shadow.reach();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_shadow_reach_matches_core_geometry() {
        // D02: emission uses the core reach calculation directly.
        let shadow = BoxShadow::new(4.0, -2.0, 6.0, 1.0, Color::BLACK);
        assert_eq!(shadow.reach(), (3.0, 9.0, 11.0, 5.0));
    }

    #[test]
    fn a_focused_pill_ring_stays_a_capsule() {
        let bounds = Rect::new(0.0, 0.0, 120.0, 32.0);
        let reach = 3.0;
        let radius = focus_ring_radius(999.0, bounds, reach);
        assert_eq!(radius, 19.0, "ring radius is half the grown short side");
        assert!(
            radius <= (bounds.height + reach * 2.0) * 0.5,
            "no square corners"
        );
        assert_eq!(
            focus_ring_radius(6.0, bounds, reach),
            9.0,
            "ordinary rounded rects still grow by reach"
        );
    }
}
