//! Analytic rounded-rect elevation and rounded clip coverage.
//!
//! Both effects come from one signed-distance function, so a frame never runs a
//! separate blur pass: the Gaussian falloff is approximated in closed form and
//! each pixel is touched at most once, at any device-pixel ratio.

use zelo_core::{BoxShadow, Rect};

use crate::{DrawContext, SurfaceBuffer};

/// Signed distance from `(px, py)` to a rounded box (`< 0` inside, `> 0` outside).
pub(crate) fn rounded_box_distance(
    px: f32,
    py: f32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
) -> f32 {
    let center_x = (x0 + x1) * 0.5;
    let center_y = (y0 + y1) * 0.5;
    let half_w = ((x1 - x0) * 0.5).max(0.0);
    let half_h = ((y1 - y0) * 0.5).max(0.0);
    let r = radius.clamp(0.0, half_w.min(half_h));
    let qx = (px - center_x).abs() - (half_w - r);
    let qy = (py - center_y).abs() - (half_h - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

impl DrawContext {
    /// Coverage of the active clip at pixel `(x, y)`, honouring its corner radius.
    ///
    /// A square clip costs one branch; only rounded containers pay for the
    /// distance evaluation, so clipped children never bleed square corners.
    pub(crate) fn clip_coverage(&self, x: u32, y: u32) -> f32 {
        if self.clip_radius <= 0.0 {
            return 1.0;
        }
        let distance = rounded_box_distance(
            x as f32 + 0.5,
            y as f32 + 0.5,
            self.clip_box[0],
            self.clip_box[1],
            self.clip_box[2],
            self.clip_box[3],
            self.clip_radius,
        );
        (0.5 - distance).clamp(0.0, 1.0)
    }
}

/// Rasterizes one analytic drop shadow behind `rect`, clipped to the active clip.
///
/// The falloff is a squared smoothstep over the blur band, which tracks a
/// Gaussian's `erfc` profile closely while staying a handful of instructions
/// per pixel: zero full-screen passes, crisp at 1x, 1.5x, and 2x.
pub(crate) fn draw_box_shadow(
    surface: &mut SurfaceBuffer,
    rect: Rect,
    radius: f32,
    shadow: BoxShadow,
    ctx: DrawContext,
) {
    if shadow.color.a == 0 || ctx.opacity <= 0.0 || rect.is_empty() {
        return;
    }

    let scale = ctx.scale.max(1.0);
    let blur = (shadow.blur * scale).max(0.5);
    let spread = shadow.spread * scale;
    let x0 = (rect.x + shadow.offset_x) * scale - spread;
    let y0 = (rect.y + shadow.offset_y) * scale - spread;
    let x1 = (rect.right() + shadow.offset_x) * scale + spread;
    let y1 = (rect.bottom() + shadow.offset_y) * scale + spread;
    let radius = (radius * scale + spread).max(0.0);

    let px0 = ((x0 - blur).floor().max(0.0) as u32).max(ctx.clip[0]);
    let py0 = ((y0 - blur).floor().max(0.0) as u32).max(ctx.clip[1]);
    let px1 = ((x1 + blur).ceil().max(0.0) as u32).min(ctx.clip[2]);
    let py1 = ((y1 + blur).ceil().max(0.0) as u32).min(ctx.clip[3]);
    if px0 >= px1 || py0 >= py1 {
        return;
    }

    for y in py0..py1 {
        for x in px0..px1 {
            let clipped = ctx.clip_coverage(x, y);
            if clipped <= 0.0 {
                continue;
            }
            let distance =
                rounded_box_distance(x as f32 + 0.5, y as f32 + 0.5, x0, y0, x1, y1, radius);
            let t = ((distance + blur) / (2.0 * blur)).clamp(0.0, 1.0);
            let smooth = 1.0 - t;
            let falloff = smooth * smooth * (3.0 - 2.0 * smooth);
            let coverage = falloff * falloff * ctx.opacity * clipped;
            if coverage > 0.0 {
                surface.blend_pixel(x, y, shadow.color, coverage);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zelo_core::Color;

    fn square_clip() -> DrawContext {
        DrawContext {
            scale: 1.0,
            opacity: 1.0,
            clip: [0, 0, 160, 120],
            clip_box: [0.0, 0.0, 160.0, 120.0],
            clip_radius: 0.0,
        }
    }

    /// Alpha of a pixel once only a shadow was painted over a transparent buffer.
    fn shadow_alpha(surface: &SurfaceBuffer, x: u32, y: u32) -> u8 {
        surface.pixel_at(x, y).map_or(0, |px| px.a)
    }

    #[test]
    fn analytic_shadow_fades_outside_the_box_and_never_leaks_far() {
        let mut surface = SurfaceBuffer::new(160, 120);
        let rect = Rect::new(40.0, 20.0, 80.0, 40.0);
        let shadow = BoxShadow::new(0.0, 8.0, 10.0, 0.0, Color::BLACK);
        draw_box_shadow(&mut surface, rect, 8.0, shadow, square_clip());

        // Under the surface the shadow is solid; a few pixels below it is soft.
        let solid = shadow_alpha(&surface, 80, 45);
        let soft = shadow_alpha(&surface, 80, 64);
        assert!(solid > 200, "solid shadow under the box: {solid}");
        assert!(soft > 0, "the blur band reaches past the box: {soft}");
        assert!(soft < solid, "the shadow fades away from the box");

        // Beyond the blur band the framebuffer is untouched.
        assert_eq!(shadow_alpha(&surface, 2, 2), 0);
        assert_eq!(shadow_alpha(&surface, 80, 100), 0);
        assert_eq!(shadow_alpha(&surface, 150, 45), 0);
    }

    #[test]
    fn shadow_respects_the_clip_and_its_scale() {
        let mut surface = SurfaceBuffer::new(160, 120);
        let rect = Rect::new(40.0, 20.0, 80.0, 40.0);
        let shadow = BoxShadow::new(0.0, 6.0, 12.0, 0.0, Color::BLACK);
        let mut ctx = square_clip();
        // Clip the shadow band away from the right half of the box.
        ctx.clip = [0, 0, 100, 120];
        draw_box_shadow(&mut surface, rect, 8.0, shadow, ctx);
        assert!(shadow_alpha(&surface, 60, 64) > 0);
        assert_eq!(
            shadow_alpha(&surface, 110, 64),
            0,
            "nothing paints past the clip"
        );

        // A doubled DPR shadow covers twice the pixels without extra passes.
        let mut dense = SurfaceBuffer::new(320, 240);
        let mut dense_ctx = square_clip();
        dense_ctx.scale = 2.0;
        dense_ctx.clip = [0, 0, 320, 240];
        draw_box_shadow(&mut dense, rect, 8.0, shadow, dense_ctx);
        assert!(shadow_alpha(&dense, 160, 128) > 0);
        assert_eq!(shadow_alpha(&dense, 4, 4), 0);
    }

    #[test]
    fn rounded_clip_removes_square_corners() {
        let ctx = DrawContext {
            scale: 1.0,
            opacity: 1.0,
            clip: [20, 20, 100, 60],
            clip_box: [20.0, 20.0, 100.0, 60.0],
            clip_radius: 12.0,
        };
        assert_eq!(
            ctx.clip_coverage(60, 40),
            1.0,
            "the centre stays fully covered"
        );
        assert_eq!(ctx.clip_coverage(21, 21), 0.0, "the corner is clipped away");
        assert_eq!(
            ctx.clip_coverage(99, 59),
            0.0,
            "the far corner is clipped away"
        );

        // A dirty rect slicing through the interior keeps full coverage at its edge.
        let dirty_slice = DrawContext {
            clip: [40, 20, 80, 60],
            ..ctx
        };
        assert_eq!(dirty_slice.clip_coverage(41, 21), 1.0);

        let square = DrawContext {
            clip_radius: 0.0,
            ..ctx
        };
        assert_eq!(
            square.clip_coverage(21, 21),
            1.0,
            "square clips keep their corners"
        );
    }
}
