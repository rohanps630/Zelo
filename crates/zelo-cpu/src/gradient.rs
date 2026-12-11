//! Rounded-SDF linear-gradient rasterizer.
//!
//! Each pixel's colour is the ramp position projected onto the gradient axis
//! through the rect centre; coverage comes from the same analytic rounded-box
//! distance the shadows use, so a gradient card's corners stay round at any DPR.

use zelo_core::{Color, GradientStop, Rect};

use crate::shadow::rounded_box_distance;
use crate::{DrawContext, SurfaceBuffer};

/// Interpolated ramp colour at `t` in `0.0..=1.0`.
///
/// Stops arrive sorted and clamped from `PaintList::push_linear_gradient`;
/// offsets are still clamped defensively here because `stops` is a pub field
/// and callers can bypass the constructors.
#[must_use]
pub fn sample_gradient(stops: &[GradientStop], t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let Some(first) = stops.first() else {
        return Color::TRANSPARENT;
    };
    if t <= first.offset.clamp(0.0, 1.0) || stops.len() == 1 {
        return first.color;
    }
    for pair in stops.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (a_off, b_off) = (a.offset.clamp(0.0, 1.0), b.offset.clamp(0.0, 1.0));
        if t <= b_off {
            let span = (b_off - a_off).max(f32::EPSILON);
            let local = ((t - a_off) / span).clamp(0.0, 1.0);
            return blend(a.color, b.color, local);
        }
    }
    stops.last().map_or(Color::TRANSPARENT, |stop| stop.color)
}

