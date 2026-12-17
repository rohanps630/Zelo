//! Per-region repaint replay: clears one dirty region and replays the
//! whole paint command list clipped to it.

use zelo_core::{Color, Point, Rect};
use zelo_paint::{PaintCommand, PaintList};

use crate::gradient::draw_linear_gradient;
use crate::image::draw_image;
use crate::path::draw_path;
use crate::shadow::draw_box_shadow;
use crate::shapes::{draw_icon, draw_rounded_rect};
use crate::text::TextDraw;
use crate::{CpuRenderer, DrawContext};

impl CpuRenderer {
    /// Clears one physical clip region and replays the whole command list
    /// clipped to it (command iteration is cheap; rasterisation is not).
    pub(crate) fn repaint_region(
        &mut self,
        paint: &PaintList<'_>,
        active_clip: [u32; 4],
        clear_color: Color,
        scale: f32,
        full_box: [f32; 4],
    ) {
        self.clear_region(active_clip, clear_color);

        // Take the pooled stacks out for the loop and hand them back afterwards,
        // so rendering never allocates a fresh pair per frame.
        let mut clip_stack = std::mem::take(&mut self.clip_stack);
        clip_stack.clear();
        clip_stack.push((active_clip, full_box, 0.0_f32, full_box, 0.0_f32));
        let mut transform_stack = std::mem::take(&mut self.transform_stack);
        transform_stack.clear();
        transform_stack.push((Point::ZERO, 1.0_f32));

        for cmd in paint.commands() {
            let (current_clip, current_box, clip_radius, parent_box, parent_radius) = clip_stack
                .last()
                .copied()
                .unwrap_or((active_clip, full_box, 0.0, full_box, 0.0));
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
                clip_box2: parent_box,
                clip_radius2: parent_radius,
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
                    draw_rounded_rect(
                        &mut self.surface,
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
                PaintCommand::LinearGradient {
                    rect,
                    radius,
                    angle_degrees,
                    stops,
                } => {
                    let translated = Rect::new(
                        rect.x + offset.x,
                        rect.y + offset.y,
                        rect.width,
                        rect.height,
                    );
                    draw_linear_gradient(
                        &mut self.surface,
                        translated,
                        radius,
                        angle_degrees,
                        stops,
                        draw_ctx,
                    );
                }
                PaintCommand::Path { origin, path } => {
                    let (paths, masks) = self.resources.path_and_masks_mut();
                    if let Some(data) = paths.get(path) {
                        let translated = Point::new(origin.x + offset.x, origin.y + offset.y);
                        draw_path(&mut self.surface, masks, translated, path, data, draw_ctx);
                    }
                }
                PaintCommand::TextRun {
                    origin,
                    text,
                    font_size,
                    weight,
                    family,
                    font_style,
                    tabular_nums,
                    color,
                    frame,
                    wrap,
                    align,
                    center_vertical,
                    selection,
                    spans,
                    line_height,
                    letter_spacing,
                    text_overflow,
                    selection_color,
                    caret_color,
                } => {
                    let translated = Point::new(origin.x + offset.x, origin.y + offset.y);
                    let draw = TextDraw {
                        origin: translated,
                        text,
                        font_size,
                        weight,
                        family,
                        font_style,
                        tabular_nums,
                        color,
                        frame,
                        wrap,
                        align,
                        center_vertical,
                        selection,
                        spans,
                        line_height,
                        letter_spacing,
                        text_overflow,
                        selection_color,
                        caret_color,
                    };
                    self.resources.text_engine_mut().draw_text_run(
                        &mut self.surface,
                        &draw,
                        draw_ctx,
                    );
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
                    // T37a: the previous rounded box becomes the parent;
                    // coverage is the minimum over the two innermost.
                    let (next_box, next_radius, next_parent, next_parent_radius) = if r > 0.0 {
                        ([rx0, ry0, rx1, ry1], r, current_box, clip_radius)
                    } else {
                        (current_box, clip_radius, parent_box, parent_radius)
                    };
                    clip_stack.push((
                        [nx0, ny0, nx1, ny1],
                        next_box,
                        next_radius,
                        next_parent,
                        next_parent_radius,
                    ));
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
                    draw_icon(
                        &mut self.surface,
                        translated,
                        kind,
                        color,
                        draw_ctx,
                        &mut self.icon_cache,
                    );
                }
                PaintCommand::Image {
                    rect,
                    radius,
                    image,
                    fit,
                } => {
                    if let Some(data) = self.resources.images().get(image).cloned() {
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
    }
}
