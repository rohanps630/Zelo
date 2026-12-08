//! Backend-agnostic, bump-allocated PaintIR, physical-pixel snapping, and `Renderer` trait.

pub mod access;
mod text_run;

pub use text_run::TextRunSpec;

use bumpalo::Bump;
use serde::{Deserialize, Serialize};
use zelo_core::{
    Arena, BoxShadow, Color, DirtyFlags, FontWeight, IconKind, ImageFit, ImageId, NodeId, Overflow,
    Point, Rect, Size, TextAlign,
};

/// GPU-ready flat paint command emitted during the read-only paint phase.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PaintCommand<'a> {
    RoundedRect {
        rect: Rect,
        radius: f32,
        fill: Color,
        border_width: f32,
        border_color: Color,
    },
    /// Analytic drop shadow painted behind a surface (never a blur pass).
    BoxShadow {
        rect: Rect,
        radius: f32,
        shadow: BoxShadow,
    },
    TextRun {
        origin: Point,
        text: &'a str,
        font_size: f32,
        weight: FontWeight,
        color: Color,
        /// Content-box size used for wrapping, alignment, and vertical centering.
        frame: Size,
        wrap: bool,
        align: TextAlign,
        center_vertical: bool,
        /// Selected byte range of `text`, highlighted behind the glyphs.
        selection: Option<(usize, usize)>,
    },
    PushClip {
        rect: Rect,
        radius: f32,
    },
    PopClip,
    PushTransform {
        offset: Point,
        opacity: f32,
    },
    PopTransform,
    Icon {
        rect: Rect,
        kind: IconKind,
        color: Color,
    },
    /// RGBA8 texture blitted inside `rect`, clipped to `radius` and active clips.
    Image {
        rect: Rect,
        radius: f32,
        image: ImageId,
        fit: ImageFit,
    },
    ExternalSurface {
        rect: Rect,
        surface_id: u64,
    },
}

/// Snaps a logical rect's two edges to the physical pixel grid without mutating layout.
#[must_use]
pub fn snap_rect_to_physical(rect: Rect, scale_factor: f32) -> Rect {
    let dpr = scale_factor.max(1.0);
    let x0 = (rect.x * dpr).round() / dpr;
    let y0 = (rect.y * dpr).round() / dpr;
    let x1 = (rect.right() * dpr).round() / dpr;
    let y1 = (rect.bottom() * dpr).round() / dpr;
    Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

/// Dirty bounding regions tracked per frame to skip idle/unchanged pixels.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DirtyRegions {
    rects: Vec<Rect>,
    /// Reusable merge buffer, so coalescing never allocates during a frame.
    #[serde(skip)]
    scratch: Vec<Rect>,
}

impl PartialEq for DirtyRegions {
    fn eq(&self, other: &Self) -> bool {
        self.rects == other.rects
    }
}

impl DirtyRegions {
    #[must_use]
    pub fn new() -> Self {
        Self {
            rects: Vec::new(),
            scratch: Vec::new(),
        }
    }

    pub fn push(&mut self, rect: Rect) {
        if !rect.is_empty() {
            self.rects.push(rect);
        }
    }

    pub fn clear(&mut self) {
        self.rects.clear();
    }

    /// Capacity of the tracked rect buffer (a reallocation shows up here).
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.rects.capacity()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rects.is_empty()
    }

    /// Number of tracked dirty rects after coalescing.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rects.len()
    }

    /// Merges overlapping and touching rects so a frame repaints as few regions as possible.
    ///
    /// The merge runs into a reusable scratch buffer, so a dirty frame allocates
    /// nothing at all instead of building a second vector every time.
    pub fn coalesce(&mut self) {
        if self.rects.len() <= 1 {
            return;
        }
        let mut merged = std::mem::take(&mut self.scratch);
        merged.clear();
        for rect in self.rects.drain(..) {
            let mut current = rect;
            let mut index = 0;
            while index < merged.len() {
                if let Some(other) = merged.get(index).copied()
                    && other.intersects(current)
                {
                    current = other.union(current);
                    let _ = merged.swap_remove(index);
                    index = 0;
                    continue;
                }
                index += 1;
            }
            merged.push(current);
        }
        // Hand the merged regions back and keep the drained buffer as next
        // frame's scratch, so the two vectors alternate without allocating.
        self.scratch = std::mem::take(&mut self.rects);
        self.rects = merged;
    }

    #[must_use]
    pub fn as_slice(&self) -> &[Rect] {
        &self.rects
    }

    #[must_use]
    pub fn bounding_rect(&self) -> Rect {
        self.rects.iter().copied().fold(Rect::ZERO, Rect::union)
    }
}

/// Reusable per-frame bump arena backing zero-allocation steady-state `PaintIR` emission.
#[derive(Debug, Default)]
pub struct PaintArena {
    bump: Bump,
}

impl PaintArena {
    #[must_use]
    pub fn new() -> Self {
        Self {
            bump: Bump::with_capacity(16 * 1024),
        }
    }

    /// Resets the arena in O(1) without freeing the underlying chunk.
    pub fn reset(&mut self) {
        self.bump.reset();
    }

