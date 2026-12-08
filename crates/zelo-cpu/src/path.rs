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
/// scale change is a different mask.
#[derive(Default)]
pub struct PathMaskCache {
    masks: FxHashMap<(PathId, u32), Arc<CachedMask>>,
}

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
        self.masks.insert(key, Arc::clone(&cached));
        Some(cached)
    }
}

fn rasterize(data: &PathData, scale: f32) -> Option<CachedMask> {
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
