//! Elevation, inset highlight, and per-side border emission
//! (pure-move extraction from `emit.rs` for the LOC ratchet).

use crate::PaintList;
use zelo_core::{Color, Node, Rect};

/// Outer shadow layers paint behind the surface and outside its clip.
pub(super) fn push_outer_shadows(paint: &mut PaintList<'_>, node: &Node) {
    for shadow in [node.shadow, node.shadow_secondary]
        .into_iter()
        .flatten()
        .filter(|shadow| !shadow.inset)
    {
        paint.push_box_shadow(node.bounds, node.radius, shadow);
    }
}

/// Inset layers paint after the fill, clipped to the node's rounded box.
pub(super) fn push_inset_shadows(paint: &mut PaintList<'_>, node: &Node) {
    for shadow in [node.shadow, node.shadow_secondary]
        .into_iter()
        .flatten()
        .filter(|shadow| shadow.inset)
    {
        paint.push_box_shadow(node.bounds, node.radius, shadow);
    }
}

/// Thin filled edge rects for explicitly per-sided borders. Both backends
/// consume the same `RoundedRect` command, so no shader variant is needed.
/// A temporary rounded clip keeps square edge rects from filling the corners.
pub(super) fn push_border_sides(paint: &mut PaintList<'_>, node: &Node, color: Color) {
    let Some(sides) = node.border_sides else {
        return;
    };
    if color.a == 0 || node.bounds.is_empty() {
        return;
    }
    let r = node.bounds;
    paint.push_clip(r, node.radius);
    if sides.top > 0.0 {
        paint.push_rounded_rect(
            Rect::new(r.x, r.y, r.width, sides.top),
            0.0,
            color,
            0.0,
            Color::TRANSPARENT,
        );
    }
    if sides.bottom > 0.0 {
        paint.push_rounded_rect(
            Rect::new(r.x, r.bottom() - sides.bottom, r.width, sides.bottom),
            0.0,
            color,
            0.0,
            Color::TRANSPARENT,
        );
    }
    if sides.left > 0.0 {
        paint.push_rounded_rect(
            Rect::new(r.x, r.y, sides.left, r.height),
            0.0,
            color,
            0.0,
            Color::TRANSPARENT,
        );
    }
    if sides.right > 0.0 {
        paint.push_rounded_rect(
            Rect::new(r.right() - sides.right, r.y, sides.right, r.height),
            0.0,
            color,
            0.0,
            Color::TRANSPARENT,
        );
    }
    paint.pop_clip();
}
