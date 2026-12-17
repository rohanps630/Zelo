//! GPU frame encoding: uniform packing, pooled bind groups, and the
//! render pass over the walked draw list.

use super::*;

/// Per-draw uniforms; field order and padding mirror the WGSL layout exactly.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct DrawUniforms {
    pub(crate) rect: [f32; 4],
    pub(crate) radius: f32,
    pub(crate) kind: f32,
    pub(crate) angle: f32,
    pub(crate) border_width: f32,
    pub(crate) fill: [f32; 4],
    pub(crate) border_color: [f32; 4],
    pub(crate) clip_rect: [f32; 4],
    pub(crate) clip_radius: f32,
    pub(crate) opacity: f32,
    pub(crate) stop_count: f32,
    pub(crate) viewport_w: f32,
    pub(crate) viewport_h: f32,
    pub(crate) _pad1: [f32; 3],
    pub(crate) stops: [[f32; 4]; MAX_STOPS],
    // WGSL uniform arrays stride by 16 bytes even for scalars.
    pub(crate) offsets: [[f32; 4]; MAX_STOPS],
    pub(crate) quad: [f32; 4],
    /// Normalized source rect (x, y, w, h) for textured draws; image
    /// `ImageFit` crops land here. Zero = full texture (encoded default).
    pub(crate) uv: [f32; 4],
    /// Parent (second-innermost) rounded clip (T37a); radius 0 = none.
    pub(crate) clip_rect2: [f32; 4],
    pub(crate) clip_radius2: f32,
    // Pad to the WGSL struct size (1200): the uniform binding size is
    // size_of::<DrawUniforms>() and must cover the shader's layout (T37a).
    pub(crate) _pad2: [f32; 7],
}

impl Default for DrawUniforms {
    fn default() -> Self {
        Self::zeroed()
    }
}

const _: () = assert!(std::mem::size_of::<DrawUniforms>() <= DRAW_STRIDE as usize);

pub(crate) fn rgba(color: Color) -> [f32; 4] {
    [
        f32::from(color.r) / 255.0,
        f32::from(color.g) / 255.0,
        f32::from(color.b) / 255.0,
        f32::from(color.a) / 255.0,
    ]
}

/// Final per-draw uniform fixups. The tint is the renderer's decision:
/// a zero fill is a real `Color::TRANSPARENT`, never a "use white" sentinel.
pub(crate) fn finalize_uniforms(mut uniforms: DrawUniforms, srgb_output: bool) -> DrawUniforms {
    uniforms._pad1[0] = if srgb_output { 1.0 } else { 0.0 };
    if uniforms.kind > 2.5 && uniforms.uv == [0.0; 4] {
        uniforms.uv = [0.0, 0.0, 1.0, 1.0];
    }
    if uniforms.quad == [0.0; 4] {
        uniforms.quad = uniforms.rect;
    }
    uniforms
}

