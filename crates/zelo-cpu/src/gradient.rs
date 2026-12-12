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
    let [r, g, b, a] = sample_gradient_f32(stops, t);
    Color::rgba(
        r.round().clamp(0.0, 255.0) as u8,
        g.round().clamp(0.0, 255.0) as u8,
        b.round().clamp(0.0, 255.0) as u8,
        a.round().clamp(0.0, 255.0) as u8,
    )
}

/// Float twin of [`sample_gradient`]: channels in `0.0..=255.0`, unrounded.
/// The rasterizer dithers these (Phase 5, J15) before quantising to 8-bit;
/// `sample_gradient` is exactly this value rounded per channel.
fn sample_gradient_f32(stops: &[GradientStop], t: f32) -> [f32; 4] {
    let t = t.clamp(0.0, 1.0);
    let floats = |c: Color| {
        [
            f32::from(c.r),
            f32::from(c.g),
            f32::from(c.b),
            f32::from(c.a),
        ]
    };
    let Some(first) = stops.first() else {
        return floats(Color::TRANSPARENT);
    };
    if t <= first.offset.clamp(0.0, 1.0) || stops.len() == 1 {
        return floats(first.color);
    }
    for pair in stops.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (a_off, b_off) = (a.offset.clamp(0.0, 1.0), b.offset.clamp(0.0, 1.0));
        if t <= b_off {
            let span = (b_off - a_off).max(f32::EPSILON);
            let local = ((t - a_off) / span).clamp(0.0, 1.0);
            return blend_f32(a.color, b.color, local);
        }
    }
    stops
        .last()
        .map_or(floats(Color::TRANSPARENT), |stop| floats(stop.color))
}

fn blend_f32(a: Color, b: Color, t: f32) -> [f32; 4] {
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
        return [0.0, 0.0, 0.0, 0.0];
    }
    [mr * 255.0 / ma, mg * 255.0 / ma, mb * 255.0 / ma, ma]
}

/// Classic 4x4 Bayer threshold matrix (Phase 5, J15): ordered dither
/// offsets in `[-0.469, 0.469]` of one 8-bit level. Indexed by device
/// pixel, so the pattern is bit-identical on every OS/compiler and
/// needs no state, allocation, or per-frame randomness.
const BAYER4: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

fn dither_offset(x: u32, y: u32) -> f32 {
    (f32::from(BAYER4[(y & 3) as usize][(x & 3) as usize]) - 7.5) / 16.0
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
    // 256-entry float colour LUT: the ramp is sampled once per call, not
    // per pixel. Float entries let the per-pixel ordered dither (below)
    // break 8-bit banding on shallow ramps instead of only jittering the
    // already-quantised lookup index.
    let lut: [[f32; 4]; 256] =
        std::array::from_fn(|index| sample_gradient_f32(stops, index as f32 / 255.0));
    // Dither gain (Phase 5, J15): half a level is the textbook amplitude,
    // but on a shallow ramp (one 8-bit level per >8px) a fixed +-0.5 level
    // nudge still leaves ~20px unanimous runs along a row. Scale the
    // nudge up (capped) as levels-per-pixel falls, so the transition zone
    // stays a few pixels wide at any ramp length/span. A flat ramp has
    // span 0 and keeps gain 1, where integer channels never cross a
    // rounding boundary — flat fills are bit-unchanged.
    let span = (0..4).fold(0.0_f32, |span, channel| {
        let (mut lo, mut hi) = (f32::MAX, 0.0_f32);
        for entry in &lut {
            lo = lo.min(entry[channel]);
            hi = hi.max(entry[channel]);
        }
        span.max(hi - lo)
    });
    let levels_per_px = span / (2.0 * half).max(f32::EPSILON);
    let dither_gain = if span <= 0.0 {
        1.0
    } else {
        (0.125 / levels_per_px).clamp(1.0, 2.5)
    };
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
                let [r, g, b, a] = lut[index.min(255)];
                // Ordered dither (Phase 5, J15): nudge by < half a level
                // in a fixed 4x4 Bayer pattern, then quantise. A flat
                // ramp (integer-valued channels) is unchanged (the
                // nudge never crosses a rounding boundary); a shallow
                // ramp dissolves its ~36px bands into a fine pattern
                // whose local average tracks the true colour.
                let offset = dither_offset(x, y) * dither_gain;
                let channel = |v: f32| (v + offset).round().clamp(0.0, 255.0) as u8;
                let color = Color::rgba(channel(r), channel(g), channel(b), channel(a));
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

    fn render_gradient(
        width: u32,
        height: u32,
        from: Core,
        to: Core,
    ) -> Result<crate::SurfaceBuffer, String> {
        let mut renderer = CpuRenderer::new(width, height);
        let mut arena = PaintArena::new();
        let mut list = arena.begin_frame(1.0);
        list.push_linear_gradient(
            Rect::new(0.0, 0.0, width as f32, height as f32),
            0.0,
            &LinearGradient::two_stop(0.0, from, to),
        );
        renderer
            .render(&list, &DirtyRegions::new(), Core::WHITE)
            .map_err(|e| format!("{e:?}"))?;
        Ok(renderer.surface().clone())
    }

    /// J15: a shallow 700px ramp (20 levels) banded in ~35px runs before
    /// dithering; with the Bayer nudge the longest identical run on the
    /// middle row drops to single digits and the row still averages to
    /// the undithered ramp.
    #[test]
    fn shallow_ramp_bands_break_into_fine_dither() -> Result<(), String> {
        let surface = render_gradient(700, 40, Core::rgb(240, 240, 240), Core::rgb(220, 220, 220))?;
        let row: Vec<Core> = (0..700_u32)
            .map(|x| surface.pixel_at(x, 20).unwrap_or(Core::WHITE))
            .collect();
        let mut max_run = 1_u32;
        let mut run = 1_u32;
        for pair in row.windows(2) {
            if pair[0] == pair[1] {
                run += 1;
                max_run = max_run.max(run);
            } else {
                run = 1;
            }
        }
        assert!(
            max_run <= 8,
            "longest identical run on the dithered row is {max_run}px (want <= 8)"
        );
        // Local average still tracks the ramp: the middle pixel is near
        // the true midpoint grey (230) and both ends stay ordered.
        let mid = row[350];
        assert!(
            (228..=232).contains(&i32::from(mid.r)),
            "midpoint {} tracks the undithered ramp",
            mid.r
        );
        assert!(row[10].r > row[690].r, "ramp still descends left to right");
        // Deterministic: an identical render is bit-identical.
        let again = render_gradient(700, 40, Core::rgb(240, 240, 240), Core::rgb(220, 220, 220))?;
        for x in (0..700_u32).step_by(37) {
            assert_eq!(
                surface.pixel_at(x, 20),
                again.pixel_at(x, 20),
                "dither is deterministic at x={x}"
            );
        }
        Ok(())
    }

    /// J15: dithering must not touch flat fills — a constant ramp renders
    /// the constant colour at every interior pixel.
    #[test]
    fn flat_gradient_is_unchanged_by_dither() -> Result<(), String> {
        let surface = render_gradient(120, 40, Core::rgb(200, 210, 220), Core::rgb(200, 210, 220))?;
        for y in [5_u32, 20, 35] {
            for x in [5_u32, 60, 115] {
                assert_eq!(
                    surface.pixel_at(x, y),
                    Some(Core::rgb(200, 210, 220)),
                    "flat fill pixel ({x},{y})"
                );
            }
        }
        Ok(())
    }
}
