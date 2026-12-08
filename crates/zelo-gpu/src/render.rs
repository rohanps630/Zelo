//! Command walk and GPU encoding for [`GpuRenderer`](super::GpuRenderer).

use super::masks::{path_bounds, shifted_path};
use super::*;

impl GpuRenderer {
    pub(crate) fn render_inner(
        &mut self,
        paint: &PaintList<'_>,
        dirty: &DirtyRegions,
        clear_color: Color,
    ) -> Result<(), String> {
        if self.device.is_none() {
            let _ = self.fallback.render(paint, dirty, clear_color);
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
        self.ensure_target(width, height);

        self.clip_stack.clear();
        self.clip_stack.push((
            Rect::new(0.0, 0.0, width as f32 / scale, height as f32 / scale),
            0.0,
        ));
        self.transform_stack.clear();
        self.transform_stack.push((Point::ZERO, 1.0));

        let mut draws: Vec<Draw> = Vec::new();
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
                    let spread = shadow.spread * scale;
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
                    let _ = spread;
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
                    let mask = self.rasterize_fallback(
                        (est_w * scale).ceil() as u32,
                        (est_h * scale).ceil() as u32,
                        |list| {
                            list.push_text_run(
                                zelo_paint::TextRunSpec::new(Point::ZERO, text, font_size, color)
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
                    if let Some(texture) =
                        self.upload_texture(mask.pixels(), mask.width(), mask.height())
                    {
                        base.rect = physical(rect);
                        base.kind = 3.0;
                        draws.push(Draw::Textured {
                            uniforms: base,
                            texture,
                        });
                    }
                }
                PaintCommand::Icon { rect, kind, color } => {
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
                    if let Some(texture) =
                        self.upload_texture(mask.pixels(), mask.width(), mask.height())
                    {
                        base.rect = physical(rect);
                        base.kind = 3.0;
                        draws.push(Draw::Textured {
                            uniforms: base,
                            texture,
                        });
                    }
                }
                PaintCommand::Path { origin, path } => {
                    let Some(data) = self.resources.paths().get(path).cloned() else {
                        continue;
                    };
                    let (min, max) = path_bounds(&data);
                    let pad = 4.0;
                    let local_origin = Point::new(min.x - pad, min.y - pad);
                    let w = (max.x - min.x + pad * 2.0).max(1.0);
                    let h = (max.y - min.y + pad * 2.0).max(1.0);
                    let shifted = shifted_path(&data, Point::new(-local_origin.x, -local_origin.y));
                    let mask = self.rasterize_path_mask(&shifted, w, h, scale);
                    if let Some(texture) =
                        self.upload_texture(mask.pixels(), mask.width(), mask.height())
                    {
                        let rect =
                            Rect::new(origin.x + local_origin.x, origin.y + local_origin.y, w, h);
                        base.rect = physical(rect);
                        base.kind = 3.0;
                        draws.push(Draw::Textured {
                            uniforms: base,
                            texture,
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
                            texture,
                        });
                    }
                }
                PaintCommand::ExternalSurface { .. } => {}
            }
        }

        self.encode(draws, clear_color)
    }
}

impl GpuRenderer {
    fn rasterize_path_mask(
        &self,
        data: &PathData,
        width_logical: f32,
        height_logical: f32,
        scale: f32,
    ) -> SurfaceBuffer {
        // The scratch CPU renderer needs the path in its own store.
        let mut scratch = CpuRenderer::new(
            (width_logical * scale).ceil() as u32,
            (height_logical * scale).ceil() as u32,
        );
        let Some(id) = scratch.insert_path(data.clone()) else {
            return SurfaceBuffer::new(1, 1);
        };
        let mut arena = zelo_paint::PaintArena::new();
        {
            let mut list = arena.begin_frame(scale);
            list.push_path(Point::ZERO, id);
            let _ = scratch.render(&list, &DirtyRegions::new(), Color::TRANSPARENT);
        }
        let mut surface = SurfaceBuffer::new(scratch.surface().width(), scratch.surface().height());
        surface
            .pixels_mut()
            .copy_from_slice(scratch.surface().pixels());
        surface
    }

    fn encode(&mut self, draws: Vec<Draw>, clear_color: Color) -> Result<(), String> {
        let Some(gpu) = self.device.as_ref() else {
            return Ok(());
        };
        let mut packed: Vec<u8> = Vec::with_capacity(draws.len() * DRAW_STRIDE as usize);
        for draw in &draws {
            let uniforms = match draw {
                Draw::Shaded(u) | Draw::Textured { uniforms: u, .. } => u,
            };
            packed.extend_from_slice(bytemuck::bytes_of(uniforms));
            packed.resize(
                packed.len()
                    + (DRAW_STRIDE as usize
                        - std::mem::size_of::<DrawUniforms>() % DRAW_STRIDE as usize)
                        % DRAW_STRIDE as usize,
                0,
            );
        }
        let uniform_buffer = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("zelo-gpu uniforms"),
                contents: &packed,
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let target_view = gpu
            .target
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("zelo-gpu frame"),
            });
        {
            let c = rgba(clear_color);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("zelo-gpu pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target_view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(c[0]),
                            g: f64::from(c[1]),
                            b: f64::from(c[2]),
                            a: f64::from(c[3]),
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&gpu.pipeline);
            for (index, draw) in draws.iter().enumerate() {
                let texture = match draw {
                    Draw::Shaded(_) => &gpu.dummy_texture,
                    Draw::Textured { texture, .. } => texture,
                };
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("zelo-gpu draw"),
                    layout: &gpu.bind_group_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer: &uniform_buffer,
                                offset: 0,
                                size: wgpu::BufferSize::new(
                                    std::mem::size_of::<DrawUniforms>() as u64
                                ),
                            }),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::Sampler(&gpu.sampler),
                        },
                    ],
                });
                pass.set_bind_group(
                    0,
                    &bind_group,
                    &[u32::try_from(index as u64 * DRAW_STRIDE).unwrap_or(0)],
                );
                pass.draw(0..3, 0..1);
            }
        }
        gpu.queue.submit(Some(encoder.finish()));
        self.readback();
        Ok(())
    }
}
