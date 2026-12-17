//! Rounded-rect and icon rasterization over a pooled [`SurfaceBuffer`].

use zelo_core::{Color, IconKind, Rect};
#[cfg(test)]
use zeno::Command;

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

mod icons;
pub(crate) use icons::IconCache;
#[cfg(test)]
pub(super) use icons::build_icon_paint;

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
    let stroke_w = (w.min(h) * 0.095).max(1.25 * ctx.scale);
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
        let commands = icons::ring(100.0, 100.0, 0.5, 0.5, 0.28);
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