    #[must_use]
    pub fn begin_frame(&mut self, scale_factor: f32) -> PaintList<'_> {
        self.bump.reset();
        PaintList {
            bump: &self.bump,
            commands: bumpalo::collections::Vec::new_in(&self.bump),
            scale_factor: scale_factor.max(1.0),
        }
    }
}

/// Flat command stream consumed identically by `zelo-cpu`, `zelo-harness`, and future `zelo-gpu`.
#[derive(Debug)]
pub struct PaintList<'a> {
    bump: &'a Bump,
    commands: bumpalo::collections::Vec<'a, PaintCommand<'a>>,
    scale_factor: f32,
}

impl<'a> PaintList<'a> {
    pub fn push_rounded_rect(
        &mut self,
        rect: Rect,
        radius: f32,
        fill: Color,
        border_width: f32,
        border_color: Color,
    ) {
        let snapped = snap_rect_to_physical(rect, self.scale_factor);
        self.commands.push(PaintCommand::RoundedRect {
            rect: snapped,
            radius,
            fill,
            border_width,
            border_color,
        });
    }

    /// Records a text run; `align` and `center_vertical` are resolved by the renderer
    /// against `max_width` and `frame_height` so layout stays free of paint concerns.
    pub fn push_text_run(&mut self, run: TextRunSpec<'_>) {
        let bumped_text = self.bump.alloc_str(run.text);
        self.commands.push(PaintCommand::TextRun {
            origin: run.origin,
            text: bumped_text,
            font_size: run.font_size.max(6.0),
            weight: run.weight,
            color: run.color,
            frame: Size::new(run.frame.width.max(0.0), run.frame.height.max(0.0)),
            wrap: run.wrap,
            align: run.align,
            center_vertical: run.center_vertical,
            selection: run.selection,
        });
    }

    /// Records a soft drop shadow; it paints behind the surface emitted after it.
    pub fn push_box_shadow(&mut self, rect: Rect, radius: f32, shadow: BoxShadow) {
        if !shadow.is_visible() {
            return;
        }
        let snapped = snap_rect_to_physical(rect, self.scale_factor);
        self.commands.push(PaintCommand::BoxShadow {
            rect: snapped,
            radius,
            shadow,
        });
    }

    pub fn push_clip(&mut self, rect: Rect, radius: f32) {
        let snapped = snap_rect_to_physical(rect, self.scale_factor);
        self.commands.push(PaintCommand::PushClip {
            rect: snapped,
            radius,
        });
    }

    pub fn pop_clip(&mut self) {
        self.commands.push(PaintCommand::PopClip);
    }

    pub fn push_transform(&mut self, offset: Point, opacity: f32) {
        self.commands.push(PaintCommand::PushTransform {
            offset,
            opacity: opacity.clamp(0.0, 1.0),
        });
    }

    pub fn pop_transform(&mut self) {
        self.commands.push(PaintCommand::PopTransform);
    }

    pub fn push_icon(&mut self, rect: Rect, kind: IconKind, color: Color) {
        let snapped = snap_rect_to_physical(rect, self.scale_factor);
        self.commands.push(PaintCommand::Icon {
            rect: snapped,
            kind,
            color,
        });
    }

    pub fn push_image(&mut self, rect: Rect, radius: f32, image: ImageId, fit: ImageFit) {
        let snapped = snap_rect_to_physical(rect, self.scale_factor);
        self.commands.push(PaintCommand::Image {
            rect: snapped,
            radius,
            image,
            fit,
        });
    }

    #[must_use]
    pub fn commands(&self) -> &[PaintCommand<'a>] {
        &self.commands
    }

    #[must_use]
    pub fn scale_factor(&self) -> f32 {
        self.scale_factor
    }
}

/// Walks the post-layout `Arena` read-only, recording dirty regions and emitting `PaintIR`.
pub fn emit_arena(
    arena: &Arena,
    root: NodeId,
    paint: &mut PaintList<'_>,
    dirty: &mut DirtyRegions,
) {
    emit_node(arena, root, paint, dirty, None, Point::ZERO);
}

/// How far a shadow paints past its surface in logical pixels.
fn shadow_reach(shadow: BoxShadow) -> f32 {
    shadow.blur.max(0.0) + shadow.spread.abs() + shadow.offset_x.abs() + shadow.offset_y.abs()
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
        region = region.inflate(shadow_reach(shadow));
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
    if !node.bounds.is_empty() && (has_fill || has_border) {
        paint.push_rounded_rect(
            node.bounds,
            node.radius,
            node.bg_color.unwrap_or(Color::TRANSPARENT),
            node.border_width,
            node.border_color,
        );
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
                .selection(node.selection),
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

/// Backend rendering trait implemented by `zelo-cpu` and optional future GPU backends.
pub trait Renderer {
    type Error;

    fn render(
        &mut self,
        paint: &PaintList<'_>,
        dirty: &DirtyRegions,
        clear_color: Color,
    ) -> Result<(), Self::Error>;
}

#[cfg(test)]
mod tests;
