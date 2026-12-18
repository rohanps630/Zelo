//! Opt-in `wgpu` backend for Zelo's `PaintIR`.

//!
//! Shape commands (`RoundedRect`, `LinearGradient`, `BoxShadow`) shade in
//! WGSL from the same signed-distance math as the CPU rasterizer; text, path,
//! icon, and image commands arrive as CPU-rasterized masks sampled as
//! textured quads — the cached-mask contract a native glyph atlas replaces
//! later without changing the command stream.
//!
//! Two present modes share one device implementation:
//! - **Headless/offscreen** (`try_new`): frames render to an `Rgba8Unorm`
//!   target and mirror to a CPU surface via readback, so the generic
//!   `Runtime` drives this backend through the same `RenderBackend` seam
//!   as `CpuRenderer` (`surface()`, parity tests, screenshots).
//! - **Direct present** (`with_shared`, used by `zelo::run_gpu`): the
//!   renderer adopts the surface-compatible device the presenter created,
//!   renders into a target matching the negotiated swapchain format
//!   (RGBA or BGRA, sRGB handled in-shader), and hands the texture to
//!   [`WgpuPresenter`] for a GPU-side copy — zero per-frame CPU readback
//!   and zero CPU staging. `surface()` then returns the last headless
//!   mirror (stale) and must not be treated as the presented frame.
//!
//! With no adapter present the renderer degrades to the CPU rasterizer.

mod cache;
mod device;
mod encode;
mod helpers;
mod masks;
mod present_policy;
mod presenter;
mod render;
mod shader;
mod shared_gpu;
mod staging;
mod surface_caps;
pub mod timing;

#[cfg(test)]
mod staging_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_clip;
#[cfg(test)]
mod tests_direct_source;
#[cfg(test)]
mod tests_lifecycle;
#[cfg(test)]
mod tests_multiframe;
#[cfg(test)]
mod tests_present_handoff;
#[cfg(test)]
mod tests_regression;
#[cfg(test)]
mod tests_scroll_phase;
#[cfg(test)]
mod tests_text_phase;

use encode::{DrawUniforms, rgba};

pub use presenter::WgpuPresenter;
pub use shared_gpu::SharedGpu;
pub use timing::GpuPassTimer;

use device::{build_gpu_device, build_pipeline, create_device, make_target};

use bytemuck::{Pod, Zeroable};
use zelo_core::{Color, ImageId, PathData, PathId, Point, Rect};
use zelo_cpu::{CpuRenderer, RenderBackend, RenderResources, SurfaceBuffer};
use zelo_paint::{DirtyRegions, PaintCommand, PaintList, Renderer};

/// Byte stride reserved per draw's uniforms (dynamic-offset alignment:
/// a multiple of 256, at least `size_of::<DrawUniforms>()`).
const DRAW_STRIDE: u64 = 1280;
/// Gradient stops carried per draw — the one cap shared with the CPU
/// rasterizer (`zelo_paint::MAX_GRADIENT_STOPS`), so gradients render
/// identically on every backend.
const MAX_STOPS: usize = zelo_paint::MAX_GRADIENT_STOPS;
/// Hard cap for fallback mask surfaces (hostile sizes cannot force huge allocs).
const MAX_MASK_DIM: u32 = 16384;
/// Safety cap on cached bind groups (textures themselves live in the
/// byte-budgeted LRU in `cache.rs`); cleared wholesale only past this
/// generous bound, where group recreation is still cheap.
const MAX_CACHED_TEXTURES: usize = 4096;

enum Draw {
    Shaded(DrawUniforms),
    Textured {
        uniforms: DrawUniforms,
        view: wgpu::TextureView,
        /// Stable texture identity (mask cache key or `ImageId` raw value):
        /// bind groups are cached by this, never by a pooled slot address.
        id: u64,
        /// Images sample linearly like the CPU; masks stay nearest.
        linear: bool,
    },
}

