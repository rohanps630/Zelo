//! `wgpu` surface presenter: GPU-side blit of the renderer's target texture
//! to the window's swapchain (direct-present mode), or staging-buffer upload
//! of CPU bytes (standalone/fallback mode), behind the shared `Presenter` trait.

use std::sync::Arc;

use zelo_platform::{NativeWindow as Window, PlatformError, Presenter};

/// Negotiates a swapchain format from surface capabilities.
///
/// Preference order puts the non-sRGB formats first (byte-exact CPU parity,
/// no in-shader conversion), then their sRGB twins (handled by the
/// shader's output conversion). Returns `None` for an empty capability list.
#[must_use]
pub(crate) fn negotiate_format(available: &[wgpu::TextureFormat]) -> Option<wgpu::TextureFormat> {
    const PREFERENCE: [wgpu::TextureFormat; 4] = [
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureFormat::Bgra8Unorm,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        wgpu::TextureFormat::Bgra8UnormSrgb,
    ];
    PREFERENCE
        .into_iter()
        .find(|preferred| available.contains(preferred))
}

/// Device/format state shared between `GpuRenderer` (direct-present mode)
/// and its `WgpuPresenter`: created empty by `zelo::run_gpu`, populated by
/// the presenter at window creation with a surface-compatible device, and
/// carrying each frame's finished target texture from renderer to presenter.
pub struct SharedGpu {
    instance: wgpu::Instance,
    inner: std::sync::Mutex<Option<SharedInner>>,
    source: std::sync::Mutex<Option<wgpu::Texture>>,
}

impl std::fmt::Debug for SharedGpu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedGpu")
            .field("populated", &self.format().is_some())
            .finish_non_exhaustive()
    }
}

impl Default for SharedGpu {
    fn default() -> Self {
        Self::new()
    }
}

struct SharedInner {
    device: wgpu::Device,
    queue: wgpu::Queue,
    format: wgpu::TextureFormat,
}

impl SharedGpu {
    /// An empty shared cell; the presenter populates it at window creation.
    #[must_use]
    pub fn new() -> Self {
        Self {
            instance: wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle()),
            inner: std::sync::Mutex::new(None),
            source: std::sync::Mutex::new(None),
        }
    }

    /// Installs the live device/format (called by presentation setup, and
    /// directly by in-crate tests).
    pub(crate) fn install(
        &self,
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
    ) {
        let mut slot = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        *slot = Some(SharedInner {
            device,
            queue,
            format,
        });
    }

    /// The adopted device triple, once the presenter has populated it.
    #[must_use]
    pub(crate) fn device_pair(&self) -> Option<(wgpu::Device, wgpu::Queue, wgpu::TextureFormat)> {
        self.inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .as_ref()
            .map(|inner| (inner.device.clone(), inner.queue.clone(), inner.format))
    }

    /// The negotiated swapchain format, once populated.
    #[must_use]
    pub(crate) fn format(&self) -> Option<wgpu::TextureFormat> {
        self.inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .as_ref()
            .map(|inner| inner.format)
    }

    /// Hands the finished frame's target texture to the presenter.
    pub(crate) fn set_source(&self, texture: wgpu::Texture) {
        let mut slot = self
            .source
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        *slot = Some(texture);
    }

    /// Takes (drains) the pending frame texture, if any this frame.
    pub(crate) fn take_source(&self) -> Option<wgpu::Texture> {
        self.source
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
    }

    /// Creates the surface + surface-compatible device for `window`,
    /// installs them, and returns the configured surface.
    fn populate(
        &self,
        window: Arc<Window>,
        width: u32,
        height: u32,
    ) -> Result<(wgpu::Surface<'static>, wgpu::SurfaceConfiguration), PlatformError> {
        let surface = self
            .instance
            .create_surface(window)
            .map_err(|err| PlatformError::PresentFailed(err.to_string()))?;
        let adapter = futures::executor::block_on(self.instance.request_adapter(
            &wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            },
        ))
        .map_err(|err| PlatformError::WindowCreateFailed(err.to_string()))?;
        let (device, queue) =
            futures::executor::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .map_err(|err| PlatformError::WindowCreateFailed(err.to_string()))?;
        let caps = surface.get_capabilities(&adapter);
        let format = negotiate_format(&caps.formats).ok_or_else(|| {
            PlatformError::PresentFailed("surface advertises no usable format".to_owned())
        })?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_DST,
            format,
            width: width.max(1),
            height: height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes.first().copied().unwrap_or_default(),
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);
        self.install(device, queue, format);
        Ok((surface, config))
    }
}

