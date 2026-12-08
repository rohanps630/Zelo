//! Dirty-rect clipped CPU rasterizer backing both production windows and headless tests.

pub mod image;
mod shadow;
pub mod text;

#[cfg(test)]
mod tests;

use std::convert::Infallible;
use std::sync::Arc;

use zelo_core::{Color, IconKind, ImageId, ImageStore, Point, Rect};
use zelo_paint::{DirtyRegions, PaintCommand, PaintList, Renderer};
use zeno::{Cap, Command, Format, Join, Mask, Origin, Stroke, Style, Vector};

use crate::image::{decode_png, draw_image};
use crate::shadow::draw_box_shadow;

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
    /// Un-intersected rounded clip rect in physical pixels (never shrunk by dirty rects).
    pub(crate) clip_box: [f32; 4],
    /// Corner radius of the active clip in physical pixels (0 = square clip).
    pub(crate) clip_radius: f32,
}

/// CPU rasterizer implementing [`Renderer`] over a pooled [`SurfaceBuffer`] and [`TextEngine`].
#[derive(Debug)]
pub struct CpuRenderer {
    surface: SurfaceBuffer,
    text: TextEngine,
    images: ImageStore,
    /// Reused clip stack, so a frame never allocates one per render.
    clip_stack: Vec<([u32; 4], [f32; 4], f32)>,
    /// Reused transform stack for the same reason.
    transform_stack: Vec<(Point, f32)>,
}

impl CpuRenderer {
    #[must_use]
    pub fn new(physical_width: u32, physical_height: u32) -> Self {
        Self {
            surface: SurfaceBuffer::new(physical_width, physical_height),
            text: TextEngine::new(),
            images: ImageStore::new(),
            clip_stack: Vec::new(),
            transform_stack: Vec::new(),
        }
    }

    #[must_use]
    pub fn images(&self) -> &ImageStore {
        &self.images
    }

    #[must_use]
    pub fn images_mut(&mut self) -> &mut ImageStore {
        &mut self.images
    }

    /// Uploads raw RGBA8 pixels into the renderer's texture store.
    pub fn insert_image_rgba(
        &mut self,
        width: u32,
        height: u32,
        pixels: impl Into<Arc<[u8]>>,
    ) -> Option<ImageId> {
        self.images.insert_rgba(width, height, pixels)
    }

    /// Decodes a PNG byte slice and uploads it into the renderer's texture store.
    pub fn insert_image_png(&mut self, bytes: &[u8]) -> Result<ImageId, String> {
        let (width, height, rgba) = decode_png(bytes)?;
        self.images
            .insert_rgba(width, height, rgba)
            .ok_or_else(|| "decoded PNG had invalid dimensions".to_owned())
    }

