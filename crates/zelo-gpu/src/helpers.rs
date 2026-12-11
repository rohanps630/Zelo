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
    /// (direct-present mode). Returns `true` when a device is available.
    pub(crate) fn adopt_shared(&mut self) -> bool {
        if self.device.is_some() {
            return true;
        }
        let Some((device, queue, format)) =
            self.shared.as_ref().and_then(|shared| shared.device_pair())
        else {
            return false;
        };
        let (width, height) = (self.physical_size.0.max(1), self.physical_size.1.max(1));
        self.device = Some(build_gpu_device(device, queue, format, width, height));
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
