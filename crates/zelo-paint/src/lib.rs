//! Backend-agnostic, bump-allocated PaintIR, physical-pixel snapping, and `Renderer` trait.

use bumpalo::Bump;
use serde::{Deserialize, Serialize};
use zelo_core::{Arena, Color, NodeId, Point, Rect};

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
    TextRun {
        origin: Point,
        text: &'a str,
        color: Color,
        scale: f32,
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

    pub fn push_text_run(&mut self, origin: Point, text: &str, color: Color, scale: f32) {
        let bumped_text = self.bump.alloc_str(text);
        self.commands.push(PaintCommand::TextRun {
            origin,
            text: bumped_text,
            color,
            scale: scale.max(1.0),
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

    if !node.dirty.is_empty() {
        dirty.push(node.prev_bounds.union(node.bounds));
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

    if let Some(ref text) = node.text {
        let color = node.fg_color.unwrap_or(Color::WHITE);
        let origin = Point::new(
            node.bounds.x + node.layout.padding.left,
            node.bounds.y + node.layout.padding.top,
        );
        paint.push_text_run(origin, text, color, 2.0);
    }

    for &child in &node.children {
        emit_arena(arena, child, paint, dirty);
    }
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
            list.push_text_run(Point::new(10.0, 12.0), "Zelo", Color::BLACK, 2.0);
            assert_eq!(list.commands().len(), 2);
        }
        {
            let list = arena.begin_frame(2.0);
            assert!(list.commands().is_empty());
        }
    }
}
