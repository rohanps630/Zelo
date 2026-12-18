//! Shared GPU device cell: the surface-compatible device/format created
//! by the presenter at window creation, adopted by the renderer in
//! direct-present mode, plus the shared first-error sink for device
//! handlers. Extracted from `presenter.rs` (pure move, Phase 8) so the
//! presenter retains room for present/lifecycle policy.

use std::sync::Arc;

use zelo_platform::{NativeWindow as Window, PlatformError};

use crate::presenter::negotiate_format;

/// Shared first-error sink for device error handlers.
pub(super) type DeviceErrorSink = std::sync::Arc<std::sync::Mutex<Option<String>>>;

fn record_device_error(sink: &DeviceErrorSink, message: String) {
    if let Ok(mut slot) = sink.lock()
        && slot.is_none()
    {
        *slot = Some(message);
    }
}

/// Installs uncaptured-error and device-lost handlers that record the
/// first message into `sink` instead of wgpu's default panicking
/// handler (T17). The next render/present surfaces it as an `Err`.
pub(crate) fn install_device_handlers(device: &wgpu::Device, sink: DeviceErrorSink) {
    let uncaptured_sink = sink.clone();
    device.on_uncaptured_error(std::sync::Arc::new(move |error| {
        record_device_error(&uncaptured_sink, format!("wgpu uncaptured error: {error}"));
    }));
    device.set_device_lost_callback(move |reason, message| {
        record_device_error(&sink, format!("wgpu device lost ({reason:?}): {message}"));
    });
}

/// What the presenter should show this tick (P0-01).
#[derive(Debug)]
pub(crate) enum PresentHandoff {
    /// A GPU target rendered on this tick: blit it to the swapchain.
    Fresh(wgpu::Texture),
    /// The frame did not repaint: the retained target from the last
    /// rendered frame is still the picture, so present it again.
    Retained(wgpu::Texture),
    /// The last frame was rendered by the CPU fallback: the presenter
    /// stages the CPU bytes.
    Cpu,
    /// Nothing has rendered on this device generation yet (a presenter
    /// rebuild invalidated the retained target): skip the tick.
    Skip,
}

/// The renderer → presenter hand-off slot (P0-01).
#[derive(Debug, Default)]
struct SourceSlot {
    /// The last GPU frame rendered on this device generation.
    retained: Option<wgpu::Texture>,
    /// True while `retained` is this tick's render, not yet presented.
    fresh: bool,
    /// True when the last rendered frame was a CPU-fallback frame.
    cpu_fallback: bool,
}

/// Device/format state shared between `GpuRenderer` (direct-present mode)
/// and its `WgpuPresenter`: created empty by `zelo::run_gpu`, populated by
/// the presenter at window creation with a surface-compatible device, and
/// carrying each frame's finished target texture from renderer to presenter.
pub struct SharedGpu {
    instance: wgpu::Instance,
    inner: std::sync::Mutex<Option<SharedInner>>,
    source: std::sync::Mutex<SourceSlot>,
    device_error: DeviceErrorSink,
    /// Bumped on every `install` (initial populate and each rebuild):
    /// the renderer compares the generation its device was built from
    /// and drops/re-adopts when the presenter has rebuilt (V6-14).
    generation: std::sync::atomic::AtomicU64,
    /// Set by the renderer when it drops a lost device in direct mode:
    /// the presenter (window owner) rebuilds during `present`.
    loss_pending_rebuild: std::sync::Mutex<bool>,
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
            source: std::sync::Mutex::new(SourceSlot::default()),
            device_error: std::sync::Arc::new(std::sync::Mutex::new(None)),
            generation: std::sync::atomic::AtomicU64::new(0),
            loss_pending_rebuild: std::sync::Mutex::new(false),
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
        {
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
        self.generation
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        // A new device generation invalidates the retained GPU source: every
        // texture the old device produced is gone (P0-01, V6-14). Preserve a
        // latched CPU-fallback handoff so the presenter still stages CPU
        // frames after a later presenter rebuild (V04).
        let mut source = self
            .source
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let cpu_fallback = source.cpu_fallback;
        *source = SourceSlot {
            cpu_fallback,
            ..SourceSlot::default()
        };
    }