/// Presents frames on a `wgpu` surface created from a winit window.
pub struct WgpuPresenter {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    extent: (u32, u32),
    staging: Option<wgpu::Buffer>,
    staging_data: Vec<u8>,
    /// Direct-present hand-off to the renderer; `None` in standalone mode.
    shared: Option<Arc<SharedGpu>>,
}

impl std::fmt::Debug for WgpuPresenter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WgpuPresenter")
            .field("extent", &self.extent)
            .finish_non_exhaustive()
    }
}

impl WgpuPresenter {
    /// Creates the instance/device/surface for `window` at the given extent.
    pub fn new(window: Arc<Window>, width: u32, height: u32) -> Result<Self, PlatformError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance
            .create_surface(window)
            .map_err(|err| PlatformError::PresentFailed(err.to_string()))?;
        let adapter =
            futures::executor::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            }))
            .map_err(|err| PlatformError::WindowCreateFailed(err.to_string()))?;
        let (device, queue) =
            futures::executor::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .map_err(|err| PlatformError::WindowCreateFailed(err.to_string()))?;
        let caps = surface.get_capabilities(&adapter);
        let format = negotiate_format(&caps.formats)
            .or_else(|| caps.formats.first().copied())
            .unwrap_or(wgpu::TextureFormat::Rgba8UnormSrgb);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_DST,
            format,
            width: width.max(1),
            height: height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes.first().copied().unwrap_or_default(),
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);
        Ok(Self {
            device,
            queue,
            surface,
            config,
            extent: (width.max(1), height.max(1)),
            staging: None,
            staging_data: Vec::new(),
            shared: None,
        })
    }

    /// Creates a presenter sharing `shared` with the `GpuRenderer` in
    /// direct-present mode: populates the shared device from a
    /// surface-compatible adapter and presents GPU-side.
    pub fn new_with_shared(
        shared: Arc<SharedGpu>,
        window: Arc<Window>,
        width: u32,
        height: u32,
    ) -> Result<Self, PlatformError> {
        let (surface, config) = shared.populate(window, width, height)?;
        let (device, queue, _) = shared.device_pair().ok_or_else(|| {
            PlatformError::PresentFailed("shared device missing after populate".to_owned())
        })?;
        Ok(Self {
            device,
            queue,
            surface,
            config,
            extent: (width.max(1), height.max(1)),
            staging: None,
            staging_data: Vec::new(),
            shared: Some(shared),
        })
    }

    /// GPU-side blit of the renderer's finished target texture into the
    /// acquired swapchain frame. A size mismatch (resize in flight) skips
    /// the copy for one frame; the next frame is aligned again.
    fn present_gpu_source(&self, source: &wgpu::Texture) -> Result<(), PlatformError> {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            other => {
                return Err(PlatformError::PresentFailed(format!(
                    "surface frame unavailable: {other:?}"
                )));
            }
        };
        let size = source.size();
        if size.width == self.config.width && size.height == self.config.height {
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("zelo-gpu present blit"),
                });
            encoder.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: source,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyTextureInfo {
                    texture: &frame.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::Extent3d {
                    width: size.width,
                    height: size.height,
                    depth_or_array_layers: 1,
                },
            );
            self.queue.submit(Some(encoder.finish()));
        }
        frame.present();
        Ok(())
    }
}

