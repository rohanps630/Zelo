//! Backend-agnostic, bump-allocated PaintIR, physical-pixel snapping, and `Renderer` trait.

// Public algorithm docs in `dirty` reference private helpers
// (`GridScratch`, `GRID_THRESHOLD`) by intra-doc link; the links
// resolve in source and are explanatory, not API surface. (Pre-
// existing at the Phase 9 head; found by the Phase 10 docs gate.)
#![allow(rustdoc::private_intra_doc_links)]

pub mod access;
mod dirty;
mod emit;
pub use emit::{
    emit_arena, emit_arena_regions, emit_arena_with_caret, emit_arena_with_interaction,
    emit_arena_with_transitions,
};
mod text_run;
pub mod transitions;

pub use text_run::TextRunSpec;
pub use transitions::TransitionCache;

use bumpalo::Bump;
use zelo_core::{
    BoxShadow, Color, FontStyle, FontWeight, GradientStop, IconKind, ImageFit, ImageId,
    LinearGradient, PathId, Point, Rect, Size, TextAlign, TextSpan,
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
    /// Straight multi-stop colour ramp swept across `rect` at `angle_degrees`.
    LinearGradient {
        rect: Rect,
        radius: f32,
        angle_degrees: f32,
        stops: &'a [GradientStop],
    },
    /// Uploaded vector path painted from `origin` (segments are local).
    Path {
        origin: Point,
        path: PathId,
    },
    TextRun {
        origin: Point,
        text: &'a str,
        font_size: f32,
        weight: FontWeight,
        family: zelo_core::FontFamily,
        font_style: FontStyle,
        /// Enables OpenType tabular figures for this run.
        tabular_nums: bool,
        color: Color,
        /// Content-box size used for wrapping, alignment, and vertical centering.
        frame: Size,
        wrap: bool,
        align: TextAlign,
        center_vertical: bool,
        /// Selected byte range of `text`, highlighted behind the glyphs.
        selection: Option<(usize, usize)>,
        /// Inline rich-text ranges overriding colour/weight/underline per span.
        spans: &'a [TextSpan],
        line_height: Option<f32>,
        letter_spacing: Option<f32>,
        text_overflow: Option<zelo_core::TextOverflow>,
        selection_color: Option<Color>,
        caret_color: Option<Color>,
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
    /// Reserved for a future external-surface seam: no producer emits this
    /// variant and no presenter consumes it yet (every backend arm-matches
    /// it as a no-op). Kept — rather than removed — so the variant's
    /// eventual addition is not a breaking change.
    #[doc(hidden)]
    ExternalSurface {
        rect: Rect,
        surface_id: u64,
    },
}

/// Outward-rounded physical-pixel damage for a logical region at `scale`:
/// `(x, y, width, height)` in physical pixels.
///
/// The origin floors and the far edge ceils — exactly the CPU
/// rasterizer's dirty-rect clip — so a fractional origin never drops its
/// final column or row from a partial upload (P1-07). One conversion
/// shared by every frontend that uploads per-region. Returns `None` for
/// an empty or non-finite rect; the origin clamps to zero and the extent
/// is at least one pixel.
#[must_use]
pub fn physical_damage_dims(bounds: Rect, scale: f32) -> Option<(i32, i32, u32, u32)> {
    let scale = if scale.is_finite() {
        scale.max(1.0)
    } else {
        1.0
    };
    if bounds.is_empty()
        || !bounds.x.is_finite()
        || !bounds.y.is_finite()
        || !bounds.width.is_finite()
        || !bounds.height.is_finite()
    {
        return None;
    }
    let x0 = (bounds.x * scale).floor() as i32;
    let y0 = (bounds.y * scale).floor() as i32;
    let x1 = (bounds.right() * scale).ceil() as i32;
    let y1 = (bounds.bottom() * scale).ceil() as i32;
    let w = (x1.saturating_sub(x0)).max(1) as u32;
    let h = (y1.saturating_sub(y0)).max(1) as u32;
    Some((x0.max(0), y0.max(0), w, h))
}

/// Snaps a logical rect's two edges to the physical pixel grid without mutating layout.
///
/// Non-finite inputs sanitise instead of propagating: a non-finite scale
/// falls back to `1.0`, and non-finite coordinates to `0.0`, so a poisoned
/// rect can never inject NaN edges into rasterisation.
#[must_use]
pub fn snap_rect_to_physical(rect: Rect, scale_factor: f32) -> Rect {
    let dpr = if scale_factor.is_finite() {
        scale_factor.max(1.0)
    } else {
        1.0
    };
    let finite = |value: f32| if value.is_finite() { value } else { 0.0 };
    let rect = Rect::new(
        finite(rect.x),
        finite(rect.y),
        finite(rect.width),
        finite(rect.height),
    );
    let x0 = (rect.x * dpr).round() / dpr;
    let y0 = (rect.y * dpr).round() / dpr;
    let x1 = (rect.right() * dpr).round() / dpr;
    let y1 = (rect.bottom() * dpr).round() / dpr;
    Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

/// Gradient stops carried through the paint IR on every backend (the CPU
/// sampler and the GPU shader array share this one cap, so a scene renders
/// identically everywhere).
pub const MAX_GRADIENT_STOPS: usize = 32;

pub use dirty::DirtyRegions;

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
        let bumped_spans = self.bump.alloc_slice_copy(run.spans);
        self.commands.push(PaintCommand::TextRun {
            origin: run.origin,
            text: bumped_text,
            font_size: run.font_size.max(6.0),
            weight: run.weight,
            family: run.family,
            font_style: run.font_style,
            tabular_nums: run.tabular_nums,
            color: run.color,
            frame: Size::new(run.frame.width.max(0.0), run.frame.height.max(0.0)),
            wrap: run.wrap,
            align: run.align,
            center_vertical: run.center_vertical,
            selection: run.selection,
            spans: bumped_spans,
            line_height: run.line_height,
            letter_spacing: run.letter_spacing,
            text_overflow: run.text_overflow,
            selection_color: run.selection_color,
            caret_color: run.caret_color,
        });
    }

    /// Records a linear-gradient fill; stops are clamped, sorted, and
    /// copied into the bump arena (the rasterizer budget). More than
    /// [`MAX_GRADIENT_STOPS`] stops are resampled uniformly to the cap,
    /// preserving the first and last stops exactly — truncating would
    /// lose the end colour (V6-27). Sorting happens in the bump slice
    /// itself — no heap `Vec` per gradient per frame.
    pub fn push_linear_gradient(&mut self, rect: Rect, radius: f32, gradient: &LinearGradient) {
        if !gradient.is_visible() {
            return;
        }
        let snapped = snap_rect_to_physical(rect, self.scale_factor);
        let stops = self.bump.alloc_slice_fill_iter(
            gradient
                .stops
                .iter()
                .map(|stop| GradientStop::new(stop.offset, stop.color)),
        );
        stops.sort_by(|a, b| a.offset.total_cmp(&b.offset));
        let stops: &[GradientStop] = if stops.len() > MAX_GRADIENT_STOPS {
            // Uniform resample (V6-27): pick evenly spaced stops so the
            // first (index 0) and last (index len-1) survive verbatim.
            // The step exceeds 1 whenever len > cap, so picked indices
            // are strictly increasing.
            let last = stops.len() - 1;
            let picked: [GradientStop; MAX_GRADIENT_STOPS] =
                std::array::from_fn(|index| stops[index * last / (MAX_GRADIENT_STOPS - 1)]);
            self.bump.alloc_slice_copy(&picked)
        } else {
            stops
        };
        self.commands.push(PaintCommand::LinearGradient {
            rect: snapped,
            radius,
            angle_degrees: gradient.angle_degrees,
            stops,
        });
    }

    /// Records an uploaded vector path painted from `origin`.
    pub fn push_path(&mut self, origin: Point, path: PathId) {
        self.commands.push(PaintCommand::Path { origin, path });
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
