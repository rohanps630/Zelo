//! `wgpu` surface presenter: uploads finished RGBA frames straight to the
//! window's swapchain texture, behind the shared `Presenter` trait.

use std::sync::Arc;

use winit::window::Window;
use zelo_platform::{PlatformError, Presenter};

/// Presents frames on a `wgpu` surface created from a winit window.
pub struct WgpuPresenter {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    extent: (u32, u32),
    staging: Option<wgpu::Buffer>,
    staging_data: Vec<u8>,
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
        // Frames arrive as RGBA bytes; prefer an RGBA-ordered format so the
        // copy never swaps red/blue on BGRA-first platforms.
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|format| {
                matches!(
                    format,
                    wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Rgba8Unorm
                )
            })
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
        })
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
