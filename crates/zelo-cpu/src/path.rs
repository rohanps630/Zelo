//! Vector path rasterization via `zeno` masks with a per-path cache.
//!
//! A path is rasterized once per [`PathId`] and device scale into an alpha
//! mask; later frames (and a future GPU backend uploading the same mask)
//! reuse it, which is the cached-mask contract both renderers share.

use std::sync::Arc;

use rustc_hash::FxHashMap;
use zelo_core::{PathData, PathId, PathSegment, PathStyle, Point};
use zeno::{Cap, Command, Fill, Format, Join, Mask, Origin, Stroke, Style, Vector};

use crate::{DrawContext, SurfaceBuffer};

/// One rasterized path mask plus its placement, shared behind an `Arc`.
pub(crate) struct CachedMask {
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    mask: Arc<[u8]>,
}

/// Mask cache keyed by (path, scale bits): stroke widths are physical, so a
/// scale change is a different mask. Bounded by entry count and total
/// mask bytes; crossing either bound clears the whole cache (the atlas
/// font-clear pattern), so retained masks can never grow without limit.
#[derive(Default)]
pub struct PathMaskCache {
    masks: FxHashMap<(PathId, u32), Arc<CachedMask>>,
    bytes: usize,
}

const MAX_CACHED_MASKS: usize = 256;
const MAX_CACHED_MASK_BYTES: usize = 64 * 1024 * 1024;

impl std::fmt::Debug for PathMaskCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PathMaskCache")
            .field("masks", &self.masks.len())
            .finish()
    }
}

impl PathMaskCache {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.masks.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.masks.is_empty()
    }

    /// Evicts every cached mask for `id` (all scales), e.g. on path removal.
    pub fn remove_path(&mut self, id: PathId) {
        self.masks.retain(|(cached_id, _), _| *cached_id != id);
    }

    fn get_or_rasterize(
        &mut self,
        id: PathId,
        data: &PathData,
        scale: f32,
    ) -> Option<Arc<CachedMask>> {
        let key = (id, scale.to_bits());
        if let Some(mask) = self.masks.get(&key) {
            return Some(Arc::clone(mask));
        }
        let cached = rasterize(data, scale)?;
        let cached = Arc::new(cached);
        if self.masks.len() >= MAX_CACHED_MASKS
            || self.bytes + cached.mask.len() > MAX_CACHED_MASK_BYTES
        {
            self.masks.clear();
            self.bytes = 0;
        }
        self.bytes += cached.mask.len();
        self.masks.insert(key, Arc::clone(&cached));
        Some(cached)
    }
}

/// Largest rasterized path extent (physical px) accepted from app data:
/// beyond this the mask allocation would dwarf any surface it can paint
/// onto, so the path is refused instead.
const MAX_RASTER_EXTENT: f32 = 16_384.0;

/// True when every segment point is finite and the scaled extent fits
/// the raster budget. App-supplied path data is untrusted input to the
/// rasterizer (the GPU backend already checks finiteness).
fn geometry_acceptable(data: &PathData, scale: f32) -> bool {
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut visit = |p: Point| -> bool {
        if !p.x.is_finite() || !p.y.is_finite() {
            return false;
        }
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
        true
    };
    for segment in &data.segments {
        let ok = match *segment {
            PathSegment::MoveTo(p) | PathSegment::LineTo(p) => visit(p),
            PathSegment::QuadTo(c, p) => visit(c) && visit(p),
            PathSegment::CubicTo(c1, c2, p) => visit(c1) && visit(c2) && visit(p),
            PathSegment::Close => true,
        };
        if !ok {
            return false;
        }
    }
    (max_x - min_x) * scale <= MAX_RASTER_EXTENT && (max_y - min_y) * scale <= MAX_RASTER_EXTENT
}

