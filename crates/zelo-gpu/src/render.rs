//! Command walk and GPU encoding for [`GpuRenderer`](super::GpuRenderer).

use super::masks::{path_bounds, shifted_path};
use super::*;
use crate::helpers::{command_key, text_mask_and_tint, text_run_needs_work};

mod shadow;
mod text;
use shadow::push_box_shadow;
use text::{TextPaint, push_text_decorations};

impl GpuRenderer {
    pub(crate) fn render_inner(
        &mut self,
        paint: &PaintList<'_>,
        _dirty: &DirtyRegions,
        clear_color: Color,
    ) -> Result<(), String> {
        // Direct-present mode: adopt the presenter's device on first use
        // (populated at window creation, before the first frame).
        self.adopt_shared();
        // Device loss (T17, V6-14): drain the first recorded error into
        // the one-rebuild-then-CPU-fallback policy. A successful rebuild
        // retries this frame; exhaustion latches the CPU fallback (with
        // one surfaced Err in headless mode) instead of looping forever.
        if let Some(message) = self.take_pending_device_error()
            && let Err(error) = self.recover_from_loss(message)
        {
            return Err(error);
        }
        if self.device.is_none() {
            // Lazily create the CPU fallback on first use (T20).
            if self.fallback.is_none() {
                let (fw, fh) = self.physical_size;
                self.fallback = Some(CpuRenderer::new(fw.max(1), fh.max(1)));
            }
            let Some(fallback) = self.fallback.as_mut() else {
                return Err("gpu fallback renderer missing".to_owned());
            };
            // Share this renderer's resources with the fallback face so
            // images, paths, and fonts registered through the runtime are
            // visible to it (swapped back out after the frame).
            let shared = std::mem::take(&mut self.resources);
            let spare = fallback.take_resources();
            fallback.install_resources(shared);
            // The CPU fallback's error type is `Infallible` today; match it
            // exhaustively so a future fallible backend fails to compile
            // here instead of silently leaving a stale mirror.
            // F02: a CPU-fallback frame always repaints completely; the
            // GPU-side dirty regions may not describe what fallback needs.
            let full = DirtyRegions::new();
            match fallback.render(paint, &full, clear_color) {
                Ok(()) => {}
                Err(never) => match never {},
            }
            let back = fallback.take_resources();
            fallback.install_resources(spare);
            self.resources = back;
            self.mirror
                .resize(fallback.surface().width(), fallback.surface().height());
            self.mirror
                .pixels_mut()
                .copy_from_slice(fallback.surface().pixels());
            if let Some(shared) = &self.shared {
                // A CPU-fallback frame: the presenter stages these CPU
                // bytes and never replays the retained GPU target
                // (P0-01).
                shared.mark_cpu_fallback();
            }
            return Ok(());
        }
        let scale = paint.scale_factor();
        let (width, height) = (self.physical_size.0.max(1), self.physical_size.1.max(1));
        let format = self.render_format();
        self.ensure_target(width, height, format);

        self.clip_stack.clear();
        let full = Rect::new(0.0, 0.0, width as f32 / scale, height as f32 / scale);
        self.clip_stack.push((full, 0.0, full, 0.0));
        self.transform_stack.clear();
        self.transform_stack.push((Point::ZERO, 1.0));

        let mut draws = std::mem::take(&mut self.draws_pool);
        draws.clear();
        for cmd in paint.commands() {
            let (clip_rect, clip_radius, clip_rect2, clip_radius2) = *self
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
                clip_rect2: [
                    clip_rect2.x * scale,
                    clip_rect2.y * scale,
                    clip_rect2.width * scale,
                    clip_rect2.height * scale,
                ],
                clip_radius2: clip_radius2 * scale,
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
                    push_box_shadow(&mut draws, base, rect, radius, shadow, offset, scale);
                }
                PaintCommand::PushClip { rect, radius } => {
                    let translated = Rect::new(
                        rect.x + offset.x,
                        rect.y + offset.y,
                        rect.width,
                        rect.height,
                    );
                    let full = Rect::new(0.0, 0.0, width as f32 / scale, height as f32 / scale);
                    let (top_rect, top_radius, _top_parent, _top_parent_radius) =
                        *self.clip_stack.last().unwrap_or(&(full, 0.0, full, 0.0));
                    // T37a: previous rounded box becomes the parent box.
                    let intersected = if radius > 0.0 {
                        (top_rect.intersect(translated), radius, top_rect, top_radius)
                    } else {
                        // Square clip: it becomes the innermost box with
                        // radius 0 and the previous innermost box (possibly
                        // rounded) becomes the parent, so shader coverage is
                        // the intersection of the two. Keeping the previous
                        // radius on the intersected rect would round the
                        // square's corners by the ancestor's radius.
                        (top_rect.intersect(translated), 0.0, top_rect, top_radius)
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
                    let has_colored_spans = spans.iter().any(|span| span.color.is_some());
                    // Dark ink gets the contrast lift at upload so the GPU
                    // matches the CPU blend; light ink stays raw and crisp.
                    let dark_ink = color.relative_luminance() < 0.35;
                    let (mask_color, fill) = text_mask_and_tint(color, has_colored_spans);
                    // Keep transparent text when it has decorations or spans.
                    if !text_run_needs_work(color, has_colored_spans, selection.is_some()) {
                        continue;
                    }
                    // CPU parity (`text.rs`): key on the rounded row phase,
                    // not the raw fraction, so scroll offsets in one bucket
                    // share a mask; the quad sits on the whole row `row_px`.
                    let origin_y_px = (origin.y + offset.y) * scale;
                    let row_px = origin_y_px.floor();
                    let phase_y = origin_y_px.round() - row_px;
                    let key = command_key(1, scale, |hasher| {
                        use std::hash::Hash;
                        phase_y.to_bits().hash(hasher);
                        text.hash(hasher);
                        font_size.to_bits().hash(hasher);
                        weight.value().to_bits().hash(hasher);
                        family.hash(hasher);
                        font_style.hash(hasher);
                        tabular_nums.hash(hasher);
                        dark_ink.hash(hasher);
                        // Coloured masks depend on the base colour (T21).
                        if has_colored_spans {
                            (color.r, color.g, color.b, color.a).hash(hasher);
                        }
                        frame.width.to_bits().hash(hasher);
                        frame.height.to_bits().hash(hasher);
                        wrap.hash(hasher);
                        align.hash(hasher);
                        center_vertical.hash(hasher);
                        line_height.map_or(0, f32::to_bits).hash(hasher);
                        letter_spacing.map_or(0, f32::to_bits).hash(hasher);
                        text_overflow.map_or(0, |o| o as u8).hash(hasher);
                        // Selection, caret and their colours are separate
                        // rect draws (T21), never glyph-mask key material.
                        for span in spans {
                            span.start.hash(hasher);
                            span.end.hash(hasher);
                            span.color.map(|c| (c.r, c.g, c.b, c.a)).hash(hasher);
                            span.weight.map(|w| w.value().to_bits()).hash(hasher);
                            span.underline.hash(hasher);
                            span.italic.hash(hasher);
                        }
                    });
                    // Mask extent comes from the shaped layout (T21), not
                    // a chars*0.6 estimate: unwrapped runs wider than
                    // their frame keep every glyph.
                    let (view, est_w, est_h) = match self.cached_mask_view(key) {
                        Some(view) => {
                            let (mw, mh) = self.cached_mask_dims(key).unwrap_or((1, 1));
                            (Some(view), mw as f32 / scale, mh as f32 / scale)
                        }
                        None => {
                            let shaped = self.resources.text_engine_mut().measure_text_spanned(
                                text,
                                font_size,
                                (wrap || text_overflow.is_some()).then(|| frame.width.max(1.0)),
                                scale,
                                zelo_cpu::MeasureStyle {
                                    weight,
                                    family,
                                    font_style,
                                    tabular_nums,
                                    spans,
                                    line_height,
                                    letter_spacing,
                                    text_overflow,
                                },
                            );
                            let mask_w = if frame.width > 0.0 {
                                frame.width.max(shaped.width)
                            } else {
                                shaped.width.max(1.0)
                            };
                            let mask_h = (if frame.height > 0.0 {
                                frame.height.max(shaped.height)
                            } else {
                                shaped.height
                            })
                            .max(1.0);
                            let mask = self.rasterize_fallback(
                                (mask_w * scale).ceil() as u32,
                                (mask_h * scale).ceil() as u32 + u32::from(phase_y > 0.0),
                                |list| {
                                    // Coloured spans live in the mask itself.
                                    let mut spec = zelo_paint::TextRunSpec::new(
                                        Point::new(0.0, phase_y / scale),
                                        text,
                                        font_size,
                                        mask_color,
                                    )
                                    .weight(weight)
                                    .family(family)
                                    .font_style(font_style)
                                    .frame(frame)
                                    .wrap(wrap)
                                    .align(align)
                                    .center_vertical(center_vertical)
                                    .spans(spans);
                                    spec.line_height = line_height;
                                    spec.letter_spacing = letter_spacing;
                                    spec.text_overflow = text_overflow;
                                    list.push_text_run(spec);
                                },
                                scale,
                            );
                            let mut mask = mask;
                            if dark_ink {
                                zelo_cpu::boost_for_dark_ink(mask.pixels_mut());
                            }
                            let view =
                                self.mask_texture(key, mask.pixels(), mask.width(), mask.height());
                            (
                                view,
                                mask.width() as f32 / scale,
                                mask.height() as f32 / scale,
                            )
                        }
                    };
                    if let Some(view) = view {
                        // T21: selection/caret are separate shaded rects
                        // behind the glyph mask, so a blink or a colour
                        // change never re-rasterizes or re-uploads the mask.
                        push_text_decorations(
                            self,
                            &mut draws,
                            base,
                            &TextPaint {
                                origin,
                                offset,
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
                            },
                            scale,
                        );
                        // Decorations stay even when glyphs are transparent.
                        if fill[3] > 0.0 {
                            base.rect = [
                                (origin.x + offset.x) * scale,
                                row_px,
                                est_w * scale,
                                est_h * scale,
                            ];
                            base.kind = 3.0;
                            base.fill = fill;
                            draws.push(Draw::Textured {
                                uniforms: base,
                                view,
                                id: key,
                                linear: false,
                            });
                        }
                    }
                }
                PaintCommand::Icon { rect, kind, color } => {
                    if color.a == 0 {
                        continue;
                    }
                    // Colour tints at draw time (T21), never in the key.
                    let key = command_key(2, scale, |hasher| {
                        use std::hash::Hash;
                        format!("{kind:?}").hash(hasher);
                        rect.width.to_bits().hash(hasher);
                        rect.height.to_bits().hash(hasher);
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
                                        Color::WHITE,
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
                        base.fill = rgba(color);
                        draws.push(Draw::Textured {
                            uniforms: base,
                            view,
                            id: key,
                            linear: false,
                        });
                    }
                }
                PaintCommand::Path { origin, path } => {
                    let Some(data) = self.resources.paths().get(path).cloned() else {
                        continue;
                    };
                    let (min, max) = path_bounds(&data);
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
                                shifted_path(&data, Point::new(-local_origin.x, -local_origin.y));
                            let mask = self.rasterize_path_mask(&shifted, w, h, scale);
                            self.mask_texture(key, mask.pixels(), mask.width(), mask.height())
                        }
                    };
                    if let Some(view) = view {
                        base.rect = physical(rect);
                        base.kind = 3.0;
                        // Masks are white alpha-only: tint must be identity.
                        // Never rely on a zero-fill sentinel, which would
                        // turn a real Color::TRANSPARENT draw white.
                        base.fill = [1.0, 1.0, 1.0, 1.0];
                        draws.push(Draw::Textured {
                            uniforms: base,
                            view,
                            id: key,
                            linear: false,
                        });
                    }
                }
                PaintCommand::Image {
                    rect,
                    image,
                    fit,
                    radius,
                } => {
                    if let Some(texture) = self.image_texture(image) {
                        // Shared CPU-reference fit math (T12): destination
                        // rect for Contain letterboxing, source crop for Cover.
                        let size = self
                            .resources
                            .images()
                            .get(image)
                            .map_or(zelo_core::Size::ZERO, |data| {
                                zelo_core::Size::new(data.width() as f32, data.height() as f32)
                            });
                        let (dst, src) = zelo_core::fit_into(rect, size, fit);
                        base.rect = physical(dst);
                        base.kind = 3.0;
                        base.fill = [1.0, 1.0, 1.0, 1.0];
                        base.radius = radius * scale;
                        base.uv = [src.x, src.y, src.width, src.height];
                        draws.push(Draw::Textured {
                            uniforms: base,
                            view: texture,
                            id: image.raw(),
                            linear: true,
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
                // A successful GPU frame re-arms the one loss-retry (V6-14).
                self.loss.on_success();
                Ok(())
            }
            Err(error) => Err(error),
        }
    }
}