impl GpuRenderer {
    pub(super) fn encode(
        &mut self,
        draws: Vec<Draw>,
        clear_color: Color,
    ) -> Result<Vec<Draw>, String> {
        let Some(gpu) = self.device.as_mut() else {
            return Ok(draws);
        };
        // Pack uniforms (defaulting the geometry quad to the shading rect)
        // into the pooled buffer; capacity is retained across frames.
        // sRGB targets need the shader's encoded→linear decode (hardware
        // re-encodes on store; flagged per draw via the first pad slot) so
        // stored bytes match
        // the CPU rasterizer's encoded values.
        let srgb_output = format_is_srgb(gpu.target_format);
        let mut packed = std::mem::take(&mut self.packed_pool);
        packed.clear();
        for draw in &draws {
            let uniforms = match draw {
                Draw::Shaded(u) | Draw::Textured { uniforms: u, .. } => *u,
            };
            let uniforms = finalize_uniforms(uniforms, srgb_output);
            packed.extend_from_slice(bytemuck::bytes_of(&uniforms));
            let remainder = packed.len() % DRAW_STRIDE as usize;
            if remainder != 0 {
                packed.resize(packed.len() + DRAW_STRIDE as usize - remainder, 0);
            }
        }
        // Pooled uniform buffer, grown on demand; the single shaded bind
        // group is rebuilt only when it is recreated.
        let needed = packed.len() as u64;
        if gpu.uniform_buffer.is_none() || gpu.uniform_capacity < needed {
            let capacity = needed.max(32768);
            gpu.uniform_buffer = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("zelo-gpu uniforms"),
                size: capacity,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            gpu.uniform_capacity = capacity;
            gpu.shaded_group = None;
            gpu.textured_groups.clear();
        }
        let uniform_buffer = gpu
            .uniform_buffer
            .as_ref()
            .ok_or_else(|| "uniform buffer missing".to_owned())?
            .clone();
        gpu.queue.write_buffer(&uniform_buffer, 0, &packed);
        if gpu.shaded_group.is_none() && draws.iter().any(|draw| matches!(draw, Draw::Shaded(_))) {
            let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("zelo-gpu shaded draw"),
                layout: &gpu.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &uniform_buffer,
                            offset: 0,
                            size: wgpu::BufferSize::new(std::mem::size_of::<DrawUniforms>() as u64),
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&gpu.dummy_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&gpu.sampler),
                    },
                ],
            });
            gpu.shaded_group = Some(group);
        }
        let (pipeline, textured_pipeline) = {
            let pair = gpu.pipelines_for(gpu.target_format);
            (pair.0.clone(), pair.1.clone())
        };
        let target_view = gpu
            .target
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("zelo-gpu frame"),
            });
        // Opt-in pass timer: one predictable branch while disabled,
        // and readback is only ever pumped by the caller.
        gpu.pass_timer.begin_frame(&mut encoder);
        {
            let c = rgba(clear_color);
            let c = if srgb_output {
                [
                    srgb_to_linear(c[0]),
                    srgb_to_linear(c[1]),
                    srgb_to_linear(c[2]),
                    c[3],
                ]
            } else {
                c
            };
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
            pass.set_pipeline(&pipeline);
            let mut textured_active = false;
            for (index, draw) in draws.iter().enumerate() {
                let dynamic = u32::try_from(index as u64 * DRAW_STRIDE).unwrap_or(u32::MAX);
                match draw {
                    Draw::Shaded(_) => {
                        if textured_active {
                            pass.set_pipeline(&pipeline);
                            textured_active = false;
                        }
                        if let Some(group) = gpu.shaded_group.as_ref() {
                            pass.set_bind_group(0, group, &[dynamic]);
                        }
                    }
                    Draw::Textured {
                        view, id, linear, ..
                    } => {
                        if !textured_active {
                            pass.set_pipeline(&textured_pipeline);
                            textured_active = true;
                        }
                        // Cached by stable texture identity: steady-state
                        // frames create no bind groups. Invariant: every
                        // cached key is present in `textures` — eviction
                        // removes the entry in the same path, and a texture
                        // already evicted earlier in this frame never gets
                        // a cached group (its group is bound transiently
                        // for this one draw and dropped).
                        let key = (*id, *linear);
                        let texture_key = if *linear {
                            crate::cache::TextureKey::Image(ImageId::from_raw(*id))
                        } else {
                            crate::cache::TextureKey::Mask(*id)
                        };
                        if let Some(group) = gpu.textured_groups.get(&key) {
                            pass.set_bind_group(0, group, &[dynamic]);
                        } else {
                            let group =
                                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                                    label: Some("zelo-gpu textured draw"),
                                    layout: &gpu.bind_group_layout,
                                    entries: &[
                                        wgpu::BindGroupEntry {
                                            binding: 0,
                                            resource: wgpu::BindingResource::Buffer(
                                                wgpu::BufferBinding {
                                                    buffer: &uniform_buffer,
                                                    offset: 0,
                                                    size: wgpu::BufferSize::new(
                                                        std::mem::size_of::<DrawUniforms>() as u64,
                                                    ),
                                                },
                                            ),
                                        },
                                        wgpu::BindGroupEntry {
                                            binding: 1,
                                            resource: wgpu::BindingResource::TextureView(view),
                                        },
                                        wgpu::BindGroupEntry {
                                            binding: 2,
                                            resource: wgpu::BindingResource::Sampler(if *linear {
                                                &gpu.sampler_linear
                                            } else {
                                                &gpu.sampler
                                            }),
                                        },
                                    ],
                                });
                            if self.textures.contains(texture_key) {
                                if gpu.textured_groups.len() >= MAX_CACHED_TEXTURES {
                                    gpu.textured_groups.clear();
                                }
                                gpu.textured_groups.insert(key, group);
                                if let Some(group) = gpu.textured_groups.get(&key) {
                                    pass.set_bind_group(0, group, &[dynamic]);
                                }
                            } else {
                                pass.set_bind_group(0, &group, &[dynamic]);
                            }
                        }
                    }
                }
                pass.draw(0..6, 0..1);
            }
        }
        gpu.pass_timer.end_frame(&mut encoder);
        gpu.queue.submit(Some(encoder.finish()));
        self.packed_pool = packed;
        // Direct-present mode (shared swapchain format registered): hand
        // the finished target to the presenter for a GPU-side blit and
        // skip the CPU mirror readback entirely. Headless mode reads back.
        let direct = self.shared.as_ref().is_some_and(|s| s.format().is_some());
        if direct {
            if let (Some(shared), Some(gpu)) = (&self.shared, &self.device) {
                shared.set_source(gpu.target.clone());
            }
            return Ok(draws);
        }
        self.readback()?;
        Ok(draws)
    }
}
