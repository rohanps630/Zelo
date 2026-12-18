//! GPU resource helpers: target/texture management, fallback rasterization,
//! and mirror readback.

use super::*;

impl GpuRenderer {
    pub(crate) fn ensure_target(&mut self, width: u32, height: u32, format: wgpu::TextureFormat) {
        let Some(gpu) = self.device.as_mut() else {
            return;
        };
        if gpu.target_size != (width, height) || gpu.target_format != format {
            gpu.target = make_target(&gpu.device, width, height, format);
            gpu.target_size = (width, height);
            gpu.target_format = format;
        }
    }

    /// Adopts the shared present device once the presenter has populated it
    /// (direct-present mode), and re-adopts after a presenter rebuild
    /// bumps the shared generation: the stale device and every texture /
    /// bind group tied to it are dropped first (V6-14). Returns `true`
    /// when a device is available.
    pub(crate) fn adopt_shared(&mut self) -> bool {
        // F02: once CPU fallback is latched the renderer never re-adopts.
        if self.loss.is_latched() {
            return false;
        }
        if let Some(gpu) = &self.device {
            let stale = self
                .shared
                .as_ref()
                .is_some_and(|shared| shared.generation() != gpu.shared_generation);
            if !stale {
                return true;
            }
            self.drop_gpu_device();
        }
        let Some(shared) = self.shared.clone() else {
            return false;
        };
        let Some((device, queue, format, generation)) = shared.device_pair() else {
            return false;
        };
        let (width, height) = (self.physical_size.0.max(1), self.physical_size.1.max(1));
        self.device = Some(build_gpu_device(
            device,
            queue,
            format,
            width,
            height,
            shared.device_error_sink(),
            generation,
        ));
        true
    }

    /// Drops the current GPU device and every cache tied to it (textures,
    /// pooled draws holding old-device views). CPU-side pools stay.
    pub(crate) fn drop_gpu_device(&mut self) {
        self.device = None;
        self.textures = crate::cache::TextureCache::new(crate::cache::TEXTURE_CACHE_BUDGET_BYTES);
        self.draws_pool.clear();
    }

    /// Drains the first device error recorded since the last frame.
    pub(crate) fn take_pending_device_error(&mut self) -> Option<String> {
        let gpu = self.device.as_ref()?;
        let mut slot = gpu
            .device_error
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        slot.take()
    }

    /// Device-loss recovery for one drained error (V6-14): one rebuild
    /// attempt, then a latched CPU fallback for this renderer's lifetime.
    /// Headless mode rebuilds its own device and retries the frame;
    /// direct-present mode cannot (the presenter owns the window), so it
    /// drops the device, flags the shared cell for the presenter to
    /// rebuild during `present`, and renders this frame on the CPU
    /// fallback. The policy (`LossRecovery`) bounds every path: a second
    /// loss without an intervening successful GPU frame latches the CPU
    /// fallback and drops only the GPU device; `shared` is kept so CPU
    /// frames continue to reach the presenter's hand-off slot (F02/V04).
    pub(crate) fn recover_from_loss(&mut self, message: String) -> Result<(), String> {
        use crate::present_policy::LossAction;
        match self.loss.on_loss() {
            LossAction::RebuildOnce => {
                #[cfg(test)]
                {
                    self.rebuild_attempts += 1;
                }
                if self.shared.is_some() {
                    self.drop_gpu_device();
                    if let Some(shared) = &self.shared {
                        shared.mark_loss_pending_rebuild();
                    }
                    return Ok(());
                }
                if self.rebuild_headless_device() {
                    Ok(())
                } else {
                    self.loss.latch_fallback();
                    // F02: keep `shared` so CPU frames can still reach the
                    // presenter's hand-over slot.
                    self.drop_gpu_device();
                    Err(message)
                }
            }
            LossAction::FallBackToCpu => {
                // F02: preserve presentation communication; only the GPU
                // adoption state is dropped.
                self.drop_gpu_device();
                Ok(())
            }
        }
    }

    /// Rebuilds a fresh headless device (new adapter/device, lazily built
    /// pipelines/target). Returns `false` when no adapter is available or
    /// the test seam forces failure; the caller then latches CPU fallback.
    fn rebuild_headless_device(&mut self) -> bool {
        #[cfg(test)]
        if self.fail_next_rebuild {
            self.fail_next_rebuild = false;
            return false;
        }
        let Some((device, queue)) = create_device() else {
            return false;
        };
        let (width, height) = (self.physical_size.0.max(1), self.physical_size.1.max(1));
        self.drop_gpu_device();
        self.device = Some(build_gpu_device(
            device,
            queue,
            wgpu::TextureFormat::Rgba8Unorm,
            width,
            height,
            std::sync::Arc::new(std::sync::Mutex::new(None)),
            0,
        ));
        true
    }

