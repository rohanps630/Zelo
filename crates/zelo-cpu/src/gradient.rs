//! Rounded-SDF linear-gradient rasterizer.
//!
//! Each pixel's colour is the ramp position projected onto the gradient axis
//! through the rect centre; coverage comes from the same analytic rounded-box
//! distance the shadows use, so a gradient card's corners stay round at any DPR.

use zelo_core::{Color, GradientStop, Rect};

use crate::shadow::rounded_box_distance;
use crate::{DrawContext, SurfaceBuffer};

/// Interpolated ramp colour at `t` in `0.0..=1.0` (stops sorted, ends clamped).
#[must_use]
pub fn sample_gradient(stops: &[GradientStop], t: f32) -> Color {
    let Some(first) = stops.first() else {
        return Color::TRANSPARENT;
    };
    if t <= first.offset || stops.len() == 1 {
        return first.color;
    }
    for pair in stops.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if t <= b.offset {
            let span = (b.offset - a.offset).max(f32::EPSILON);
            let local = ((t - a.offset) / span).clamp(0.0, 1.0);
            return blend(a.color, b.color, local);
        }
    }
    stops.last().map_or(Color::TRANSPARENT, |stop| stop.color)
}

fn blend(a: Color, b: Color, t: f32) -> Color {
    let lerp = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color::rgba(
        lerp(a.r, b.r),
        lerp(a.g, b.g),
        lerp(a.b, b.b),
        lerp(a.a, b.a),
    )
}

/// Rasterizes one linear-gradient surface, clipped to the active clip.
pub(crate) fn draw_linear_gradient(
    surface: &mut SurfaceBuffer,
    rect: Rect,
    radius: f32,
    angle_degrees: f32,
    stops: &[GradientStop],
    ctx: DrawContext,
) {
    if stops.is_empty() || ctx.opacity <= 0.0 || rect.is_empty() {
        return;
    }
    let scale = ctx.scale;
    let rx0 = rect.x * scale;
    let ry0 = rect.y * scale;
    let rx1 = rect.right() * scale;
    let ry1 = rect.bottom() * scale;
    let x0 = (rx0.floor().max(0.0) as u32).max(ctx.clip[0]);
    let y0 = (ry0.floor().max(0.0) as u32).max(ctx.clip[1]);
    let x1 = (rx1.ceil().max(0.0) as u32).min(ctx.clip[2]);
    let y1 = (ry1.ceil().max(0.0) as u32).min(ctx.clip[3]);
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    let radians = angle_degrees.to_radians();
    let (dx, dy) = (radians.cos(), radians.sin());
    let cx = (rx0 + rx1) * 0.5;
    let cy = (ry0 + ry1) * 0.5;
    // Half the axis projection of the rect diagonal extents the ramp.
    let half = ((rx1 - rx0).abs() * dx.abs() + (ry1 - ry0).abs() * dy.abs()) * 0.5;
    if half <= 0.0 {
        return;
    }
    let radius_px = radius * scale;

    for y in y0..y1 {
        let py = y as f32 + 0.5;
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let distance = rounded_box_distance(px, py, rx0, ry0, rx1, ry1, radius_px);
            let coverage = (0.5 - distance).clamp(0.0, 1.0) * ctx.opacity * ctx.clip_coverage(x, y);
            if coverage <= 0.0 {
                continue;
            }
            let projection = (px - cx) * dx + (py - cy) * dy;
            let t = (projection / (2.0 * half) + 0.5).clamp(0.0, 1.0);
            let color = sample_gradient(stops, t);
            if color.a > 0 {
                surface.blend_pixel(x, y, color, coverage);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zelo_core::Color as Core;

    #[test]
    fn ramp_clamps_ends_and_interpolates_midpoints() {
        let stops = [
            GradientStop::new(0.25, Core::rgb(0, 0, 0)),
            GradientStop::new(0.75, Core::rgb(100, 200, 40)),
        ];
        assert_eq!(sample_gradient(&stops, 0.0), Core::rgb(0, 0, 0));
        assert_eq!(sample_gradient(&stops, 1.0), Core::rgb(100, 200, 40));
        assert_eq!(sample_gradient(&stops, 0.5), Core::rgb(50, 100, 20));
        assert_eq!(sample_gradient(&[], 0.5), Core::TRANSPARENT);
    }
}
