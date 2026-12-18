//! `wgpu` surface presenter: GPU-side blit of the renderer's target texture
//! to the window's swapchain (direct-present mode), or staging-buffer upload
//! of CPU bytes (standalone/fallback mode), behind the shared `Presenter` trait.

use std::sync::Arc;

use zelo_platform::{NativeWindow as Window, PlatformError, PresentOutcome, Presenter};

use crate::shared_gpu::{DeviceErrorSink, SharedGpu, install_device_handlers};

/// Bounded redraw retries for temporary surface acquisition timeouts (V03).
const MAX_ACQUIRE_RETRIES: u32 = 3;

/// Acquired swapchain image, or why acquisition was skipped (V03).
enum Acquired {
    Frame(wgpu::SurfaceTexture),
    Skipped { occluded: bool },
}

/// Maps an acquisition skip to the presenter outcome: occlusion waits without
/// spinning, while temporary timeouts ask for bounded redraw retries.
#[must_use]
pub(crate) fn acquisition_outcome(occluded: bool, timeouts: &mut u32) -> PresentOutcome {
    if occluded {
        PresentOutcome::Skipped
    } else if *timeouts < MAX_ACQUIRE_RETRIES {
        *timeouts = timeouts.saturating_add(1);
        PresentOutcome::RetryRedraw
    } else {
        PresentOutcome::AcquisitionExhausted
    }
}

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
    device_error: DeviceErrorSink,
    /// Deferred-reconfigure ordering for suboptimal surfaces (V6-13).
    planner: crate::present_policy::PresentPlanner,
    /// Retained so a lost device/surface can be rebuilt once (V6-14);
    /// the presenter is the only side that owns the window handle.
    window: Option<Arc<Window>>,
    /// One-rebuild-then-clear-error state for device loss (V6-14).
    loss: crate::present_policy::LossRecovery,
    /// Outcome of the last present call (F01, V03); cleared on read.
    outcome: PresentOutcome,
    /// Consecutive acquisition timeout retries (V03); reset on a frame.
    acquire_timeouts: u32,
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
        let device_error: DeviceErrorSink = std::sync::Arc::new(std::sync::Mutex::new(None));
        let (surface, config, device, queue) =
            Self::create_standalone(window.clone(), width, height, device_error.clone())?;
        Ok(Self {
            device,
            queue,
            surface,
            config,
            extent: (width.max(1), height.max(1)),
            staging: None,
            staging_data: Vec::new(),
            shared: None,
            device_error,
            planner: crate::present_policy::PresentPlanner::new(),
            window: Some(window),
            loss: crate::present_policy::LossRecovery::new(),
            outcome: PresentOutcome::Presented,
            acquire_timeouts: 0,
        })
    }

    /// Standalone surface+device creation, shared by `new` and the
    /// device-loss rebuild (`rebuild_surface_device`).
    fn create_standalone(
        window: Arc<Window>,
        width: u32,
        height: u32,
        device_error: DeviceErrorSink,
    ) -> Result<
        (
            wgpu::Surface<'static>,
            wgpu::SurfaceConfiguration,
            wgpu::Device,
            wgpu::Queue,
        ),
        PlatformError,
    > {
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
        let descriptor = wgpu::DeviceDescriptor {
            required_features: crate::timing::timestamp_features_for(adapter.features()),
            ..Default::default()
        };
        let (device, queue) = futures::executor::block_on(adapter.request_device(&descriptor))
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
        install_device_handlers(&device, device_error);
        surface.configure(&device, &config);
        Ok((surface, config, device, queue))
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
        let (surface, config) = shared.populate(window.clone(), width, height)?;
        let (device, queue, _, _) = shared.device_pair().ok_or_else(|| {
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
            device_error: shared.device_error_sink(),
            shared: Some(shared),
            planner: crate::present_policy::PresentPlanner::new(),
            window: Some(window),
            loss: crate::present_policy::LossRecovery::new(),
            outcome: PresentOutcome::Presented,
            acquire_timeouts: 0,
        })
    }

    /// Acquires one surface frame under the present policy (T17, V6-13):
    /// a suboptimal frame is presented first and the surface is
    /// reconfigured at the top of the *next* acquisition (configuring
    /// may invalidate the acquired texture); outdated/lost surfaces
    /// reconfigure and retry once, timeout/occluded skip.
    fn acquire_frame(&mut self) -> Result<Acquired, PlatformError> {
        use crate::present_policy::{PresentAction, SurfaceStatus};
        if self.planner.take_reconfigure() {
            self.surface.configure(&self.device, &self.config);
        }
        for attempt in 0..2 {
            let acquired = self.surface.get_current_texture();
            let status = SurfaceStatus::from_wgpu(&acquired);
            match self.planner.after_acquire(status) {
                PresentAction::Present | PresentAction::PresentThenReconfigure => {
                    let frame = match acquired {
                        wgpu::CurrentSurfaceTexture::Success(frame)
                        | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
                        _ => return Ok(Acquired::Skipped { occluded: false }),
                    };
                    return Ok(Acquired::Frame(frame));
                }
                PresentAction::ReconfigureRetry => {
                    if attempt == 0 {
                        self.surface.configure(&self.device, &self.config);
                        continue;
                    }
                    // Still unavailable after one reconfigure: skip the
                    // frame (the runner keeps the previous frame up)
                    // rather than failing the app.
                    return Ok(Acquired::Skipped { occluded: false });
                }
                PresentAction::SkipFrame => {
                    return Ok(Acquired::Skipped {
                        occluded: status == SurfaceStatus::Occluded,
                    });
                }
                PresentAction::Fatal => {
                    return Err(PlatformError::PresentFailed(
                        "surface validation error (see device error sink)".to_owned(),
                    ));
                }
            }
        }
        Ok(Acquired::Skipped { occluded: false })
    }

    /// Drains the first recorded device error, if any.
    fn take_device_error(&self) -> Option<String> {
        self.device_error
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
    }

    /// Device-loss recovery for one present (V6-14): the policy allows
    /// exactly one surface/device rebuild; a failed rebuild or a second
    /// loss surfaces a clear present error (the platform runner's fatal
    /// path), never a retry loop. Returns `true` when this call rebuilt.
    fn recover_presenter_loss(&mut self, message: String) -> Result<bool, PlatformError> {
        use crate::present_policy::LossAction;
        match self.loss.on_loss() {
            LossAction::RebuildOnce => {
                self.rebuild_surface_device().map(|()| true).map_err(|err| {
                    self.loss.latch_fallback();
                    PlatformError::PresentFailed(format!(
                        "{message}; GPU device/surface rebuild failed: {err}"
                    ))
                })
            }
            LossAction::FallBackToCpu => Err(PlatformError::PresentFailed(format!(
                "{message}; GPU device lost and recovery exhausted"
            ))),
        }
    }

    /// Rebuilds the surface/device once at the current extent. In shared
    /// mode the rebuild goes through `SharedGpu::populate`, whose
    /// generation bump makes the renderer drop its stale device and
    /// re-adopt on the next frame; standalone mode recreates its own.
    fn rebuild_surface_device(&mut self) -> Result<(), PlatformError> {
        let Some(window) = self.window.clone() else {
            return Err(PlatformError::PresentFailed(
                "no window retained for GPU rebuild".to_owned(),
            ));
        };
        let (width, height) = self.extent;
        if let Some(shared) = self.shared.clone() {
            let (surface, config) = shared.populate(window, width, height)?;
            let (device, queue, _, _) = shared.device_pair().ok_or_else(|| {
                PlatformError::PresentFailed("shared device missing after rebuild".to_owned())
            })?;
            self.device = device;
            self.queue = queue;
            self.surface = surface;
            self.config = config;
        } else {
            let (surface, config, device, queue) =
                Self::create_standalone(window, width, height, self.device_error.clone())?;
            self.device = device;
            self.queue = queue;
            self.surface = surface;
            self.config = config;
        }
        // A pooled staging buffer belongs to the old device: reusing it on
        // the rebuilt one fails validation every frame (and the next error
        // triggers another rebuild). Drop it; the upload path creates fresh.
        self.staging = None;
        self.planner.note_configured();
        Ok(())
    }

    /// GPU-side blit of the renderer's finished target texture into the
    /// acquired swapchain frame. A size mismatch reconfigures the
    /// surface to the source size first (T17) — a mismatched source is
    /// never presented. Returns `true` when a frame was presented.
    /// Device errors are handled by the caller (`present`) before this
    /// runs, so a rebuilt device never sees a stale-device texture.
    fn present_gpu_source(
        &mut self,
        source: &wgpu::Texture,
    ) -> Result<PresentOutcome, PlatformError> {
        use crate::present_policy::{SizeAction, plan_present};
        let size = source.size();
        if plan_present(
            (size.width, size.height),
            (self.config.width, self.config.height),
        ) == SizeAction::ReconfigureToSource
        {
            self.config.width = size.width;
            self.config.height = size.height;
            self.extent = (size.width, size.height);
            self.surface.configure(&self.device, &self.config);
            self.planner.note_configured();
        }
        let frame = match self.acquire_frame()? {
            Acquired::Frame(frame) => frame,
            Acquired::Skipped { occluded } => {
                return Ok(acquisition_outcome(occluded, &mut self.acquire_timeouts));
            }
        };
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
        self.acquire_timeouts = 0;
        Ok(PresentOutcome::Presented)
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
            self.planner.note_configured();
            self.extent = (width, height);
        }
        Ok(())
    }

    fn take_present_outcome(&mut self) -> PresentOutcome {
        std::mem::take(&mut self.outcome)
    }

    fn present(&mut self, rgba: &[u8]) -> Result<(), PlatformError> {
        self.outcome = PresentOutcome::Presented;
        // Device-loss recovery runs before anything touches the device
        // (V6-14): a renderer-flagged shared loss, or a sink error since
        // the last frame, gets exactly one rebuild attempt. The staging
        // path below then uploads this frame's CPU bytes on the rebuilt
        // device; the direct path skips its stale-device texture.
        let mut rebuilt = false;
        let shared_pending = self
            .shared
            .as_ref()
            .is_some_and(|shared| shared.take_loss_pending_rebuild());
        if shared_pending {
            rebuilt =
                self.recover_presenter_loss("shared GPU device lost (renderer)".to_owned())?;
        } else if let Some(message) = self.take_device_error() {
            rebuilt = self.recover_presenter_loss(message)?;
        }
        // Direct-present mode: the renderer hands over each frame's state
        // explicitly (P0-01). A fresh target or the retained one (an
        // unchanged frame re-presents the last picture) blits GPU-side;
        // a CPU-fallback frame stages the bytes; a tick with nothing on
        // this device generation skips — the CPU mirror is never read
        // from this path (it is unallocated in direct mode).
        if let Some(shared) = &self.shared {
            use crate::shared_gpu::PresentHandoff;
            match shared.take_present() {
                PresentHandoff::Fresh(source) | PresentHandoff::Retained(source) => {
                    if rebuilt {
                        // `source` belongs to the dead device and cannot
                        // blit onto the rebuilt surface: defer this frame
                        // and request a redraw (F01).
                        self.outcome = PresentOutcome::RetryRedraw;
                        return Ok(());
                    }
                    let outcome = self.present_gpu_source(&source)?;
                    if outcome == PresentOutcome::Presented {
                        self.loss.on_success();
                    } else {
                        self.outcome = outcome;
                    }
                    return Ok(());
                }
                PresentHandoff::Skip => {
                    if rebuilt {
                        // The rebuild cleared the hand-over slot: a new
                        // frame is required even with no new input (F01).
                        self.outcome = PresentOutcome::RetryRedraw;
                    } else {
                        // V03: a skipped hand-off is not a presented frame.
                        self.outcome = PresentOutcome::Skipped;
                    }
                    return Ok(());
                }
                PresentHandoff::Cpu => {}
            }
        }
        let (width, height) = self.extent;
        let padded_row = validate_frame(rgba.len(), width, height)?;
        let total = padded_row as usize * height as usize;
        self.staging_data.resize(total, 0);
        let row_bytes = width as usize * 4;
        let bgra = crate::staging::is_bgra_format(self.config.format);
        for row in 0..height as usize {
            let src = row * row_bytes;
            let dst = row * padded_row as usize;
            if let Some(bytes) = rgba.get(src..src + row_bytes)
                && let Some(dst_bytes) = self.staging_data.get_mut(dst..dst + row_bytes)
            {
                crate::staging::copy_row(dst_bytes, bytes, bgra);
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
        let frame = match self.acquire_frame() {
            Ok(Acquired::Frame(frame)) => frame,
            Ok(Acquired::Skipped { occluded }) => {
                // Skipped frame (timeout/occluded/still unavailable):
                // keep the staging buffer pooled and the old frame up.
                self.staging = Some(buffer);
                self.outcome = acquisition_outcome(occluded, &mut self.acquire_timeouts);
                return Ok(());
            }
            Err(error) => {
                self.staging = Some(buffer);
                return Err(error);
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
        self.acquire_timeouts = 0;
        self.outcome = PresentOutcome::Presented;
        self.loss.on_success();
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
    // Widen before multiplying: `width * 4` in u32 wraps (or panics in
    // debug) for synthetic/large extents before the u64 length check above.
    let padded = u64::from(width)
        .checked_mul(4)
        .ok_or_else(|| PlatformError::PresentFailed("frame row stride overflow".to_owned()))?
        .next_multiple_of(256);
    u32::try_from(padded)
        .map_err(|_| PlatformError::PresentFailed("frame row stride overflow".to_owned()))
}

#[cfg(test)]
#[path = "presenter_tests.rs"]
mod tests;