    /// The format frames should render into this tick: the negotiated
    /// swapchain format in direct-present mode, else the current target's.
    pub(crate) fn render_format(&self) -> wgpu::TextureFormat {
        if let Some(format) = self.shared.as_ref().and_then(|s| s.format()) {
            return format;
        }
        self.device
            .as_ref()
            .map_or(wgpu::TextureFormat::Rgba8Unorm, |gpu| gpu.target_format)
    }

    pub(crate) fn upload_texture(
        &mut self,
        pixels: &[u8],
        width: u32,
        height: u32,
    ) -> Option<wgpu::Texture> {
        let gpu = self.device.as_ref()?;
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("zelo-gpu mask"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width.max(1) * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
        );
        Some(texture)
    }

    pub(crate) fn image_texture(&mut self, image: ImageId) -> Option<wgpu::TextureView> {
        let cache_key = crate::cache::TextureKey::Image(image);
        if let Some((_, view, _, _)) = self.textures.get(cache_key) {
            return Some(view.clone());
        }
        let data = self.resources.images().get(image)?.clone();
        // Upload premultiplied so the textured pipeline treats every texture
        // (images included) in the same convention as the CPU masks.
        let mut premultiplied = data.pixels().to_vec();
        for chunk in premultiplied.as_chunks_mut::<4>().0 {
            let alpha = u32::from(chunk[3]);
            for channel in &mut chunk[..3] {
                *channel = ((u32::from(*channel) * alpha) / 255) as u8;
            }
        }
        let texture = self.upload_texture(&premultiplied, data.width(), data.height())?;
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bytes = premultiplied.len();
        let evicted = self.textures.insert(
            cache_key,
            (texture, view.clone(), data.width(), data.height()),
            bytes,
        );
        self.evict_bind_groups(evicted);
        Some(view)
    }

    /// Drops cached bind groups for evicted textures in the same code
    /// path that evicts them, so a stale group can never pin an old
    /// texture under a reused identity.
    pub(crate) fn evict_bind_groups(&mut self, keys: Vec<crate::cache::TextureKey>) {
        if let Some(gpu) = self.device.as_mut() {
            for key in keys {
                gpu.textured_groups.remove(&key.group_key());
            }
        }
    }

    pub(crate) fn cached_mask_view(&mut self, key: u64) -> Option<wgpu::TextureView> {
        self.textures
            .get(crate::cache::TextureKey::Mask(key))
            .map(|(_, view, _, _)| view.clone())
    }

    /// Physical pixel dims of a cached mask (the draw rect on a hit).
    pub(crate) fn cached_mask_dims(&mut self, key: u64) -> Option<(u32, u32)> {
        self.textures
            .get(crate::cache::TextureKey::Mask(key))
            .map(|(_, _, w, h)| (*w, *h))
    }

