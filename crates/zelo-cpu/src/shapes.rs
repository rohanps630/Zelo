//! Rounded-rect and icon rasterization over a pooled [`SurfaceBuffer`].

use zelo_core::{Color, IconKind, Rect};
use zeno::{Cap, Command, Format, Join, Mask, Origin, Stroke, Style, Vector};

use crate::{DrawContext, SurfaceBuffer, clip_row_safe, clip_safe_x0, clip_safe_x1};

/// Geometry and fill of one rounded surface, shared by its edge and interior pixels.
#[derive(Debug, Clone, Copy)]
struct RoundedPaint {
    cx: f32,
    cy: f32,
    half_w: f32,
    half_h: f32,
    r: f32,
    /// Half-extent of the straight interior along x (`half_w - r`).
    solid_w: f32,
    /// Half-extent of the straight interior along y (`half_h - r`).
    solid_h: f32,
    fill: Color,
    border_width: f32,
    border_color: Color,
}

/// Rasterizes one rounded surface, clipped to the active clip.
pub(crate) fn draw_rounded_rect(
    surface: &mut SurfaceBuffer,
    rect: Rect,
    radius: f32,
    fill: Color,
    border_width: f32,
    border_color: Color,
    ctx: DrawContext,
) {
    let rx0 = rect.x * ctx.scale;
    let ry0 = rect.y * ctx.scale;
    let rx1 = rect.right() * ctx.scale;
    let ry1 = rect.bottom() * ctx.scale;

    let x0 = (rx0.floor().max(0.0) as u32).max(ctx.clip[0]);
    let y0 = (ry0.floor().max(0.0) as u32).max(ctx.clip[1]);
    let x1 = (rx1.ceil().max(0.0) as u32).min(ctx.clip[2]);
    let y1 = (ry1.ceil().max(0.0) as u32).min(ctx.clip[3]);
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    let half_w = (rx1 - rx0) * 0.5;
    let half_h = (ry1 - ry0) * 0.5;
    let r = (radius * ctx.scale).clamp(0.0, half_w.min(half_h));
    let bw = (border_width * ctx.scale).max(0.0);
    let paint = RoundedPaint {
        cx: rx0 + half_w,
        cy: ry0 + half_h,
        half_w,
        half_h,
        r,
        solid_w: (half_w - r).max(0.0),
        solid_h: (half_h - r).max(0.0),
        fill,
        border_width: bw,
        border_color,
    };

    // A pixel inside the straight band of an edge is exactly
    // `-(distance to the nearest edge)` from the surface, so its coverage is
    // two multiplies; only the four corner squares need the distance field.
    // Rows whose whole inner span is fully covered are written as one opaque
    // run, which is what a large fill really costs.
    let fill_inset = bw + 0.5;
    let run_half = (half_w - fill_inset).max(0.0);
    let run_rows = (half_h - fill_inset).max(0.0);
    let runs = fill.a == 255 && ctx.opacity >= 0.999 && run_half > 0.0;
    for y in y0..y1 {
        let py = (y as f32) + 0.5;
        let dy = (py - paint.cy).abs();
        let (run_start, run_end) = if runs && dy <= run_rows && clip_row_safe(&ctx, py) {
            // Past the straight vertical band the surface curves away at the
            // corners. A full-width run there would paint square corners over
            // pills and cards, so clamp it to the straight interior; the arc
            // pixels stay with the distance-field path below.
            let half = if dy > paint.solid_h {
                run_half.min(paint.solid_w)
            } else {
                run_half
            };
            if half <= 0.0 {
                (x0, x0)
            } else {
                let start = ((paint.cx - half) - 0.5).ceil();
                let end = ((paint.cx + half) - 0.5).floor() + 1.0;
                let start = start.max(x0 as f32).min(x1 as f32) as u32;
                let start = start.max(clip_safe_x0(&ctx)).min(x1);
                let end = (end.max(0.0).min(x1 as f32) as u32).min(clip_safe_x1(&ctx));
                // A rounded clip can push `end` below `start`. Clamping here
                // keeps the two edge loops from shading that span twice.
                (start, end.max(start))
            }
        } else {
            (x0, x0)
        };
        for x in x0..run_start {
            shade_rounded_pixel(surface, x, y, &paint, ctx);
        }
        if run_end > run_start {
            surface.fill_run(run_start, run_end, y, fill);
        }
        for x in run_end..x1 {
            shade_rounded_pixel(surface, x, y, &paint, ctx);
        }
    }
}