/// GPU renderer with a lazily allocated CPU mirror surface and fallback
/// (T20: direct-present mode allocates neither until actually needed).
pub struct GpuRenderer {
    device: Option<GpuDevice>,
    fallback: Option<CpuRenderer>,
    /// Starts 1x1; allocated by `resize_surface` (headless) or the first
    /// fallback/readback frame. `surface()` returns it as-is.
    mirror: SurfaceBuffer,
    /// Requested physical size (mirror source dims without allocating).
    physical_size: (u32, u32),
    resources: RenderResources,
    clip_stack: Vec<(Rect, f32, Rect, f32)>,
    transform_stack: Vec<(Point, f32)>,
    textures: cache::TextureCache<(wgpu::Texture, wgpu::TextureView, u32, u32)>,
    scratch: Option<CpuRenderer>,
    scratch_arena: zelo_paint::PaintArena,
    /// Pooled per-frame draw list (cleared and reused every frame).
    draws_pool: Vec<Draw>,
    /// Pooled packed-uniform buffer (cleared and reused every frame).
    packed_pool: Vec<u8>,
    /// Direct-present shared state (live `run_gpu` path); `None` headless.
    shared: Option<std::sync::Arc<SharedGpu>>,
    /// One-rebuild-then-CPU-fallback state for device loss (V6-14).
    loss: present_policy::LossRecovery,
    /// Test seam: the next headless rebuild attempt fails (see
    /// `tests_lifecycle`); production rebuilds go through `create_device`.
    #[cfg(test)]
    fail_next_rebuild: bool,
    #[cfg(test)]
    rebuild_attempts: u32,
}

struct GpuDevice {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// Pipelines keyed by render-target format (built lazily per format:
    /// headless `Rgba8Unorm` and the negotiated swapchain format coexist).
    pipelines: std::collections::HashMap<
        wgpu::TextureFormat,
        (wgpu::RenderPipeline, wgpu::RenderPipeline),
    >,
    bind_group_layout: wgpu::BindGroupLayout,
    /// Compiled once and shared by every format's pipeline pair (T20b).
    shader_module: wgpu::ShaderModule,
    #[cfg(test)]
    shader_modules_created: u32,
    sampler: wgpu::Sampler,
    /// Linear sampler for image draws (masks keep the nearest `sampler`).
    sampler_linear: wgpu::Sampler,
    dummy_view: wgpu::TextureView,
    uniform_buffer: Option<wgpu::Buffer>,
    uniform_capacity: u64,
    /// The single shaded bind group, identical for every shaded draw
    /// because the per-draw uniform offset is dynamic; built lazily on
    /// first use and dropped (set to `None`) when the uniform buffer is
    /// recreated.
    shaded_group: Option<wgpu::BindGroup>,
    /// Textured bind groups cached by stable texture identity
    /// (`(id, linear)`), so a frame creates none in steady state. Cleared
    /// when the uniform buffer is recreated (their bindings would point
    /// at the stale buffer); entries are removed when their texture is
    /// evicted.
    textured_groups: std::collections::HashMap<(u64, bool), wgpu::BindGroup>,
    readback_buffer: Option<wgpu::Buffer>,
    /// First uncaptured/device-lost error recorded by the handlers
    /// installed at device build; drained by the next `render` (T17).
    device_error: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    /// Shared-cell generation this device was built from (0 = standalone
    /// headless device). A presenter rebuild bumps the generation; the
    /// renderer then drops this device and re-adopts (V6-14 recovery).
    shared_generation: u64,
    /// Opt-in encoder pass timer (disabled by default; rebuilt with
    /// the device, so loss recovery can never strand stale buffers).
    pass_timer: timing::GpuPassTimer,
    target: wgpu::Texture,
    target_size: (u32, u32),
    target_format: wgpu::TextureFormat,
}

impl GpuDevice {
    /// The (shaded, textured) pipeline pair for `format`, built on first use.
    fn pipelines_for(
        &mut self,
        format: wgpu::TextureFormat,
    ) -> &(wgpu::RenderPipeline, wgpu::RenderPipeline) {
        let module = self.shader_module.clone();
        self.pipelines.entry(format).or_insert_with(|| {
            (
                build_pipeline(
                    &self.device,
                    &self.bind_group_layout,
                    &module,
                    format,
                    Some(wgpu::BlendState::ALPHA_BLENDING),
                ),
                build_pipeline(
                    &self.device,
                    &self.bind_group_layout,
                    &module,
                    format,
                    Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                ),
            )
        })
    }
}

/// Whether `format` is an sRGB-encoded swapchain/target format. Rendering
/// into one needs the shader's encoded→linear decode (the hardware
/// re-encodes on store; the clear colour is decoded likewise on the CPU
/// side) to match the CPU rasterizer's encoded bytes.
#[must_use]
pub(crate) fn format_is_srgb(format: wgpu::TextureFormat) -> bool {
    matches!(
        format,
        wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Bgra8UnormSrgb
    )
}

/// sRGB-encoded channel value (0..1) to linear-light, exact piecewise.
fn srgb_to_linear(encoded: f32) -> f32 {
    if encoded <= 0.04045 {
        encoded / 12.92
    } else {
        ((encoded + 0.055) / 1.055).powf(2.4)
    }
}