    /// Current device generation (see the `generation` field).
    #[must_use]
    pub(crate) fn generation(&self) -> u64 {
        self.generation.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Flags that the renderer lost the shared device and the presenter
    /// should rebuild the surface/device at the next present (V6-14).
    pub(super) fn mark_loss_pending_rebuild(&self) {
        let mut slot = self
            .loss_pending_rebuild
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        *slot = true;
    }

    /// Takes (clears) the loss-pending flag.
    #[must_use]
    pub(super) fn take_loss_pending_rebuild(&self) -> bool {
        let mut slot = self
            .loss_pending_rebuild
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let pending = *slot;
        *slot = false;
        pending
    }

    /// The adopted device triple plus its generation, once populated.
    #[must_use]
    pub(crate) fn device_pair(
        &self,
    ) -> Option<(wgpu::Device, wgpu::Queue, wgpu::TextureFormat, u64)> {
        let generation = self.generation();
        self.inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .as_ref()
            .map(|inner| {
                (
                    inner.device.clone(),
                    inner.queue.clone(),
                    inner.format,
                    generation,
                )
            })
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
        *slot = SourceSlot {
            retained: Some(texture),
            fresh: true,
            cpu_fallback: false,
        };
    }

    /// Marks this tick as unchanged (P0-01): nothing repainted, so the
    /// retained target of the last rendered frame is still the picture
    /// and the presenter re-presents it. A CPU-fallback frame stays CPU
    /// until the GPU renders again.
    pub(crate) fn mark_unchanged(&self) {
        let mut slot = self
            .source
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        slot.fresh = false;
    }

    /// Marks this tick as a CPU-fallback frame (P0-01): the presenter
    /// stages the CPU bytes, and the retained GPU target is dropped so it
    /// can never replay a frame the CPU replaced.
    pub(crate) fn mark_cpu_fallback(&self) {
        let mut slot = self
            .source
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        *slot = SourceSlot {
            retained: None,
            fresh: false,
            cpu_fallback: true,
        };
    }

    /// Shared sink the device handlers record into.
    #[must_use]
    pub(crate) fn device_error_sink(&self) -> DeviceErrorSink {
        self.device_error.clone()
    }

    /// Takes the freshly rendered frame texture, drained exactly once.
    ///
    /// The retained copy stays for unchanged frames (P0-01), so a clean
    /// redraw re-presents the last target instead of reading the
    /// unallocated CPU mirror. Test-only: the presenter consumes
    /// [`Self::take_present`] (R04).
    #[cfg(test)]
    pub(crate) fn take_source(&self) -> Option<wgpu::Texture> {
        let mut slot = self
            .source
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if !slot.fresh {
            return None;
        }
        slot.fresh = false;
        slot.retained.clone()
    }

    /// Takes the direct-present source the parity checks require: a
    /// missing target is a failure, never a silent pass (P1-13).
    #[cfg(test)]
    pub(crate) fn require_source(&self) -> Result<wgpu::Texture, String> {
        self.take_source()
            .ok_or_else(|| "direct mode handed over no target".to_owned())
    }

    /// What the presenter shows this tick (P0-01): a freshly rendered
    /// target, the retained target for an unchanged frame, `Cpu` for a
    /// CPU-fallback frame, or `Skip` when this device generation has
    /// not rendered yet.
    pub(crate) fn take_present(&self) -> PresentHandoff {
        if self.format().is_none() {
            // No negotiated swapchain format: direct present is not
            // live and the CPU mirror is the frame (headless readback).
            return PresentHandoff::Cpu;
        }
        let mut slot = self
            .source
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if slot.cpu_fallback {
            return PresentHandoff::Cpu;
        }
        match slot.retained.clone() {
            None => PresentHandoff::Skip,
            Some(texture) if slot.fresh => {
                slot.fresh = false;
                PresentHandoff::Fresh(texture)
            }
            Some(texture) => PresentHandoff::Retained(texture),
        }
    }

    /// Creates the surface + surface-compatible device for `window`,
    /// installs them, and returns the configured surface.
    pub(super) fn populate(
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
        let descriptor = wgpu::DeviceDescriptor {
            required_features: crate::timing::timestamp_features_for(adapter.features()),
            ..Default::default()
        };
        let (device, queue) = futures::executor::block_on(adapter.request_device(&descriptor))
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
        install_device_handlers(&device, self.device_error.clone());
        surface.configure(&device, &config);
        self.install(device, queue, format);
        Ok((surface, config))
    }
}