    /// Name of the default `wgpu` adapter, when one exists. A throwaway
    /// probe like [`Self::probe_adapter`], for bench/doctor reporting;
    /// creates no device and caches nothing.
    #[must_use]
    pub fn adapter_name() -> Option<String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = futures::executor::block_on(
            instance.request_adapter(&wgpu::RequestAdapterOptions::default()),
        )
        .ok()?;
        Some(adapter.get_info().name)
    }

    /// `(hits, misses, cached bytes)` for the texture LRU (tests/bench).
    #[cfg(test)]
    pub(crate) fn texture_cache_stats(&self) -> (usize, usize, usize) {
        let (hits, misses) = self.textures.stats();
        (hits, misses, self.textures.bytes())
    }

    /// Cached mask texture for a fallback command's rasterized surface.
    pub(crate) fn mask_texture(
        &mut self,
        key: u64,
        pixels: &[u8],
        width: u32,
        height: u32,
    ) -> Option<wgpu::TextureView> {
        let cache_key = crate::cache::TextureKey::Mask(key);
        if let Some((_, view, _, _)) = self.textures.get(cache_key) {
            return Some(view.clone());
        }
        let texture = self.upload_texture(pixels, width, height)?;
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let evicted = self.textures.insert(
            cache_key,
            (texture, view.clone(), width, height),
            pixels.len(),
        );
        self.evict_bind_groups(evicted);
        Some(view)
    }

    /// CPU-rasterizes one fallback command into a reused scratch surface,
    /// sharing this renderer's resources (fonts, images, glyph cache) by
    /// swapping them in for the duration of the call.
    pub(crate) fn rasterize_fallback(
        &mut self,
        width: u32,
        height: u32,
        build: impl FnOnce(&mut PaintList<'_>),
        scale: f32,
    ) -> SurfaceBuffer {
        let width = width.clamp(1, MAX_MASK_DIM);
        let height = height.clamp(1, MAX_MASK_DIM);
        let mut scratch = self
            .scratch
            .take()
            .unwrap_or_else(|| CpuRenderer::new(width, height));
        scratch.resize(width, height);
        scratch.clear_surface();
        let shared = std::mem::take(&mut self.resources);
        let spare = scratch.take_resources();
        scratch.install_resources(shared);
        {
            let mut list = self.scratch_arena.begin_frame(scale);
            build(&mut list);
            match scratch.render(&list, &DirtyRegions::new(), Color::TRANSPARENT) {
                Ok(()) => {}
                Err(never) => match never {},
            }
        }
        let back = scratch.take_resources();
        scratch.install_resources(spare);
        self.resources = back;
        let mut surface = SurfaceBuffer::new(width, height);
        // Checked slice: a scratch-surface size disagreement yields a blank
        // mask (transparent) instead of panicking the render thread.
        let needed = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        if let Some(src) = scratch.surface().pixels().get(..needed) {
            surface.pixels_mut().copy_from_slice(src);
        }
        self.scratch = Some(scratch);
        surface
    }

    pub(crate) fn readback(&mut self) -> Result<(), String> {
        let Some(gpu) = self.device.as_mut() else {
            return Ok(());
        };
        let (width, height) = gpu.target_size;
        // BGRA targets store B,G,R,A; the mirror is RGBA — swizzle on copy.
        let bgra = matches!(
            gpu.target_format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        );
        let padded_row = (width * 4).next_multiple_of(256).max(256);
        let needed = u64::from(padded_row) * u64::from(height);
        let buffer = match gpu.readback_buffer.take() {
            Some(buffer) if buffer.size() >= needed => buffer,
            _ => gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("zelo-gpu readback"),
                size: needed,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        };
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("zelo-gpu readback encoder"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &gpu.target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        gpu.queue.submit(Some(encoder.finish()));
        let slice = buffer.slice(..needed);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        if let Err(error) = gpu.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(5)),
        }) {
            buffer.unmap();
            return Err(format!("wgpu poll failed: {error:?}"));
        }
        match receiver.recv() {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                buffer.unmap();
                return Err(format!("wgpu map failed: {error:?}"));
            }
            Err(_) => {
                buffer.unmap();
                return Err("wgpu readback channel closed".to_owned());
            }
        }
        let mapped = slice.get_mapped_range();
        self.mirror.resize(width, height);
        let row_bytes = (width * 4) as usize;
        for row in 0..height as usize {
            let src = row * padded_row as usize;
            let dst = row * row_bytes;
            if let (Some(src_slice), Some(dst_slice)) = (
                mapped.get(src..src + row_bytes),
                self.mirror.pixels_mut().get_mut(dst..dst + row_bytes),
            ) {
                dst_slice.copy_from_slice(src_slice);
                if bgra {
                    for pixel in dst_slice.as_chunks_mut::<4>().0 {
                        pixel.swap(0, 2);
                    }
                }
            }
        }
        drop(mapped);
        // The pooled buffer must be unmapped before reuse: submitting a
        // still-mapped buffer panics in wgpu on the next frame.
        buffer.unmap();
        if let Some(gpu) = self.device.as_mut() {
            gpu.readback_buffer = Some(buffer);
        }
        Ok(())
    }
}

/// Stable cache key for one fallback command's rasterized mask.
pub(super) fn command_key(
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
    pub(super) fn rasterize_path_mask(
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

/// Mask colour and draw tint for a text run. Coloured spans are painted in
/// the mask, so the base colour belongs there and the tint stays identity;
/// uncolored runs keep the colour-agnostic mask + draw-time tint fast path.
pub(crate) fn text_mask_and_tint(color: Color, has_colored_spans: bool) -> (Color, [f32; 4]) {
    if has_colored_spans {
        (color, [1.0, 1.0, 1.0, 1.0])
    } else {
        (Color::WHITE, crate::encode::rgba(color))
    }
}

/// Transparent text still carries a visible selection or caret: those rects
/// are separate shaded draws and must not be dropped with the glyph quad.
pub(crate) fn text_run_needs_work(
    color: Color,
    has_colored_spans: bool,
    has_selection: bool,
) -> bool {
    has_selection || color.a != 0 || has_colored_spans
}