impl std::fmt::Debug for GpuRenderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GpuRenderer")
            .field("gpu", &self.device.is_some())
            .field("mirror", &self.mirror.width())
            .finish()
    }
}

impl GpuRenderer {
    /// Cheap startup probe (T19): adapter present? No device, targets,
    /// or fallback renderer are built — this replaces probing with a
    /// throwaway full `try_new` renderer in `run_gpu`.
    #[must_use]
    pub fn probe_adapter() -> bool {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        futures::executor::block_on(
            instance.request_adapter(&wgpu::RequestAdapterOptions::default()),
        )
        .is_ok()
    }

    /// Creates a GPU renderer, or `None` when no adapter/device is available
    /// (the caller then falls back to `CpuRenderer`).
    #[must_use]
    pub fn try_new(physical_width: u32, physical_height: u32) -> Option<Self> {
        let (device, queue) = create_device()?;
        let device = build_gpu_device(
            device,
            queue,
            wgpu::TextureFormat::Rgba8Unorm,
            physical_width,
            physical_height,
            std::sync::Arc::new(std::sync::Mutex::new(None)),
            0,
        );
        Some(Self {
            device: Some(device),
            fallback: None,
            mirror: SurfaceBuffer::new(1, 1),
            physical_size: (physical_width.max(1), physical_height.max(1)),
            resources: RenderResources::new(),
            clip_stack: Vec::new(),
            transform_stack: Vec::new(),
            textures: cache::TextureCache::new(cache::TEXTURE_CACHE_BUDGET_BYTES),
            scratch: None,
            scratch_arena: zelo_paint::PaintArena::new(),
            draws_pool: Vec::new(),
            packed_pool: Vec::new(),
            shared: None,
            loss: present_policy::LossRecovery::new(),
            #[cfg(test)]
            fail_next_rebuild: false,
            #[cfg(test)]
            rebuild_attempts: 0,
        })
    }

    /// Creates a renderer for the direct-present path: it adopts the
    /// surface-compatible device once the presenter populates `shared`
    /// (at window creation, before the first frame) and then renders
    /// straight to the negotiated swapchain format with no CPU readback.
    /// Until adoption it falls back to the CPU rasterizer per frame.
    #[must_use]
    pub fn with_shared(
        shared: std::sync::Arc<SharedGpu>,
        physical_width: u32,
        physical_height: u32,
    ) -> Self {
        Self {
            device: None,
            fallback: None,
            mirror: SurfaceBuffer::new(1, 1),
            physical_size: (physical_width.max(1), physical_height.max(1)),
            resources: RenderResources::new(),
            clip_stack: Vec::new(),
            transform_stack: Vec::new(),
            textures: cache::TextureCache::new(cache::TEXTURE_CACHE_BUDGET_BYTES),
            scratch: None,
            scratch_arena: zelo_paint::PaintArena::new(),
            draws_pool: Vec::new(),
            packed_pool: Vec::new(),
            shared: Some(shared),
            loss: present_policy::LossRecovery::new(),
            #[cfg(test)]
            fail_next_rebuild: false,
            #[cfg(test)]
            rebuild_attempts: 0,
        }
    }

    fn fallback_only(physical_width: u32, physical_height: u32) -> Self {
        Self {
            device: None,
            fallback: None,
            mirror: SurfaceBuffer::new(1, 1),
            physical_size: (physical_width.max(1), physical_height.max(1)),
            resources: RenderResources::new(),
            clip_stack: Vec::new(),
            transform_stack: Vec::new(),
            textures: cache::TextureCache::new(cache::TEXTURE_CACHE_BUDGET_BYTES),
            scratch: None,
            scratch_arena: zelo_paint::PaintArena::new(),
            draws_pool: Vec::new(),
            packed_pool: Vec::new(),
            shared: None,
            loss: present_policy::LossRecovery::new(),
            #[cfg(test)]
            fail_next_rebuild: false,
            #[cfg(test)]
            rebuild_attempts: 0,
        }
    }

    /// True when a real GPU device backs this renderer.
    #[must_use]
    pub fn is_gpu(&self) -> bool {
        self.device.is_some()
    }

    /// Opts this renderer into GPU pass timing: every encoded frame
    /// brackets its encoder work with timestamp queries and the
    /// result resolves a few frames later (see
    /// [`timing::GpuPassTimer`]). Off by default; enabling is a no-op
    /// when the device lacks timestamp-query support. Read results
    /// with [`Self::poll_pass_duration_ms`] — never on the present
    /// path by surprise: the caller decides when to pump.
    pub fn set_pass_timing_enabled(&mut self, enabled: bool) {
        let Some(gpu) = self.device.as_mut() else {
            return;
        };
        gpu.pass_timer = if enabled {
            let (device, queue) = (gpu.device.clone(), gpu.queue.clone());
            timing::GpuPassTimer::with_features(device.features(), &device, &queue)
        } else {
            timing::GpuPassTimer::disabled()
        };
    }

