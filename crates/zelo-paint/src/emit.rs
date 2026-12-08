//! Post-layout arena walk: dirty-region recording and `PaintIR` emission.

use zelo_core::{Arena, BoxShadow, Color, DirtyFlags, NodeId, Overflow, Point, Rect, Size};

use super::{DirtyRegions, PaintList, TextRunSpec};

/// Walks the post-layout `Arena` read-only, recording dirty regions and emitting `PaintIR`.
pub fn emit_arena(
    arena: &Arena,
    root: NodeId,
    paint: &mut PaintList<'_>,
    dirty: &mut DirtyRegions,
) {
    emit_node(arena, root, paint, dirty, None, Point::ZERO);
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

/// Records the pixels `bounds` used to occupy, including elevation and clip.
fn dirty_bounds(
    bounds: Rect,
    shadow: Option<BoxShadow>,
    clip: Option<Rect>,
    dirty: &mut DirtyRegions,
) {
    if bounds.is_empty() {
        return;
    }
    let mut region = bounds;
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

/// Emits one node and its subtree, with the screen-space ancestor clip and the
/// accumulated ancestor transform that bound its pixels.
fn emit_node(
    arena: &Arena,
    id: NodeId,
    paint: &mut PaintList<'_>,
    dirty: &mut DirtyRegions,
    clip: Option<Rect>,
    accum: Point,
) {
    let Some(node) = arena.get(id) else {
        return;
    };
    if !node.visible {
        // The node emits no paint now, but the pixels it painted in the last
        // frame are still on screen. A hidden node under a `LAYOUT`-only
        // ancestor would otherwise return without dirtying them, leaving a
        // ghost where the node used to be.
        dirty_bounds(
            node.prev_bounds.translated(accum + node.prev_offset),
            node.shadow,
            clip,
            dirty,
        );
        return;
    }

    // A node repaints when its own pixels changed (`PAINT`, `TRANSFORM`) or when
    // layout moved it. A `LAYOUT`-only flag is the ancestor bubble of a child's
    // reflow: the ancestor's pixels did not change, and every descendant that
    // moved records its own region, so repainting the whole ancestor here would
    // turn a one-row scroll into a full-window repaint.
    let total = accum + node.offset;
    let opacity = node.opacity.clamp(0.0, 1.0);
    let transformed = node.offset != Point::ZERO || opacity != 1.0;
    let visual =
        node.dirty.contains(DirtyFlags::PAINT) || node.dirty.contains(DirtyFlags::TRANSFORM);
    if visual || node.prev_bounds != node.bounds || node.prev_offset != node.offset {
        // Both the previous and the current screen positions repaint: a moved
        // transform leaves its old pixels behind exactly like a layout move.
        let region = node
            .prev_bounds
            .translated(accum + node.prev_offset)
            .union(node.bounds.translated(total));
        dirty_bounds(region, node.shadow, clip, dirty);
    }

    // Transform-only motion: the subtree paints in local coordinates inside a
    // pushed transform, so the renderer moves it without any layout having run.
    if transformed {
        paint.push_transform(node.offset, opacity);
    }

    // Elevation paints behind the surface and outside its own clip, so a
    // clipped card still casts its shadow onto the canvas below it.
    if !node.bounds.is_empty()
        && let Some(shadow) = node.shadow
    {
        paint.push_box_shadow(node.bounds, node.radius, shadow);
    }

    // Scrolling and hidden containers clip their content to their own bounds.
    let clipped = !node.bounds.is_empty()
        && matches!(
            node.layout.overflow,
            Overflow::Hidden | Overflow::Clip | Overflow::Scroll
        );
    if clipped {
        paint.push_clip(node.bounds, node.radius);
    }

    let has_fill = node.bg_color.is_some_and(|c| c.a > 0);
    let has_border = node.border_width > 0.0 && node.border_color.a > 0;
    let gradient = node.gradient.as_ref().filter(|g| g.is_visible());
    if !node.bounds.is_empty() {
        if let Some(gradient) = gradient {
            paint.push_linear_gradient(node.bounds, node.radius, gradient);
            if has_border {
                paint.push_rounded_rect(
                    node.bounds,
                    node.radius,
                    Color::TRANSPARENT,
                    node.border_width,
                    node.border_color,
                );
            }
        } else if has_fill || has_border {
            paint.push_rounded_rect(
                node.bounds,
                node.radius,
                node.bg_color.unwrap_or(Color::TRANSPARENT),
                node.border_width,
                node.border_color,
            );
        }
    }

    if !node.bounds.is_empty()
        && let Some(path) = node.path
    {
        paint.push_path(Point::new(node.bounds.x, node.bounds.y), path);
    }

    if !node.bounds.is_empty()
        && let Some(image) = node.image
    {
        paint.push_image(node.bounds, node.radius, image, node.image_fit);
    }

    if !node.bounds.is_empty()
        && let Some(kind) = node.icon
    {
        let color = node.fg_color.unwrap_or(Color::WHITE);
        paint.push_icon(node.bounds, kind, color);
    }

    if let Some(ref text) = node.text {
        let color = node.fg_color.unwrap_or(Color::WHITE);
        let padding = node.layout.padding;
        let origin = Point::new(node.bounds.x + padding.left, node.bounds.y + padding.top);
        let inner_w = (node.bounds.width - padding.horizontal()).max(0.0);
        let inner_h = (node.bounds.height - padding.vertical()).max(0.0);
        paint.push_text_run(
            TextRunSpec::new(origin, text, node.font_size, color)
                .weight(node.font_weight)
                .frame(Size::new(inner_w, inner_h))
                .wrap(node.wrap)
                .align(node.text_align)
                .center_vertical(node.center_vertical)
                .selection(node.selection)
                .spans(&node.text_spans),
        );
    }

    let child_clip = if clipped {
        // `clip` is screen-space; this node's own clip joins it translated by
        // the accumulated transform, matching the pushed clip command.
        let screen_bounds = node.bounds.translated(total);
        Some(match clip {
            Some(clip) => clip.intersect(screen_bounds),
            None => screen_bounds,
        })
    } else {
        clip
    };
    for &child in &node.children {
        emit_node(arena, child, paint, dirty, child_clip, total);
    }

    if clipped {
        paint.pop_clip();
    }
    if transformed {
        paint.pop_transform();
    }
}

/// Emits `PaintIR` and returns the coalesced dirty regions for this frame.
#[must_use]
pub fn emit_arena_regions(arena: &Arena, root: NodeId, paint: &mut PaintList<'_>) -> DirtyRegions {
    let mut dirty = DirtyRegions::new();
    emit_arena(arena, root, paint, &mut dirty);
    dirty.coalesce();
    dirty
}
