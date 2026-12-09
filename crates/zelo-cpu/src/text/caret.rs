//! Caret and selection highlighting positioned by the shared Parley layout.

use zelo_core::{Color, FontWeight};

use super::{TextDraw, TextEngine};
use crate::{DrawContext, SurfaceBuffer};

impl TextEngine {
    /// Fills a selection highlight (`start < end`) or exact Parley-positioned caret (`start == end`).
    pub(super) fn fill_selection(
        &mut self,
        surface: &mut SurfaceBuffer,
        draw: &TextDraw<'_>,
        layout: &parley::Layout<[u8; 4]>,
        range: (usize, usize),
        origin_y: f64,
        ctx: DrawContext,
    ) {
        let scale = ctx.scale.max(1.0);
        let (start, end) = (range.0.min(range.1), range.0.max(range.1));
        if start > draw.text.len() || end > draw.text.len() {
            return;
        }
        if !draw.text.is_char_boundary(start) || !draw.text.is_char_boundary(end) {
            return;
        }

        if start == end {
            let caret_color = if draw.color.relative_luminance() > 0.3 {
                Color::rgb(110, 168, 254)
            } else {
                Color::rgb(26, 86, 210)
            };
            let caret_w = (2.0 * scale).round().max(1.0) as i64;
            if draw.text.is_empty() {
                let top = origin_y;
                let height = f64::from((draw.font_size * 1.32) * scale);
                let x0 = (f64::from(draw.origin.x) * f64::from(scale)).round() as i64;
                let x1 = x0 + caret_w;
                let y0 = top.round() as i64;
                let y1 = (top + height).round() as i64;
                for py in y0.max(i64::from(ctx.clip[1]))..y1.min(i64::from(ctx.clip[3])) {
                    for px in x0.max(i64::from(ctx.clip[0]))..x1.min(i64::from(ctx.clip[2])) {
                        surface.blend_pixel(
                            px as u32,
                            py as u32,
                            caret_color,
                            ctx.opacity * ctx.clip_coverage(px as u32, py as u32),
                        );
                    }
                }
                return;
            }
            let mut target_line = None;
            for line in layout.lines() {
                let line_range = line.text_range();
                let line_end = line_range.end;
                if start >= line_range.start && start <= line_end {
                    target_line = Some((line_range, *line.metrics()));
                    if start < line_end {
                        break;
                    }
                }
            }
            let Some((line_range, metrics)) = target_line else {
                return;
            };
            let line_slice = &draw.text[line_range.start..line_range.end];
            let trailing_newline = start == line_range.end && line_slice.ends_with('\n');
            let rel = start.saturating_sub(line_range.start);
            let prefix = if trailing_newline {
                0.0
            } else {
                self.measure_prefix(
                    line_slice,
                    rel,
                    draw.font_size,
                    draw.weight,
                    draw.family,
                    scale,
                )
            };
            let height = f64::from(metrics.line_height.max(metrics.ascent + metrics.descent));
            let top = origin_y
                + f64::from(metrics.baseline - metrics.ascent)
                + if trailing_newline { height } else { 0.0 };
            let x0 = (f64::from(draw.origin.x) * f64::from(scale) + prefix).round() as i64;
            let x1 = x0 + caret_w;
            let y0 = top.round() as i64;
            let y1 = (top + height).round() as i64;
            for py in y0.max(i64::from(ctx.clip[1]))..y1.min(i64::from(ctx.clip[3])) {
                for px in x0.max(i64::from(ctx.clip[0]))..x1.min(i64::from(ctx.clip[2])) {
                    surface.blend_pixel(
                        px as u32,
                        py as u32,
                        caret_color,
                        ctx.opacity * ctx.clip_coverage(px as u32, py as u32),
                    );
                }
            }
            return;
        }

        let color = Color::rgba(110, 168, 254, 140);
        for line in layout.lines() {
            let line_range = line.text_range();
            let line_start = start.max(line_range.start);
            let line_end = end.min(line_range.end);
            if line_start >= line_end {
                continue;
            }
            let line_slice = &draw.text[line_range.start..line_range.end];
            let prefix_start = self.measure_prefix(
                line_slice,
                line_start - line_range.start,
                draw.font_size,
                draw.weight,
                draw.family,
                scale,
            );
            let prefix_end = self.measure_prefix(
                line_slice,
                line_end - line_range.start,
                draw.font_size,
                draw.weight,
                draw.family,
                scale,
            );
            let metrics = line.metrics();
            let top = origin_y + f64::from(metrics.baseline - metrics.ascent);
            let height = f64::from(metrics.line_height.max(metrics.ascent + metrics.descent));

            let x0 = (f64::from(draw.origin.x) * f64::from(scale) + prefix_start).round() as i64;
            let x1 = (f64::from(draw.origin.x) * f64::from(scale) + prefix_end).round() as i64;
            let y0 = top.round() as i64;
            let y1 = (top + height).round() as i64;
            if x1 <= x0 || y1 <= y0 {
                continue;
            }

            for py in y0.max(i64::from(ctx.clip[1]))..y1.min(i64::from(ctx.clip[3])) {
                for px in x0.max(i64::from(ctx.clip[0]))..x1.min(i64::from(ctx.clip[2])) {
                    surface.blend_pixel(
                        px as u32,
                        py as u32,
                        color,
                        ctx.clip_coverage(px as u32, py as u32),
                    );
                }
            }
        }
    }

    /// Width of `text[..len]` in physical pixels, shaped with the same style.
    pub(super) fn measure_prefix(
        &mut self,
        text: &str,
        len: usize,
        font_size: f32,
        weight: FontWeight,
        family: zelo_core::FontFamily,
        scale: f32,
    ) -> f64 {
        if len == 0 || !text.is_char_boundary(len) {
            return 0.0;
        }
        let layout = self.build_layout(&text[..len], font_size, weight, family, scale, None, &[]);
        f64::from(layout.width())
    }
}