    /// True when pass timing is on and supported by this device.
    #[must_use]
    pub fn pass_timing_enabled(&self) -> bool {
        self.device
            .as_ref()
            .is_some_and(|gpu| gpu.pass_timer.is_enabled())
    }

    /// Non-blocking pass-duration pump: drives any pending timestamp
    /// readback with `PollType::Poll` (never waits) and returns the
    /// most recently resolved frame's GPU time in milliseconds, or
    /// `None` until the first result lands (and always `None` while
    /// timing is disabled/unsupported).
    pub fn poll_pass_duration_ms(&mut self) -> Option<f32> {
        let gpu = self.device.as_mut()?;
        let device = gpu.device.clone();
        gpu.pass_timer.poll_readback(&device);
        gpu.pass_timer.last_duration_ms()
    }

    /// True when device-loss recovery has latched the permanent CPU
    /// fallback for this renderer (V6-14): one rebuild was attempted
    /// (or failed) and the GPU path will not be retried.
    #[must_use]
    pub fn loss_fallback_latched(&self) -> bool {
        self.loss.is_latched()
    }

    /// Bytes currently allocated for the CPU mirror surface (T20):
    /// zero-ish (1x1) for a direct-present renderer that has not needed
    /// a mirror, full frame size once headless/fallback rendering ran.
    #[must_use]
    pub fn mirror_allocated_bytes(&self) -> usize {
        self.mirror.pixels().len()
    }

    /// Number of shaded bind groups currently held (0 or 1): shaded draws
    /// all share one group because their uniform offset is dynamic.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn shaded_group_count(&self) -> usize {
        self.device
            .as_ref()
            .and_then(|gpu| gpu.shaded_group.as_ref())
            .map_or(0, |_| 1)
    }

    /// Uploads a vector path into the shared path store.
    pub fn insert_path(&mut self, data: PathData) -> Option<PathId> {
        self.resources.paths_mut().insert(data)
    }
}

impl RenderBackend for GpuRenderer {
    fn new_surface(physical_width: u32, physical_height: u32) -> Self {
        Self::try_new(physical_width, physical_height)
            .unwrap_or_else(|| Self::fallback_only(physical_width, physical_height))
    }

    fn resources(&mut self) -> &mut RenderResources {
        &mut self.resources
    }

    fn surface(&self) -> &SurfaceBuffer {
        &self.mirror
    }

    fn resize_surface(&mut self, physical_width: u32, physical_height: u32) {
        self.physical_size = (physical_width.max(1), physical_height.max(1));
        let format = self.render_format();
        self.ensure_target(physical_width, physical_height, format);
        // Direct-present mode never reads the mirror back: keep it
        // unallocated there. Headless mode's surface is the frame.
        if self.shared.is_none() {
            self.mirror.resize(physical_width, physical_height);
        }
        if let Some(fallback) = self.fallback.as_mut() {
            fallback.resize(physical_width, physical_height);
        }
    }

    fn scratch_capacity(&self) -> (usize, usize) {
        self.fallback
            .as_ref()
            .map_or((0, 0), CpuRenderer::scratch_capacity)
    }

    /// P0-01: nothing repainted this tick, so the retained GPU target of
    /// the last rendered frame is still the picture the presenter shows.
    fn frame_unchanged(&mut self) {
        if let Some(shared) = &self.shared {
            shared.mark_unchanged();
        }
    }

    /// P0-01: a presenter rebuild bumps the shared generation, which
    /// makes the adopted device (or the retained target) stale — the
    /// runtime then renders in full instead of taking the idle fast path.
    fn surface_stale(&self) -> bool {
        // F02: latched CPU fallback repaints fully itself and never re-adopts.
        if self.loss.is_latched() {
            return false;
        }
        let Some(shared) = &self.shared else {
            return false;
        };
        if shared.format().is_none() {
            // Headless-shared (no negotiated swapchain format) never
            // adopts: the mirror readback is the frame either way.
            return false;
        }
        self.device
            .as_ref()
            .is_none_or(|gpu| gpu.shared_generation != shared.generation())
    }
}

impl Renderer for GpuRenderer {
    type Error = String;

    fn render(
        &mut self,
        paint: &PaintList<'_>,
        dirty: &DirtyRegions,
        clear_color: Color,
    ) -> Result<(), Self::Error> {
        self.render_inner(paint, dirty, clear_color)
    }
}