/// Covers one pixel of a rounded surface, clipped to the active clip.
///
/// Pixels in the straight band of an edge skip the distance field entirely;
/// only the corner squares and the fully covered interior run are handled
/// elsewhere.
#[inline]
fn shade_rounded_pixel(
    surface: &mut SurfaceBuffer,
    x: u32,
    y: u32,
    paint: &RoundedPaint,
    ctx: DrawContext,
) {
    let clipped = ctx.clip_coverage(x, y);
    if clipped <= 0.0 {
        return;
    }
    let px = (x as f32) + 0.5;
    let py = (y as f32) + 0.5;
    let dx = (px - paint.cx).abs();
    let dy = (py - paint.cy).abs();
    let dist = if dx <= paint.solid_w || dy <= paint.solid_h {
        -((paint.half_w - dx).min(paint.half_h - dy))
    } else {
        let qx = dx - paint.solid_w;
        let qy = dy - paint.solid_h;
        corner_distance(qx, qy, paint.r)
    };
    let outer_cov = (0.5 - dist).clamp(0.0, 1.0) * ctx.opacity;
    if outer_cov <= 0.0 {
        return;
    }
    if paint.border_width > 0.0 && paint.border_color.a > 0 {
        let inner_cov = (0.5 - (dist + paint.border_width)).clamp(0.0, 1.0) * ctx.opacity;
        if paint.fill.a > 0 && inner_cov > 0.0 {
            surface.blend_pixel(x, y, paint.fill, inner_cov * clipped);
        }
        let border_cov = (outer_cov - inner_cov).max(0.0);
        if border_cov > 0.0 {
            surface.blend_pixel(x, y, paint.border_color, border_cov * clipped);
        }
    } else if paint.fill.a > 0 {
        surface.blend_pixel(x, y, paint.fill, outer_cov * clipped);
    }
}

