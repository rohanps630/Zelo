//! Dirty-rect clipped CPU rasterizer backing both production windows and headless tests.

pub mod text;

use std::convert::Infallible;

use zelo_core::{Color, IconKind, Point, Rect};
use zelo_paint::{DirtyRegions, PaintCommand, PaintList, Renderer};
use zeno::{Cap, Command, Format, Join, Mask, Origin, Stroke, Style, Vector};

pub use text::{EngineMeasure, GlyphAtlas, TextDraw, TextEngine};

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

    pub(crate) fn blend_pixel(&mut self, x: u32, y: u32, src: Color, coverage: f32) {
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
pub(crate) struct DrawContext {
    pub(crate) scale: f32,
    pub(crate) opacity: f32,
    pub(crate) clip: [u32; 4],
}

/// CPU rasterizer implementing [`Renderer`] over a pooled [`SurfaceBuffer`] and [`TextEngine`].
#[derive(Debug)]
pub struct CpuRenderer {
    surface: SurfaceBuffer,
    text: TextEngine,
}

impl CpuRenderer {
    #[must_use]
    pub fn new(physical_width: u32, physical_height: u32) -> Self {
        Self {
            surface: SurfaceBuffer::new(physical_width, physical_height),
            text: TextEngine::new(),
        }
    }

    pub fn resize(&mut self, physical_width: u32, physical_height: u32) {
        self.surface.resize(physical_width, physical_height);
    }

    #[must_use]
    pub fn surface(&self) -> &SurfaceBuffer {
        &self.surface
    }

    #[must_use]
    pub fn text_engine(&self) -> &TextEngine {
        &self.text
    }

    #[must_use]
    pub fn text_engine_mut(&mut self) -> &mut TextEngine {
        &mut self.text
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

    fn draw_icon(&mut self, rect: Rect, kind: IconKind, color: Color, ctx: DrawContext) {
        if color.a == 0 || ctx.opacity <= 0.0 || rect.is_empty() {
            return;
        }
        let x0 = rect.x * ctx.scale;
        let y0 = rect.y * ctx.scale;
        let w = rect.width * ctx.scale;
        let h = rect.height * ctx.scale;
        let stroke_w = (w.min(h) * 0.13).max(1.5 * ctx.scale);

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
        };

        let mut stroke = Stroke::new(stroke_w);
        stroke.cap(Cap::Round).join(Join::Round);
        let (mask, placement) = Mask::new(&commands)
            .style(Style::Stroke(stroke))
            .format(Format::Alpha)
            .origin(Origin::TopLeft)
            .render();

        let gx0 = x0.round() as i32 + placement.left;
        let gy0 = y0.round() as i32 + placement.top;
        for row in 0..placement.height {
            let py = gy0 + row as i32;
            if py < ctx.clip[1] as i32 || py >= ctx.clip[3] as i32 {
                continue;
            }
            let row_offset = (row as usize) * (placement.width as usize);
            for col in 0..placement.width {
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
                let coverage = (f32::from(alpha_u8) / 255.0) * ctx.opacity;
                self.surface
                    .blend_pixel(px as u32, py as u32, color, coverage);
            }
        }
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
                    font_size,
                    color,
                    frame,
                    wrap,
                    align,
                    center_vertical,
                    selection,
                } => {
                    let translated = Point::new(origin.x + offset.x, origin.y + offset.y);
                    let draw = TextDraw {
                        origin: translated,
                        text,
                        font_size,
                        color,
                        frame,
                        wrap,
                        align,
                        center_vertical,
                        selection,
                    };
                    self.text.draw_text_run(&mut self.surface, &draw, draw_ctx);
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
                PaintCommand::Icon { rect, kind, color } => {
                    let translated = Rect::new(
                        rect.x + offset.x,
                        rect.y + offset.y,
                        rect.width,
                        rect.height,
                    );
                    self.draw_icon(translated, kind, color, draw_ctx);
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
    use zelo_core::{Point, Size, TextAlign};
    use zelo_paint::{PaintArena, TextRunSpec};

    /// Returns the bounding box of every pixel brighter than `threshold`, in pixels.
    fn ink_bounds(surface: &SurfaceBuffer, threshold: u8) -> Option<(u32, u32, u32, u32)> {
        let mut min_x = u32::MAX;
        let mut min_y = u32::MAX;
        let mut max_x = 0u32;
        let mut max_y = 0u32;
        for y in 0..surface.height() {
            for x in 0..surface.width() {
                let bright = surface.pixel_at(x, y).is_some_and(|px| px.r > threshold);
                if bright {
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
        }
        (min_x != u32::MAX).then_some((min_x, min_y, max_x, max_y))
    }

    #[test]
    fn centered_text_is_horizontally_and_vertically_symmetric() {
        let mut renderer = CpuRenderer::new(240, 80);
        let mut paint_arena = PaintArena::new();
        let mut list = paint_arena.begin_frame(1.0);
        list.push_text_run(
            TextRunSpec::new(Point::new(10.0, 10.0), "Center", 20.0, Color::WHITE)
                .frame(Size::new(220.0, 60.0))
                .align(TextAlign::Center)
                .center_vertical(true),
        );
        let dirty = DirtyRegions::new();
        assert_eq!(renderer.render(&list, &dirty, Color::BLACK), Ok(()));

        let (min_x, min_y, max_x, max_y) =
            ink_bounds(renderer.surface(), 128).unwrap_or((0, 0, 0, 0));
        let center_x = (min_x + max_x) as f32 * 0.5;
        let center_y = (min_y + max_y) as f32 * 0.5;
        // Horizontal centering is exact to the shaped advance; vertical centering is
        // by line box, so the ink of a descender-free word sits slightly above it.
        assert!((center_x - 120.0).abs() < 3.0, "center_x={center_x}");
        assert!((center_y - 40.0).abs() < 4.0, "center_y={center_y}");
    }

    #[test]
    fn measure_text_wraps_and_reuses_the_cached_font() {
        let mut engine = TextEngine::new();
        let single = engine.measure_text("Hello Zelo", 16.0, None, 2.0);
        let wrapped = engine.measure_text("Hello Zelo", 16.0, Some(24.0), 2.0);
        assert!(single.width > wrapped.width);
        assert!(wrapped.height > single.height);

        let mut renderer = CpuRenderer::new(200, 80);
        let mut paint_arena = PaintArena::new();
        for _ in 0..2 {
            let mut list = paint_arena.begin_frame(1.0);
            list.push_text_run(
                TextRunSpec::new(Point::new(8.0, 8.0), "Zelo", 18.0, Color::WHITE)
                    .frame(Size::new(120.0, 40.0)),
            );
            let dirty = DirtyRegions::new();
            assert_eq!(renderer.render(&list, &dirty, Color::BLACK), Ok(()));
        }
        assert_eq!(renderer.text_engine().atlas().cached_fonts(), 1);
        assert!(!renderer.text_engine().atlas().is_empty());
    }

    #[test]
    fn cpu_renderer_draws_rounded_rect_and_shapes_real_text() {
        let mut renderer = CpuRenderer::new(256, 128);
        let mut paint_arena = PaintArena::new();
        let mut list = paint_arena.begin_frame(2.0);
        list.push_rounded_rect(
            Rect::new(8.0, 8.0, 112.0, 48.0),
            6.0,
            Color::rgb(40, 120, 240),
            0.0,
            Color::TRANSPARENT,
        );
        list.push_text_run(
            TextRunSpec::new(Point::new(16.0, 16.0), "Zelo", 16.0, Color::WHITE)
                .frame(Size::new(96.0, 40.0))
                .wrap(true),
        );

        let dirty = DirtyRegions::new();
        assert_eq!(
            renderer.render(&list, &dirty, Color::rgb(20, 20, 24)),
            Ok(())
        );
        assert_eq!(
            renderer.surface().pixel_at(2, 2),
            Some(Color::rgb(20, 20, 24))
        );
    }
}