fn blend(a: Color, b: Color, t: f32) -> Color {
    // Premultiplied lerp (T37b): a ramp to TRANSPARENT passes through
    // the *hue* at fading alpha, never through dark grey.
    let premult = |c: Color| {
        let a = f32::from(c.a) / 255.0;
        (
            f32::from(c.r) * a,
            f32::from(c.g) * a,
            f32::from(c.b) * a,
            f32::from(c.a),
        )
    };
    let (ar, ag, ab, aa) = premult(a);
    let (br, bg, bb, ba) = premult(b);
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    let (mr, mg, mb, ma) = (lerp(ar, br), lerp(ag, bg), lerp(ab, bb), lerp(aa, ba));
    if ma <= 0.0 {
        return Color::TRANSPARENT;
    }
    let un = |pm: f32| ((pm * 255.0 / ma).round().clamp(0.0, 255.0)) as u8;
    Color::rgba(un(mr), un(mg), un(mb), ma.round().clamp(0.0, 255.0) as u8)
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
    let (dir_x, dir_y) = (radians.cos(), radians.sin());
    let cx = (rx0 + rx1) * 0.5;
    let cy = (ry0 + ry1) * 0.5;
    // Half the axis projection of the rect diagonal extents the ramp.
    let half = ((rx1 - rx0).abs() * dir_x.abs() + (ry1 - ry0).abs() * dir_y.abs()) * 0.5;
    if half <= 0.0 {
        return;
    }
    let radius_px = radius * scale;
    let half_w = (rx1 - rx0) * 0.5;
    let half_h = (ry1 - ry0) * 0.5;
    let solid_w = (half_w - radius_px).max(0.0);
    let solid_h = (half_h - radius_px).max(0.0);
    // 256-entry colour LUT: the ramp is sampled once per call, not per pixel.
    let lut: [Color; 256] =
        std::array::from_fn(|index| sample_gradient(stops, index as f32 / 255.0));
    let t_step = dir_x / (2.0 * half);

    for y in y0..y1 {
        let py = y as f32 + 0.5;
        let dy = (py - cy).abs();
        let mut t = (((x0 as f32 + 0.5) - cx) * dir_x + (py - cy) * dir_y) / (2.0 * half) + 0.5;
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let dist_x = (px - cx).abs();
            // Straight-band pixels skip the hypot (same shortcut as the
            // rounded-rect rasterizer); only corners pay for the distance field.
            let distance = if dist_x <= solid_w || dy <= solid_h {
                -((half_w - dist_x).min(half_h - dy))
            } else {
                rounded_box_distance(px, py, rx0, ry0, rx1, ry1, radius_px)
            };
            let coverage = (0.5 - distance).clamp(0.0, 1.0) * ctx.opacity * ctx.clip_coverage(x, y);
            if coverage > 0.0 {
                let index = (t.clamp(0.0, 1.0) * 255.0).round() as usize;
                let color = lut[index.min(255)];
                if color.a > 0 {
                    surface.blend_pixel(x, y, color, coverage);
                }
            }
            t += t_step;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CpuRenderer;
    use zelo_core::{Color as Core, LinearGradient, Rect};
    use zelo_paint::{DirtyRegions, PaintArena, Renderer as _};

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

    #[test]
    fn stop_offsets_clamp_and_with_stop_sorts() {
        assert_eq!(GradientStop::new(-2.0, Core::WHITE).offset, 0.0);
        assert_eq!(GradientStop::new(3.0, Core::WHITE).offset, 1.0);

        let gradient = LinearGradient::two_stop(0.0, Core::rgb(255, 0, 0), Core::rgb(0, 0, 255))
            .with_stop(GradientStop::new(0.25, Core::rgb(0, 255, 0)));
        let offsets: Vec<f32> = gradient.stops.iter().map(|stop| stop.offset).collect();
        assert_eq!(offsets, [0.0, 0.25, 1.0]);

        // Duplicate offsets sample without dividing by zero.
        let dup = [
            GradientStop::new(0.5, Core::rgb(10, 0, 0)),
            GradientStop::new(0.5, Core::rgb(20, 0, 0)),
            GradientStop::new(1.0, Core::rgb(30, 0, 0)),
        ];
        let sampled = sample_gradient(&dup, 0.5);
        assert!(
            sampled.r == 10 || sampled.r == 20,
            "duplicate offset picks a side: {sampled:?}"
        );
    }

    #[test]
    fn vertical_gradient_runs_top_to_bottom_at_90_degrees() {
        let mut renderer = CpuRenderer::new(40, 80);
        let mut arena = PaintArena::new();
        let mut list = arena.begin_frame(1.0);
        list.push_linear_gradient(
            Rect::new(0.0, 0.0, 40.0, 80.0),
            0.0,
            &LinearGradient::two_stop(90.0, Core::rgb(255, 0, 0), Core::rgb(0, 0, 255)),
        );
        assert_eq!(
            renderer.render(&list, &DirtyRegions::new(), Core::WHITE),
            Ok(())
        );
        let top = renderer.surface().pixel_at(20, 4).unwrap_or(Core::WHITE);
        let bottom = renderer.surface().pixel_at(20, 75).unwrap_or(Core::WHITE);
        assert!(top.r > 200 && top.b < 60, "top is red-ish: {top:?}");
        assert!(
            bottom.b > 200 && bottom.r < 60,
            "bottom is blue-ish: {bottom:?}"
        );
    }

    #[test]
    fn ramp_to_transparent_keeps_hue_at_midpoint() {
        // T37b: premultiplied midpoint of opaque red -> transparent is
        // red at half alpha, NOT dark grey (128,0,0,128) from a straight lerp.
        let stops = [
            GradientStop::at_start(Color::rgb(255, 0, 0)),
            GradientStop::at_end(Color::TRANSPARENT),
        ];
        let mid = sample_gradient(&stops, 0.5);
        assert_eq!(mid, Color::rgba(255, 0, 0, 128), "premultiplied midpoint");
        // Opaque-to-opaque still lerps straight.
        let plain = [
            GradientStop::at_start(Color::rgb(0, 0, 0)),
            GradientStop::at_end(Color::rgb(255, 255, 255)),
        ];
        assert_eq!(sample_gradient(&plain, 0.5), Color::rgb(128, 128, 128));
    }

    /// V6-27 end-to-end: a directly constructed 40-stop gradient is
    /// resampled at emission, and sampling clamps to the *true* last
    /// colour (truncation used to end the ramp at stop 32).
    #[test]
    fn resampled_ramp_clamps_to_the_true_last_colour() {
        use zelo_paint::PaintCommand;

        let first = Core::rgb(200, 30, 30);
        let last_colour = Core::rgb(30, 30, 220);
        let stops: Vec<GradientStop> = (0..40_usize)
            .map(|index| {
                let colour = match index {
                    0 => first,
                    39 => last_colour,
                    _ => Core::rgb((index * 5) as u8, 90, 120),
                };
                GradientStop::new(index as f32 / 39.0, colour)
            })
            .collect();
        let gradient = LinearGradient {
            angle_degrees: 90.0,
            stops: stops.into_iter().collect(),
        };

        let mut arena = PaintArena::new();
        let mut list = arena.begin_frame(1.0);
        list.push_linear_gradient(Rect::new(0.0, 0.0, 40.0, 80.0), 0.0, &gradient);
        let emitted = list.commands().iter().find_map(|command| match command {
            PaintCommand::LinearGradient { stops, .. } => Some(*stops),
            _ => None,
        });
        assert!(
            emitted.is_some(),
            "the gradient command is emitted: {:?}",
            list.commands()
        );
        let emitted = emitted.unwrap_or_default();
        assert_eq!(emitted.len(), 32, "resampled to the shared cap");
        assert_eq!(sample_gradient(emitted, 0.0), first);
        assert_eq!(
            sample_gradient(emitted, 1.0),
            last_colour,
            "sampling at t=1 reaches the true end colour"
        );
        assert_eq!(
            sample_gradient(emitted, 2.0),
            last_colour,
            "out-of-range t clamps to the resampled last stop"
        );
    }
}