impl Presenter for WgpuPresenter {
    fn resize(&mut self, width: u32, height: u32) -> Result<(), PlatformError> {
        let width = width.max(1);
        let height = height.max(1);
        if self.extent != (width, height) {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
            self.extent = (width, height);
        }
        Ok(())
    }

    fn present(&mut self, rgba: &[u8]) -> Result<(), PlatformError> {
        // Direct-present mode: the renderer hands over its finished GPU
        // texture; the CPU bytes are ignored entirely (zero readback and
        // zero staging on this path). With no GPU frame this tick (CPU
        // fallback frame), fall through to the staging upload below.
        if let Some(shared) = &self.shared
            && let Some(source) = shared.take_source()
        {
            return self.present_gpu_source(&source);
        }
        let (width, height) = self.extent;
        let padded_row = validate_frame(rgba.len(), width, height)?;
        let total = padded_row as usize * height as usize;
        self.staging_data.resize(total, 0);
        let row_bytes = width as usize * 4;
        for row in 0..height as usize {
            let src = row * row_bytes;
            let dst = row * padded_row as usize;
            if let Some(bytes) = rgba.get(src..src + row_bytes) {
                self.staging_data[dst..dst + row_bytes].copy_from_slice(bytes);
            }
        }
        let buffer = match self.staging.take() {
            Some(buffer) if buffer.size() >= total as u64 => buffer,
            _ => self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("zelo-gpu staging"),
                size: total as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
        };
        self.queue.write_buffer(&buffer, 0, &self.staging_data);
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            other => {
                self.staging = Some(buffer);
                return Err(PlatformError::PresentFailed(format!(
                    "surface frame unavailable: {other:?}"
                )));
            }
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("zelo-gpu present"),
            });
        encoder.copy_buffer_to_texture(
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::TexelCopyTextureInfo {
                texture: &frame.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));
        frame.present();
        self.staging = Some(buffer);
        Ok(())
    }
}

/// Validates a frame against its extent and returns the padded row stride.
fn validate_frame(len: usize, width: u32, height: u32) -> Result<u32, PlatformError> {
    let expected = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4));
    match expected {
        Some(expected) if expected == len as u64 => {}
        _ => {
            return Err(PlatformError::PresentFailed(format!(
                "frame length {len} does not match {width}x{height} RGBA extent"
            )));
        }
    }
    let padded = u64::from(width * 4).next_multiple_of(256);
    u32::try_from(padded)
        .map_err(|_| PlatformError::PresentFailed("frame row stride overflow".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_negotiation_prefers_rgba_then_bgra_non_srgb_first() {
        use wgpu::TextureFormat::*;
        assert_eq!(
            negotiate_format(&[Bgra8UnormSrgb, Rgba8UnormSrgb, Bgra8Unorm, Rgba8Unorm]),
            Some(Rgba8Unorm)
        );
        assert_eq!(
            negotiate_format(&[Bgra8UnormSrgb, Rgba8UnormSrgb]),
            Some(Rgba8UnormSrgb),
            "sRGB twins keep RGBA preference"
        );
        assert_eq!(negotiate_format(&[Bgra8Unorm]), Some(Bgra8Unorm));
        assert_eq!(negotiate_format(&[Bgra8UnormSrgb]), Some(Bgra8UnormSrgb));
        assert_eq!(negotiate_format(&[]), None);
    }

    #[test]
    fn validate_frame_checks_length_and_stride() {
        assert_eq!(validate_frame(4 * 3 * 4, 4, 3).ok(), Some(256));
        assert!(
            validate_frame(10, 4, 3).is_err(),
            "short frames are rejected"
        );
        assert!(
            validate_frame(48, 4, 4).is_err(),
            "oversized frames are rejected"
        );
        assert!(validate_frame(usize::MAX, u32::MAX, u32::MAX).is_err());
    }
}