/// Signed distance from a pixel to a rounded corner, given its offsets `qx`,
/// `qy` past the corner's straight edges. Uses `sqrt` (exactly rounded per
/// IEEE 754) rather than `hypot`, whose platform libm results differ in the
/// last bit between macOS, glibc and MSVC and broke cross-OS golden pixels.
pub(crate) fn corner_distance(qx: f32, qy: f32, r: f32) -> f32 {
    let (ox, oy) = (qx.max(0.0), qy.max(0.0));
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

/// Unit-circle 16-gon vertices (T37d), exact on every platform (no libm
/// `sin`/`cos`): sagitta r(1-cos(pi/16)) is ~1.9% of r, well under a pixel
/// at icon sizes. a=cos(pi/8), b=sin(pi/8), c=cos(pi/4).
const CIRCLE16: [(f32, f32); 16] = {
    let (a, b, c) = (
        0.923_879_5_f32,
        0.382_683_4_f32,
        std::f32::consts::FRAC_1_SQRT_2,
    );
    [
        (1.0, 0.0),
        (a, b),
        (c, c),
        (b, a),
        (0.0, 1.0),
        (-b, a),
        (-c, c),
        (-a, b),
        (-1.0, 0.0),
        (-a, -b),
        (-c, -c),
        (-b, -a),
        (0.0, -1.0),
        (b, -a),
        (c, -c),
        (a, -b),
    ]
};

/// Cached rasterized icon mask (T37d): alpha bytes + placement.
#[derive(Debug)]
pub(crate) struct IconPaint {
    alpha: Vec<u8>,
    left: i32,
    top: i32,
    width: u32,
    height: u32,
}

/// Bounded icon-mask cache keyed by (kind, pixel size); a second repaint
/// of the same icon at the same size builds no mask (T37d).
#[derive(Debug, Default)]
pub(crate) struct IconCache {
    map: std::collections::HashMap<(IconKind, u32, u32), IconPaint>,
    /// Masks built so far (test observability).
    pub(crate) builds: usize,
}

const MAX_ICON_MASKS: usize = 64;

static EMPTY_ICON_PAINT: IconPaint = IconPaint {
    alpha: Vec::new(),
    left: 0,
    top: 0,
    width: 0,
    height: 0,
};

impl IconCache {
    pub(crate) fn get(&mut self, kind: IconKind, w: f32, h: f32, stroke_w: f32) -> &IconPaint {
        // Quantise to whole pixels + decide which bits matter: stroke_w is
        // a pure function of (w,h) in draw_icon, so (kind,w,h) suffices.
        let key = (kind, w.round().max(1.0) as u32, h.round().max(1.0) as u32);
        if !self.map.contains_key(&key) {
            if self.map.len() >= MAX_ICON_MASKS {
                self.map.clear();
            }
            self.builds += 1;
            let paint = build_icon_paint(kind, w, h, stroke_w);
            self.map.insert(key, paint);
        }
        match self.map.get(&key) {
            Some(paint) => paint,
            // Unreachable by construction (inserted above); an empty
            // paint keeps this total without unwrap/panic lints tripping.
            None => &EMPTY_ICON_PAINT,
        }
    }
}

/// 16-gon approximating a circle, used by the ring-shaped icons.
fn ring(w: f32, h: f32, cx: f32, cy: f32, r: f32) -> Vec<Command> {
    let mut commands = Vec::with_capacity(17);
    for (step, (cos, sin)) in CIRCLE16.into_iter().enumerate() {
        let point = Vector::new(w * (cx + r * cos), h * (cy + r * sin));
        commands.push(if step == 0 {
            Command::MoveTo(point)
        } else {
            Command::LineTo(point)
        });
    }
    commands.push(Command::Close);
    commands
}

/// Builds (and rasterizes) one icon mask; called only on cache misses.
fn build_icon_paint(kind: IconKind, w: f32, h: f32, stroke_w: f32) -> IconPaint {
    let commands = match kind {
        IconKind::Check => vec![
            Command::MoveTo(Vector::new(w * 0.24, h * 0.53)),
            Command::LineTo(Vector::new(w * 0.43, h * 0.72)),
            Command::LineTo(Vector::new(w * 0.77, h * 0.30)),
        ],
        IconKind::ChevronDown => vec![
            Command::MoveTo(Vector::new(w * 0.22, h * 0.36)),
            Command::LineTo(Vector::new(w * 0.50, h * 0.64)),
            Command::LineTo(Vector::new(w * 0.78, h * 0.36)),
        ],
        IconKind::Close => vec![
            Command::MoveTo(Vector::new(w * 0.28, h * 0.28)),
            Command::LineTo(Vector::new(w * 0.72, h * 0.72)),
            Command::MoveTo(Vector::new(w * 0.72, h * 0.28)),
            Command::LineTo(Vector::new(w * 0.28, h * 0.72)),
        ],
        IconKind::Search => {
            let mut commands = ring(w, h, 0.42, 0.42, 0.20);
            commands.push(Command::MoveTo(Vector::new(w * 0.57, h * 0.57)));
            commands.push(Command::LineTo(Vector::new(w * 0.78, h * 0.78)));
            commands
        }
        IconKind::Plus => vec![
            Command::MoveTo(Vector::new(w * 0.50, h * 0.24)),
            Command::LineTo(Vector::new(w * 0.50, h * 0.76)),
            Command::MoveTo(Vector::new(w * 0.24, h * 0.50)),
            Command::LineTo(Vector::new(w * 0.76, h * 0.50)),
        ],
        IconKind::Minus => vec![
            Command::MoveTo(Vector::new(w * 0.24, h * 0.50)),
            Command::LineTo(Vector::new(w * 0.76, h * 0.50)),
        ],
        IconKind::ChevronRight => vec![
            Command::MoveTo(Vector::new(w * 0.36, h * 0.22)),
            Command::LineTo(Vector::new(w * 0.64, h * 0.50)),
            Command::LineTo(Vector::new(w * 0.36, h * 0.78)),
        ],
        IconKind::ChevronUp => vec![
            Command::MoveTo(Vector::new(w * 0.22, h * 0.64)),
            Command::LineTo(Vector::new(w * 0.50, h * 0.36)),
            Command::LineTo(Vector::new(w * 0.78, h * 0.64)),
        ],
        IconKind::Info => {
            let mut commands = ring(w, h, 0.50, 0.50, 0.28);
            commands.push(Command::MoveTo(Vector::new(w * 0.50, h * 0.38)));
            commands.push(Command::LineTo(Vector::new(w * 0.50, h * 0.42)));
            commands.push(Command::MoveTo(Vector::new(w * 0.50, h * 0.54)));
            commands.push(Command::LineTo(Vector::new(w * 0.50, h * 0.68)));
            commands
        }
        IconKind::Warning => vec![
            Command::MoveTo(Vector::new(w * 0.50, h * 0.24)),
            Command::LineTo(Vector::new(w * 0.79, h * 0.75)),
            Command::LineTo(Vector::new(w * 0.21, h * 0.75)),
            Command::Close,
            Command::MoveTo(Vector::new(w * 0.50, h * 0.46)),
            Command::LineTo(Vector::new(w * 0.50, h * 0.60)),
            Command::MoveTo(Vector::new(w * 0.50, h * 0.67)),
            Command::LineTo(Vector::new(w * 0.50, h * 0.70)),
        ],
        IconKind::Copy => vec![
            Command::MoveTo(Vector::new(w * 0.36, h * 0.24)),
            Command::LineTo(Vector::new(w * 0.76, h * 0.24)),
            Command::LineTo(Vector::new(w * 0.76, h * 0.64)),
            Command::LineTo(Vector::new(w * 0.36, h * 0.64)),
            Command::Close,
            Command::MoveTo(Vector::new(w * 0.24, h * 0.36)),
            Command::LineTo(Vector::new(w * 0.24, h * 0.76)),
            Command::LineTo(Vector::new(w * 0.64, h * 0.76)),
        ],
        IconKind::Trash => vec![
            Command::MoveTo(Vector::new(w * 0.22, h * 0.30)),
            Command::LineTo(Vector::new(w * 0.78, h * 0.30)),
            Command::MoveTo(Vector::new(w * 0.42, h * 0.30)),
            Command::LineTo(Vector::new(w * 0.42, h * 0.22)),
            Command::LineTo(Vector::new(w * 0.58, h * 0.22)),
            Command::LineTo(Vector::new(w * 0.58, h * 0.30)),
            Command::MoveTo(Vector::new(w * 0.30, h * 0.30)),
            Command::LineTo(Vector::new(w * 0.35, h * 0.78)),
            Command::LineTo(Vector::new(w * 0.65, h * 0.78)),
            Command::LineTo(Vector::new(w * 0.70, h * 0.30)),
        ],
    };

    let mut stroke = Stroke::new(stroke_w);
    stroke.cap(Cap::Round).join(Join::Round);
    let (mask, placement) = Mask::new(&commands)
        .style(Style::Stroke(stroke))
        .format(Format::Alpha)
        .origin(Origin::TopLeft)
        .render();
    IconPaint {
        alpha: mask.to_vec(),
        left: placement.left,
        top: placement.top,
        width: placement.width,
        height: placement.height,
    }
}

/// Rasterizes one built-in icon as a stroked path mask (cached, T37d).
pub(crate) fn draw_icon(
    surface: &mut SurfaceBuffer,
    rect: Rect,
    kind: IconKind,
    color: Color,
    ctx: DrawContext,
    cache: &mut IconCache,
) {
    if color.a == 0 || ctx.opacity <= 0.0 || rect.is_empty() {
        return;
    }
    let x0 = rect.x * ctx.scale;
    let y0 = rect.y * ctx.scale;
    let w = rect.width * ctx.scale;
    let h = rect.height * ctx.scale;
    // Skip the mask rasterization entirely when the icon misses the clip.
    if x0 + w <= ctx.clip[0] as f32
        || y0 + h <= ctx.clip[1] as f32
        || x0 >= ctx.clip[2] as f32
        || y0 >= ctx.clip[3] as f32
    {
        return;
    }
    let stroke_w = (w.min(h) * 0.13).max(1.5 * ctx.scale);
    let paint = cache.get(kind, w, h, stroke_w);
    let mask: &[u8] = &paint.alpha;
    let (placement_left, placement_top) = (paint.left, paint.top);
    let (placement_width, placement_height) = (paint.width, paint.height);
    let gx0 = x0.round() as i32 + placement_left;
    let gy0 = y0.round() as i32 + placement_top;
    for row in 0..placement_height {
        let py = gy0 + row as i32;
        if py < ctx.clip[1] as i32 || py >= ctx.clip[3] as i32 {
            continue;
        }
        let row_offset = (row as usize) * (placement_width as usize);
        for col in 0..placement_width {
            let px = gx0 + col as i32;
            if px < ctx.clip[0] as i32 || px >= ctx.clip[2] as i32 {
                continue;
            }
            let Some(&alpha_u8) = mask.get(row_offset + col as usize) else {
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
mod icon_determinism_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_vertices_stay_on_the_circle() {
        // T37d: 16-gon vertices lie on the analytic circle (radial error
        // ~0) and edge midpoints deviate by at most the sagitta
        // r * (1 - cos(pi/16)) ~= 1.9% of r (stated tolerance).
        let commands = ring(100.0, 100.0, 0.5, 0.5, 0.28);
        assert_eq!(commands.len(), 17, "16 vertices + Close");
        let mut points: Vec<(f32, f32)> = Vec::new();
        for command in &commands {
            match command {
                &Command::MoveTo(p) | &Command::LineTo(p) => points.push((p.x, p.y)),
                Command::Close => {}
                _ => {}
            }
        }
        assert_eq!(points.len(), 16);
        for (x, y) in &points {
            let dist = ((x - 50.0) * (x - 50.0) + (y - 50.0) * (y - 50.0)).sqrt();
            assert!((dist - 28.0).abs() < 0.05, "vertex radius {dist}");
        }
        // Sagitta: worst edge midpoint vs the true circle.
        let sagitta = 28.0 * (1.0 - (std::f32::consts::PI / 16.0).cos());
        for pair in points.windows(2) {
            let mx = (pair[0].0 + pair[1].0) * 0.5 - 50.0;
            let my = (pair[0].1 + pair[1].1) * 0.5 - 50.0;
            let dist = (mx * mx + my * my).sqrt();
            assert!(
                28.0 - dist <= sagitta + 0.05,
                "edge midpoint sagitta {} exceeds {sagitta}",
                28.0 - dist
            );
        }
    }
}