fn rasterize(data: &PathData, scale: f32) -> Option<CachedMask> {
    if !geometry_acceptable(data, scale) {
        return None;
    }
    let commands: Vec<Command> = data
        .segments
        .iter()
        .map(|segment| match *segment {
            PathSegment::MoveTo(p) => Command::MoveTo(Vector::new(p.x * scale, p.y * scale)),
            PathSegment::LineTo(p) => Command::LineTo(Vector::new(p.x * scale, p.y * scale)),
            PathSegment::QuadTo(c, p) => Command::QuadTo(
                Vector::new(c.x * scale, c.y * scale),
                Vector::new(p.x * scale, p.y * scale),
            ),
            PathSegment::CubicTo(c1, c2, p) => Command::CurveTo(
                Vector::new(c1.x * scale, c1.y * scale),
                Vector::new(c2.x * scale, c2.y * scale),
                Vector::new(p.x * scale, p.y * scale),
            ),
            PathSegment::Close => Command::Close,
        })
        .collect();
    if commands.is_empty() {
        return None;
    }
    let style = match data.style {
        PathStyle::Fill(_) => Style::Fill(Fill::NonZero),
        PathStyle::Stroke { width, .. } => {
            let mut stroke = Stroke::new((width * scale).max(0.1));
            stroke.cap(Cap::Round).join(Join::Round);
            Style::Stroke(stroke)
        }
    };
    let (mask, placement) = Mask::new(&commands)
        .style(style)
        .format(Format::Alpha)
        .origin(Origin::TopLeft)
        .render();
    if placement.width == 0 || placement.height == 0 {
        return None;
    }
    Some(CachedMask {
        left: placement.left,
        top: placement.top,
        width: placement.width,
        height: placement.height,
        mask: Arc::from(mask.as_slice()),
    })
}

/// Rasterizes (or reuses the cached mask of) one path at `origin`.
pub(crate) fn draw_path(
    surface: &mut SurfaceBuffer,
    cache: &mut PathMaskCache,
    origin: Point,
    id: PathId,
    data: &PathData,
    ctx: DrawContext,
) {
    let color = data.style.color();
    if color.a == 0 || ctx.opacity <= 0.0 {
        return;
    }
    let scale = ctx.scale.max(1.0);
    let Some(cached) = cache.get_or_rasterize(id, data, scale) else {
        return;
    };
    let gx0 = ((origin.x * scale).round() as i32).saturating_add(cached.left);
    let gy0 = ((origin.y * scale).round() as i32).saturating_add(cached.top);
    for row in 0..cached.height {
        let py = gy0 + row as i32;
        if py < ctx.clip[1] as i32 || py >= ctx.clip[3] as i32 {
            continue;
        }
        let row_offset = (row as usize) * (cached.width as usize);
        for col in 0..cached.width {
            let px = gx0 + col as i32;
            if px < ctx.clip[0] as i32 || px >= ctx.clip[2] as i32 {
                continue;
            }
            let Some(&alpha_u8) = cached.mask.get(row_offset + col as usize) else {
                continue;
            };
            if alpha_u8 == 0 {
                continue;
            }
            let coverage = (f32::from(alpha_u8) / 255.0)
                * ctx.opacity
                * ctx.clip_coverage(px as u32, py as u32);
            surface.blend_pixel(px as u32, py as u32, color, coverage);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zelo_core::{Color, PathData, PathSegment, PathStyle};

    fn path_with(points: &[(f32, f32)]) -> PathData {
        let segments = points
            .iter()
            .map(|&(x, y)| PathSegment::LineTo(Point::new(x, y)))
            .collect();
        PathData {
            segments,
            style: PathStyle::Fill(Color::WHITE),
        }
    }

    #[test]
    fn rasterize_rejects_hostile_geometry() {
        // Non-finite coordinates never reach the rasterizer.
        assert!(rasterize(&path_with(&[(0.0, 0.0), (f32::NAN, 1.0)]), 1.0).is_none());
        assert!(rasterize(&path_with(&[(0.0, 0.0), (f32::INFINITY, 1.0)]), 1.0).is_none());
        // Absurd extents are refused instead of allocating giant masks.
        assert!(rasterize(&path_with(&[(0.0, 0.0), (1.0e9, 1.0)]), 1.0).is_none());
        assert!(rasterize(&path_with(&[(0.0, 0.0), (10.0, 10.0)]), 4.0).is_some());
    }
}
