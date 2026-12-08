//! Backend-agnostic, bump-allocated PaintIR, physical-pixel snapping, and `Renderer` trait.

pub mod access;

use bumpalo::Bump;
use serde::{Deserialize, Serialize};
use zelo_core::{
    Arena, BoxShadow, Color, FontWeight, IconKind, NodeId, Overflow, Point, Rect, Size, TextAlign,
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
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DirtyRegions {
    rects: Vec<Rect>,
}

impl DirtyRegions {
    #[must_use]
    pub fn new() -> Self {
        Self { rects: Vec::new() }
    }

    pub fn push(&mut self, rect: Rect) {
        if !rect.is_empty() {
            self.rects.push(rect);
        }
    }

    pub fn clear(&mut self) {
        self.rects.clear();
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
    pub fn coalesce(&mut self) {
        let mut merged: Vec<Rect> = Vec::with_capacity(self.rects.len());
        for rect in self.rects.drain(..) {
            let mut current = rect;
            let mut index = 0;
            while index < merged.len() {
                if merged
                    .get(index)
                    .is_some_and(|other| other.intersects(current))
                    && let Some(other) = merged.get(index).copied()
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

/// Declarative description of one text run emitted into a [`PaintList`].
///
/// Alignment and vertical centering are recorded here and resolved by the
/// renderer, keeping layout in logical pixels and paint free of measurement.
#[derive(Debug, Clone, Copy)]
pub struct TextRunSpec<'a> {
    pub origin: Point,
    pub text: &'a str,
    pub font_size: f32,
    pub weight: FontWeight,
    pub color: Color,
    /// Content box the text is laid out inside (logical pixels).
    pub frame: Size,
    /// Breaks lines at `frame.width` instead of overflowing it.
    pub wrap: bool,
    pub align: TextAlign,
    pub center_vertical: bool,
    pub selection: Option<(usize, usize)>,
}

impl<'a> TextRunSpec<'a> {
    #[must_use]
    pub const fn new(origin: Point, text: &'a str, font_size: f32, color: Color) -> Self {
        Self {
            origin,
            text,
            font_size,
            weight: FontWeight::Regular,
            color,
            frame: Size::ZERO,
            wrap: false,
            align: TextAlign::Start,
            center_vertical: false,
            selection: None,
        }
    }

    #[must_use]
    pub const fn frame(mut self, frame: Size) -> Self {
        self.frame = frame;
        self
    }

    #[must_use]
    pub const fn weight(mut self, weight: FontWeight) -> Self {
        self.weight = weight;
        self
    }

    #[must_use]
    pub const fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    #[must_use]
    pub const fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    #[must_use]
    pub const fn center_vertical(mut self, center_vertical: bool) -> Self {
        self.center_vertical = center_vertical;
        self
    }

    #[must_use]
    pub fn selection(mut self, selection: Option<(usize, usize)>) -> Self {
        self.selection = selection;
        self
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
    let Some(node) = arena.get(root) else {
        return;
    };
    if !node.visible {
        return;
    }

    // A node repaints when it is dirty or when layout moved/resized it under a
    // changed parent, so shifted children are never left stale on screen.
    if !node.dirty.is_empty() || node.prev_bounds != node.bounds {
        let mut region = node.prev_bounds.union(node.bounds);
        if !region.is_empty()
            && let Some(shadow) = node.shadow
        {
            // Elevation paints outside the surface, so its reach repaints too.
            let reach = shadow.blur.max(0.0)
                + shadow.spread.abs()
                + shadow.offset_x.abs()
                + shadow.offset_y.abs();
            region = region.inflate(reach);
        }
        dirty.push(region);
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

    for &child in &node.children {
        emit_arena(arena, child, paint, dirty);
    }

    if clipped {
        paint.pop_clip();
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
mod tests {
    use super::*;

    #[test]
    fn physical_pixel_snapping_aligns_fractional_dpr() {
        let logical = Rect::new(10.3, 20.4, 100.2, 50.1);
        let snapped = snap_rect_to_physical(logical, 1.5);
        assert!(((snapped.x * 1.5) - (snapped.x * 1.5).round()).abs() < 1e-4);
        assert!(((snapped.right() * 1.5) - (snapped.right() * 1.5).round()).abs() < 1e-4);
    }

    #[test]
    fn elevation_extends_dirty_regions_past_its_surface() -> Result<(), zelo_core::PhaseError> {
        use zelo_core::{BoxShadow, FramePhase, LayoutStyle, Node, compute_layout};

        let mut arena = Arena::new();
        let root = arena.insert(Node {
            layout: LayoutStyle {
                width: Some(200.0),
                height: Some(120.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        let card = arena.insert(Node {
            layout: LayoutStyle {
                width: Some(100.0),
                height: Some(60.0),
                ..LayoutStyle::default()
            },
            shadow: Some(BoxShadow::new(0.0, 4.0, 10.0, 0.0, Color::BLACK)),
            ..Node::default()
        })?;
        arena.append_child(root, card)?;

        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(200.0, 120.0))?;
        arena.transition_phase(FramePhase::PaintReadOnly)?;

        let mut paint = PaintArena::new();
        let mut list = paint.begin_frame(1.0);
        let dirty = emit_arena_regions(&arena, root, &mut list);
        let region = dirty.bounding_rect();
        assert!(
            region.height >= 60.0 + 4.0 + 10.0,
            "the shadow band repaints: {region:?}"
        );
        assert!(
            list.commands()
                .iter()
                .any(|command| matches!(command, PaintCommand::BoxShadow { .. })),
            "the shadow itself is painted"
        );
        Ok(())
    }

    #[test]
    fn bump_arena_reuses_memory_across_frames() {
        let mut arena = PaintArena::new();
        {
            let mut list = arena.begin_frame(2.0);
            list.push_rounded_rect(
                Rect::new(0.0, 0.0, 100.0, 40.0),
                8.0,
                Color::WHITE,
                1.0,
                Color::BLACK,
            );
            list.push_text_run(
                TextRunSpec::new(Point::new(10.0, 12.0), "Zelo", 16.0, Color::BLACK)
                    .frame(Size::new(80.0, 20.0))
                    .wrap(true),
            );
            assert_eq!(list.commands().len(), 2);
        }
        {
            let list = arena.begin_frame(2.0);
            assert!(list.commands().is_empty());
        }
    }
}