    /// Capacities of the reused clip and transform stacks.
    ///
    /// A frame that keeps repainting the same tree never grows these, which is
    /// how the perf budget proves the paint path allocates nothing.
    #[must_use]
    pub fn scratch_capacity(&self) -> (usize, usize) {
        (self.clip_stack.capacity(), self.transform_stack.capacity())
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

    /// Disjoint mutable access to both the text engine and image store.
    #[must_use]
    pub fn text_and_images_mut(&mut self) -> (&mut TextEngine, &mut ImageStore) {
        (&mut self.text, &mut self.images)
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
                // Rounded containers clip their children to their own corners.
                let clipped = ctx.clip_coverage(x, y);
                if clipped <= 0.0 {
                    continue;
                }

                if bw > 0.0 && border_color.a > 0 {
                    let inner_cov = (0.5 - (dist + bw)).clamp(0.0, 1.0) * ctx.opacity;
                    if fill.a > 0 && inner_cov > 0.0 {
                        self.surface.blend_pixel(x, y, fill, inner_cov * clipped);
                    }
                    let border_cov = (outer_cov - inner_cov).max(0.0);
                    if border_cov > 0.0 {
                        self.surface
                            .blend_pixel(x, y, border_color, border_cov * clipped);
                    }
                } else if fill.a > 0 {
                    self.surface.blend_pixel(x, y, fill, outer_cov * clipped);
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
            IconKind::Close => vec![
                Command::MoveTo(Vector::new(w * 0.28, h * 0.28)),
                Command::LineTo(Vector::new(w * 0.72, h * 0.72)),
                Command::MoveTo(Vector::new(w * 0.72, h * 0.28)),
                Command::LineTo(Vector::new(w * 0.28, h * 0.72)),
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
                let coverage = (f32::from(alpha_u8) / 255.0)
                    * ctx.opacity
                    * ctx.clip_coverage(px as u32, py as u32);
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

        let full_box = [
            0.0_f32,
            0.0_f32,
            self.surface.width() as f32,
            self.surface.height() as f32,
        ];
        // Take the pooled stacks out for the loop and hand them back afterwards,
        // so rendering never allocates a fresh pair per frame.
        let mut clip_stack = std::mem::take(&mut self.clip_stack);
        clip_stack.clear();
        clip_stack.push((active_clip, full_box, 0.0_f32));
        let mut transform_stack = std::mem::take(&mut self.transform_stack);
        transform_stack.clear();
        transform_stack.push((Point::ZERO, 1.0_f32));

        for cmd in paint.commands() {
            let (current_clip, current_box, clip_radius) =
                clip_stack
                    .last()
                    .copied()
                    .unwrap_or((active_clip, full_box, 0.0));
            let (offset, opacity) = transform_stack
                .last()
                .copied()
                .unwrap_or((Point::ZERO, 1.0));
            let draw_ctx = DrawContext {
                scale,
                opacity,
                clip: current_clip,
                clip_box: current_box,
                clip_radius,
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
                PaintCommand::BoxShadow {
                    rect,
                    radius,
                    shadow,
                } => {
                    let translated = Rect::new(
                        rect.x + offset.x,
                        rect.y + offset.y,
                        rect.width,
                        rect.height,
                    );
                    draw_box_shadow(&mut self.surface, translated, radius, shadow, draw_ctx);
                }
                PaintCommand::TextRun {
                    origin,
                    text,
                    font_size,
                    weight,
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
                        weight,
                        color,
                        frame,
                        wrap,
                        align,
                        center_vertical,
                        selection,
                    };
                    self.text.draw_text_run(&mut self.surface, &draw, draw_ctx);
                }
                PaintCommand::PushClip { rect, radius } => {
                    let rx0 = (rect.x + offset.x) * scale;
                    let ry0 = (rect.y + offset.y) * scale;
                    let rx1 = (rect.right() + offset.x) * scale;
                    let ry1 = (rect.bottom() + offset.y) * scale;
                    let nx0 = (rx0.floor().max(0.0) as u32).max(current_clip[0]);
                    let ny0 = (ry0.floor().max(0.0) as u32).max(current_clip[1]);
                    let nx1 = (rx1.ceil().max(0.0) as u32).min(current_clip[2]);
                    let ny1 = (ry1.ceil().max(0.0) as u32).min(current_clip[3]);
                    let r = (radius * scale).max(0.0);
                    let (next_box, next_radius) = if r > 0.0 {
                        ([rx0, ry0, rx1, ry1], r)
                    } else {
                        (current_box, clip_radius)
                    };
                    clip_stack.push(([nx0, ny0, nx1, ny1], next_box, next_radius));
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
                PaintCommand::Image {
                    rect,
                    radius,
                    image,
                    fit,
                } => {
                    if let Some(data) = self.images.get(image).cloned() {
                        let translated = Rect::new(
                            rect.x + offset.x,
                            rect.y + offset.y,
                            rect.width,
                            rect.height,
                        );
                        draw_image(&mut self.surface, translated, radius, &data, fit, draw_ctx);
                    }
                }
                PaintCommand::ExternalSurface { .. } => {}
            }
        }
        self.clip_stack = clip_stack;
        self.transform_stack = transform_stack;
        Ok(())
    }
}
