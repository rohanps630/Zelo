//! Command walk and GPU encoding for [`GpuRenderer`](super::GpuRenderer).

use super::masks::{path_bounds, shifted_path};
use super::*;

/// Stable cache key for one fallback command's rasterized mask.
fn command_key(
    tag: u8,
    scale: f32,
    fill: impl FnOnce(&mut std::collections::hash_map::DefaultHasher),
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    tag.hash(&mut hasher);
    scale.to_bits().hash(&mut hasher);
    fill(&mut hasher);
    hasher.finish()
}

impl GpuRenderer {
    pub(crate) fn render_inner(
        &mut self,
        paint: &PaintList<'_>,
        dirty: &DirtyRegions,
        clear_color: Color,
    ) -> Result<(), String> {
        // Direct-present mode: adopt the presenter's device on first use
        // (populated at window creation, before the first frame).
        self.adopt_shared();
        if self.device.is_none() {
            // Share this renderer's resources with the fallback face so
            // images, paths, and fonts registered through the runtime are
            // visible to it (swapped back out after the frame).
            let shared = std::mem::take(&mut self.resources);
            let spare = self.fallback.take_resources();
            self.fallback.install_resources(shared);
            // The CPU fallback's error type is `Infallible` today; match it
            // exhaustively so a future fallible backend fails to compile
            // here instead of silently leaving a stale mirror.
            match self.fallback.render(paint, dirty, clear_color) {
                Ok(()) => {}
                Err(never) => match never {},
            }
            let back = self.fallback.take_resources();
            self.fallback.install_resources(spare);
            self.resources = back;
            self.mirror.resize(
                self.fallback.surface().width(),
                self.fallback.surface().height(),
            );
            self.mirror
                .pixels_mut()
                .copy_from_slice(self.fallback.surface().pixels());
            return Ok(());
        }
        let scale = paint.scale_factor();
        let (width, height) = (self.mirror.width().max(1), self.mirror.height().max(1));
        let format = self.render_format();
        self.ensure_target(width, height, format);

        self.clip_stack.clear();
        self.clip_stack.push((
            Rect::new(0.0, 0.0, width as f32 / scale, height as f32 / scale),
            0.0,
        ));
        self.transform_stack.clear();
        self.transform_stack.push((Point::ZERO, 1.0));

        let mut draws = std::mem::take(&mut self.draws_pool);
        draws.clear();
        for cmd in paint.commands() {
            let (clip_rect, clip_radius) = *self
                .clip_stack
                .last()
                .ok_or_else(|| "empty clip stack".to_owned())?;
            let (offset, opacity) = *self
                .transform_stack
                .last()
                .ok_or_else(|| "empty transform stack".to_owned())?;
            let mut base = DrawUniforms {
                clip_rect: [
                    clip_rect.x * scale,
                    clip_rect.y * scale,
                    clip_rect.width * scale,
                    clip_rect.height * scale,
                ],
                clip_radius: clip_radius * scale,
                opacity,
                viewport_w: width as f32,
                viewport_h: height as f32,
                ..DrawUniforms::default()
            };
            let physical = |rect: Rect| {
                [
                    (rect.x + offset.x) * scale,
                    (rect.y + offset.y) * scale,
                    rect.width * scale,
                    rect.height * scale,
                ]
            };
            match *cmd {
                PaintCommand::RoundedRect {
                    rect,
                    radius,
                    fill,
                    border_width,
                    border_color,
                } => {
                    base.rect = physical(rect);
                    base.radius = radius * scale;
                    base.kind = 0.0;
                    base.fill = rgba(fill);
                    base.border_color = rgba(border_color);
                    base.border_width = border_width * scale;
                    draws.push(Draw::Shaded(base));
                }
                PaintCommand::LinearGradient {
                    rect,
                    radius,
                    angle_degrees,
                    stops,
                } => {
                    base.rect = physical(rect);
                    base.radius = radius * scale;
                    base.kind = 1.0;
                    base.angle = angle_degrees.to_radians();
                    let count = stops.len().min(MAX_STOPS);
                    base.stop_count = count as f32;
                    for (index, stop) in stops.iter().take(count).enumerate() {
                        base.stops[index] = rgba(stop.color);
                        base.offsets[index] = [stop.offset, 0.0, 0.0, 0.0];
                    }
                    draws.push(Draw::Shaded(base));
                }
                PaintCommand::BoxShadow {
                    rect,
                    radius,
                    shadow,
                } => {
                    let expanded = Rect::new(
                        rect.x + offset.x + shadow.offset_x - shadow.spread,
                        rect.y + offset.y + shadow.offset_y - shadow.spread,
                        rect.width + shadow.spread * 2.0,
                        rect.height + shadow.spread * 2.0,
                    );
                    base.rect = [
                        expanded.x * scale,
                        expanded.y * scale,
                        expanded.width * scale,
                        expanded.height * scale,
                    ];
                    base.radius = (radius + shadow.spread) * scale;
                    base.kind = 2.0;
                    base.angle = shadow.blur * scale;
                    base.fill = rgba(shadow.color);
                    // Geometry quad covers the blur falloff beyond the SDF rect.
                    let blur_px = (shadow.blur * scale).max(0.5);
                    base.quad = [
                        base.rect[0] - blur_px,
                        base.rect[1] - blur_px,
                        base.rect[2] + blur_px * 2.0,
                        base.rect[3] + blur_px * 2.0,
                    ];
                    draws.push(Draw::Shaded(base));
                }
                PaintCommand::PushClip { rect, radius } => {
                    let translated = Rect::new(
                        rect.x + offset.x,
                        rect.y + offset.y,
                        rect.width,
                        rect.height,
                    );
                    let (top_rect, top_radius) = *self.clip_stack.last().unwrap_or(&(
                        Rect::new(0.0, 0.0, width as f32 / scale, height as f32 / scale),
                        0.0,
                    ));
                    let intersected = if radius > 0.0 {
                        (translated, radius)
                    } else {
                        (top_rect.intersect(translated), top_radius)
                    };
                    self.clip_stack.push(intersected);
                }
                PaintCommand::PopClip => {
                    if self.clip_stack.len() > 1 {
                        self.clip_stack.pop();
                    }
                }
                PaintCommand::PushTransform {
                    offset: delta,
                    opacity: alpha,
                } => {
                    self.transform_stack.push((
                        Point::new(offset.x + delta.x, offset.y + delta.y),
                        opacity * alpha,
                    ));
                }
                PaintCommand::PopTransform => {
                    if self.transform_stack.len() > 1 {
                        self.transform_stack.pop();
                    }
                }
                PaintCommand::TextRun {
                    origin,
                    text,
                    font_size,
                    weight,
                    family,
                    color,
                    frame,
                    wrap,
                    align,
                    center_vertical,
                    selection,
                    spans,
                } => {
                    let est_w = if frame.width > 0.0 {
                        frame.width
                    } else {
                        (text.chars().count() as f32 * font_size * 0.6).max(1.0)
                    };
                    let est_h = if frame.height > 0.0 {
                        frame.height
                    } else {
                        font_size * 1.5
                    };
                    let rect = Rect::new(origin.x, origin.y, est_w, est_h);
                    let key = command_key(1, scale, |hasher| {
                        use std::hash::Hash;
                        text.hash(hasher);
                        font_size.to_bits().hash(hasher);
                        weight.value().to_bits().hash(hasher);
                        family.hash(hasher);
                        color.r.hash(hasher);
                        color.g.hash(hasher);
                        color.b.hash(hasher);
                        color.a.hash(hasher);
                        frame.width.to_bits().hash(hasher);
                        frame.height.to_bits().hash(hasher);
                        wrap.hash(hasher);
                        align.hash(hasher);
                        center_vertical.hash(hasher);
                        selection.hash(hasher);
                        for span in spans {
                            span.start.hash(hasher);
                            span.end.hash(hasher);
                            span.color.map(|c| (c.r, c.g, c.b, c.a)).hash(hasher);
                            span.weight.map(|w| w.value().to_bits()).hash(hasher);
                            span.underline.hash(hasher);
                        }
                    });
                    let view = match self.cached_mask_view(key) {
                        Some(view) => Some(view),
                        None => {
                            let mask = self.rasterize_fallback(
                                (est_w * scale).ceil() as u32,
                                (est_h * scale).ceil() as u32,
                                |list| {
                                    list.push_text_run(
                                        zelo_paint::TextRunSpec::new(
                                            Point::ZERO,
                                            text,
                                            font_size,
                                            color,
                                        )
                                        .weight(weight)
                                        .frame(frame)
                                        .wrap(wrap)
                                        .align(align)
                                        .center_vertical(center_vertical)
                                        .selection(selection)
                                        .spans(spans),
                                    );
                                },
                                scale,
                            );
                            self.mask_texture(key, mask.pixels(), mask.width(), mask.height())
                        }
                    };
                    if let Some(view) = view {
                        base.rect = physical(rect);
                        base.kind = 3.0;
                        draws.push(Draw::Textured {
                            uniforms: base,
                            view,
                        });
                    }
                }
                PaintCommand::Icon { rect, kind, color } => {
                    let key = command_key(2, scale, |hasher| {
                        use std::hash::Hash;
                        format!("{kind:?}").hash(hasher);
                        rect.width.to_bits().hash(hasher);
                        rect.height.to_bits().hash(hasher);
                        color.r.hash(hasher);
                        color.g.hash(hasher);
                        color.b.hash(hasher);
                        color.a.hash(hasher);
                    });
                    let view = match self.cached_mask_view(key) {
                        Some(view) => Some(view),
                        None => {
                            let mask = self.rasterize_fallback(
                                (rect.width * scale).ceil() as u32,
                                (rect.height * scale).ceil() as u32,
                                |list| {
                                    list.push_icon(
                                        Rect::new(0.0, 0.0, rect.width, rect.height),
                                        kind,
                                        color,
                                    );
                                },
                                scale,
                            );
                            self.mask_texture(key, mask.pixels(), mask.width(), mask.height())
                        }
                    };
                    if let Some(view) = view {
                        base.rect = physical(rect);
                        base.kind = 3.0;
                        draws.push(Draw::Textured {
                            uniforms: base,
                            view,
                        });
                    }
                }
                PaintCommand::Path { origin, path } => {
                    let Some(data) = self.resources.paths().get(path) else {
                        continue;
                    };
                    let (min, max) = path_bounds(data);
                    if !min.x.is_finite()
                        || !min.y.is_finite()
                        || !max.x.is_finite()
                        || !max.y.is_finite()
                    {
                        continue;
                    }
                    let pad = 4.0;
                    let local_origin = Point::new(min.x - pad, min.y - pad);
                    let w = (max.x - min.x + pad * 2.0).max(1.0);
                    let h = (max.y - min.y + pad * 2.0).max(1.0);
                    let rect =
                        Rect::new(origin.x + local_origin.x, origin.y + local_origin.y, w, h);
                    let key = command_key(3, scale, |hasher| {
                        use std::hash::Hash;
                        path.raw().hash(hasher);
                        min.x.to_bits().hash(hasher);
                        min.y.to_bits().hash(hasher);
                        max.x.to_bits().hash(hasher);
                        max.y.to_bits().hash(hasher);
                    });
                    let view = match self.cached_mask_view(key) {
                        Some(view) => Some(view),
                        None => {
                            let shifted =
                                shifted_path(data, Point::new(-local_origin.x, -local_origin.y));
                            let mask = self.rasterize_path_mask(&shifted, w, h, scale);
                            self.mask_texture(key, mask.pixels(), mask.width(), mask.height())
                        }
                    };
                    if let Some(view) = view {
                        base.rect = physical(rect);
                        base.kind = 3.0;
                        draws.push(Draw::Textured {
                            uniforms: base,
                            view,
                        });
                    }
                }
                PaintCommand::Image { rect, image, .. } => {
                    if let Some(texture) = self.image_texture(image) {
                        base.rect = physical(rect);
                        base.kind = 3.0;
                        if let PaintCommand::Image { radius, .. } = *cmd {
                            base.radius = radius * scale;
                        }
                        draws.push(Draw::Textured {
                            uniforms: base,
                            view: texture,
                        });
                    }
                }
                PaintCommand::ExternalSurface { .. } => {}
            }
        }

        match self.encode(draws, clear_color) {
            Ok(mut draws) => {
                draws.clear();
                self.draws_pool = draws;
                Ok(())
            }
            Err(error) => Err(error),
        }
    }
}

impl GpuRenderer {
    fn rasterize_path_mask(
        &mut self,
        data: &PathData,
        width_logical: f32,
        height_logical: f32,
        scale: f32,
    ) -> SurfaceBuffer {
        // Park the shifted path in the shared store for one rasterization,
        // then remove it again so the store never grows from rendering.
        let Some(id) = self.resources.paths_mut().insert(data.clone()) else {
            return SurfaceBuffer::new(1, 1);
        };
        let surface = self.rasterize_fallback(
            (width_logical * scale).ceil() as u32,
            (height_logical * scale).ceil() as u32,
            |list| list.push_path(Point::ZERO, id),
            scale,
        );
        self.resources.paths_mut().remove(id);
        surface
    }
}
