//! Dirty-rect clipped CPU rasterizer backing both production windows and headless tests.

use std::convert::Infallible;

use zelo_core::{Color, Point, Rect};
use zelo_paint::{DirtyRegions, PaintCommand, PaintList, Renderer};

/// Pooled RGBA8 pixel surface used for zero-allocation steady-state CPU rendering.
#[derive(Debug, Clone)]
pub struct SurfaceBuffer {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl SurfaceBuffer {
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        let len = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        Self {
            width,
            height,
            pixels: vec![0; len],
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if self.width == width && self.height == height {
            return;
        }
        self.width = width;
        self.height = height;
        let len = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        self.pixels.resize(len, 0);
    }

    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    #[must_use]
    pub fn pixel_at(&self, x: u32, y: u32) -> Option<Color> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        Some(Color::rgba(
            *self.pixels.get(idx)?,
            *self.pixels.get(idx + 1)?,
            *self.pixels.get(idx + 2)?,
            *self.pixels.get(idx + 3)?,
        ))
    }

    fn blend_pixel(&mut self, x: u32, y: u32, src: Color, coverage: f32) {
        if x >= self.width || y >= self.height || coverage <= 0.0 {
            return;
        }
        let alpha = (f32::from(src.a) / 255.0) * coverage.clamp(0.0, 1.0);
        if alpha <= 0.0 {
            return;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        let Some(dst) = self.pixels.get_mut(idx..idx + 4) else {
            return;
        };
        if alpha >= 0.999 {
            dst[0] = src.r;
            dst[1] = src.g;
            dst[2] = src.b;
            dst[3] = 255;
        } else {
            let inv = 1.0 - alpha;
            dst[0] = (f32::from(src.r) * alpha + f32::from(dst[0]) * inv).round() as u8;
            dst[1] = (f32::from(src.g) * alpha + f32::from(dst[1]) * inv).round() as u8;
            dst[2] = (f32::from(src.b) * alpha + f32::from(dst[2]) * inv).round() as u8;
            dst[3] = (255.0 * alpha + f32::from(dst[3]) * inv).round() as u8;
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct DrawContext {
    scale: f32,
    opacity: f32,
    clip: [u32; 4],
}

/// CPU rasterizer implementing [`Renderer`] over a pooled [`SurfaceBuffer`].
#[derive(Debug)]
pub struct CpuRenderer {
    surface: SurfaceBuffer,
}

impl CpuRenderer {
    #[must_use]
    pub fn new(physical_width: u32, physical_height: u32) -> Self {
        Self {
            surface: SurfaceBuffer::new(physical_width, physical_height),
        }
    }

    pub fn resize(&mut self, physical_width: u32, physical_height: u32) {
        self.surface.resize(physical_width, physical_height);
    }

    #[must_use]
    pub fn surface(&self) -> &SurfaceBuffer {
        &self.surface
    }

    fn clear_region(&mut self, clip: [u32; 4], color: Color) {
        for y in clip[1]..clip[3] {
            for x in clip[0]..clip[2] {
                self.surface.blend_pixel(x, y, color, 1.0);
            }
        }
    }

    fn draw_rounded_rect(
        &mut self,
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
        let cx = rx0 + half_w;
        let cy = ry0 + half_h;
        let r = (radius * ctx.scale).clamp(0.0, half_w.min(half_h));
        let bw = (border_width * ctx.scale).max(0.0);

        for y in y0..y1 {
            let py = (y as f32) + 0.5;
            for x in x0..x1 {
                let px = (x as f32) + 0.5;
                let qx = (px - cx).abs() - (half_w - r);
                let qy = (py - cy).abs() - (half_h - r);
                let dist = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
                let outer_cov = (0.5 - dist).clamp(0.0, 1.0) * ctx.opacity;
                if outer_cov <= 0.0 {
                    continue;
                }

                if bw > 0.0 && border_color.a > 0 {
                    let inner_cov = (0.5 - (dist + bw)).clamp(0.0, 1.0) * ctx.opacity;
                    if fill.a > 0 && inner_cov > 0.0 {
                        self.surface.blend_pixel(x, y, fill, inner_cov);
                    }
                    let border_cov = (outer_cov - inner_cov).max(0.0);
                    if border_cov > 0.0 {
                        self.surface.blend_pixel(x, y, border_color, border_cov);
                    }
                } else if fill.a > 0 {
                    self.surface.blend_pixel(x, y, fill, outer_cov);
                }
            }
        }
    }

    /// Crisp built-in 5x7 bitmap fallback renderer for deterministic CI/headless text
    /// until `parley` + `skrifa` -> `zeno` glyph atlas is enabled.
    fn draw_text_run(
        &mut self,
        origin: Point,
        text: &str,
        color: Color,
        glyph_scale: f32,
        ctx: DrawContext,
    ) {
        let px_step = (glyph_scale * ctx.scale).round().max(1.0) as u32;
        let mut pen_x = (origin.x * ctx.scale).round().max(0.0) as u32;
        let base_y = (origin.y * ctx.scale).round().max(0.0) as u32;

        for ch in text.chars() {
            if ch == ' ' {
                pen_x = pen_x.saturating_add(4 * px_step);
                continue;
            }
            let bitmap = fallback_glyph_5x7(ch.to_ascii_uppercase());
            for (row_idx, &row_bits) in bitmap.iter().enumerate() {
                for col_idx in 0..5u32 {
                    if (row_bits >> (4 - col_idx)) & 1 == 1 {
                        let gx = pen_x.saturating_add(col_idx * px_step);
                        let gy = base_y.saturating_add((row_idx as u32) * px_step);
                        for dy in 0..px_step {
                            for dx in 0..px_step {
                                let px = gx.saturating_add(dx);
                                let py = gy.saturating_add(dy);
                                if px >= ctx.clip[0]
                                    && px < ctx.clip[2]
                                    && py >= ctx.clip[1]
                                    && py < ctx.clip[3]
                                {
                                    self.surface.blend_pixel(px, py, color, ctx.opacity);
                                }
                            }
                        }
                    }
                }
            }
            pen_x = pen_x.saturating_add(6 * px_step);
        }
    }
}

fn fallback_glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        _ => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
    }
}

impl Renderer for CpuRenderer {
    type Error = Infallible;

    fn render(
        &mut self,
        paint: &PaintList<'_>,
        dirty: &DirtyRegions,
        clear_color: Color,
    ) -> Result<(), Self::Error> {
        let scale = paint.scale_factor();
        let full_clip = [0, 0, self.surface.width(), self.surface.height()];

        let active_clip = if dirty.is_empty() {
            full_clip
        } else {
            let b = dirty.bounding_rect();
            [
                ((b.x * scale).floor().max(0.0) as u32).min(full_clip[2]),
                ((b.y * scale).floor().max(0.0) as u32).min(full_clip[3]),
                ((b.right() * scale).ceil().max(0.0) as u32).min(full_clip[2]),
                ((b.bottom() * scale).ceil().max(0.0) as u32).min(full_clip[3]),
            ]
        };

        self.clear_region(active_clip, clear_color);

        let mut clip_stack = vec![active_clip];
        let mut transform_stack = vec![(Point::ZERO, 1.0_f32)];

        for cmd in paint.commands() {
            let current_clip = clip_stack.last().copied().unwrap_or(active_clip);
            let (offset, opacity) = transform_stack
                .last()
                .copied()
                .unwrap_or((Point::ZERO, 1.0));
            let draw_ctx = DrawContext {
                scale,
                opacity,
                clip: current_clip,
            };

            match *cmd {
                PaintCommand::RoundedRect {
                    rect,
                    radius,
                    fill,
                    border_width,
                    border_color,
                } => {
                    let translated = Rect::new(
                        rect.x + offset.x,
                        rect.y + offset.y,
                        rect.width,
                        rect.height,
                    );
                    self.draw_rounded_rect(
                        translated,
                        radius,
                        fill,
                        border_width,
                        border_color,
                        draw_ctx,
                    );
                }
                PaintCommand::TextRun {
                    origin,
                    text,
                    color,
                    scale: glyph_scale,
                } => {
                    let translated = Point::new(origin.x + offset.x, origin.y + offset.y);
                    self.draw_text_run(translated, text, color, glyph_scale, draw_ctx);
                }
                PaintCommand::PushClip { rect, .. } => {
                    let nx0 = (((rect.x + offset.x) * scale).floor().max(0.0) as u32)
                        .max(current_clip[0]);
                    let ny0 = (((rect.y + offset.y) * scale).floor().max(0.0) as u32)
                        .max(current_clip[1]);
                    let nx1 = (((rect.right() + offset.x) * scale).ceil().max(0.0) as u32)
                        .min(current_clip[2]);
                    let ny1 = (((rect.bottom() + offset.y) * scale).ceil().max(0.0) as u32)
                        .min(current_clip[3]);
                    clip_stack.push([nx0, ny0, nx1, ny1]);
                }
                PaintCommand::PopClip => {
                    if clip_stack.len() > 1 {
                        clip_stack.pop();
                    }
                }
                PaintCommand::PushTransform {
                    offset: delta,
                    opacity: alpha,
                } => {
                    transform_stack.push((
                        Point::new(offset.x + delta.x, offset.y + delta.y),
                        opacity * alpha,
                    ));
                }
                PaintCommand::PopTransform => {
                    if transform_stack.len() > 1 {
                        transform_stack.pop();
                    }
                }
                PaintCommand::ExternalSurface { .. } => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zelo_paint::PaintArena;

    #[test]
    fn cpu_renderer_draws_rounded_rect_and_text_run() {
        let mut renderer = CpuRenderer::new(128, 64);
        let mut paint_arena = PaintArena::new();
        let mut list = paint_arena.begin_frame(1.0);
        list.push_rounded_rect(
            Rect::new(8.0, 8.0, 112.0, 48.0),
            6.0,
            Color::rgb(40, 120, 240),
            0.0,
            Color::TRANSPARENT,
        );
        list.push_text_run(Point::new(16.0, 16.0), "ZELO", Color::WHITE, 2.0);

        let dirty = DirtyRegions::new();
        assert_eq!(
            renderer.render(&list, &dirty, Color::rgb(20, 20, 24)),
            Ok(())
        );
        assert_eq!(renderer.surface().pixel_at(16, 16), Some(Color::WHITE));
        assert_eq!(
            renderer.surface().pixel_at(2, 2),
            Some(Color::rgb(20, 20, 24))
        );
    }
}
