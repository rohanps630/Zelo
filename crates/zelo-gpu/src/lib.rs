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

mod encode;
mod helpers;
mod masks;
mod presenter;
mod render;
mod shader;

#[cfg(test)]
mod tests;

pub use presenter::{SharedGpu, WgpuPresenter};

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
/// Entries kept in the image/mask texture caches before a wholesale clear.
const MAX_CACHED_TEXTURES: usize = 256;

/// Per-draw uniforms; field order and padding mirror the WGSL layout exactly.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DrawUniforms {
    rect: [f32; 4],
    radius: f32,
    kind: f32,
    angle: f32,
    border_width: f32,
    fill: [f32; 4],
    border_color: [f32; 4],
    clip_rect: [f32; 4],
    clip_radius: f32,
    opacity: f32,
    stop_count: f32,
    viewport_w: f32,
    viewport_h: f32,
    _pad1: [f32; 3],
    stops: [[f32; 4]; MAX_STOPS],
    // WGSL uniform arrays stride by 16 bytes even for scalars.
    offsets: [[f32; 4]; MAX_STOPS],
    quad: [f32; 4],
}

impl Default for DrawUniforms {
    fn default() -> Self {
        Self::zeroed()
    }
}

const _: () = assert!(std::mem::size_of::<DrawUniforms>() <= DRAW_STRIDE as usize);

fn rgba(color: Color) -> [f32; 4] {
    [
        f32::from(color.r) / 255.0,
        f32::from(color.g) / 255.0,
        f32::from(color.b) / 255.0,
        f32::from(color.a) / 255.0,
    ]
}

enum Draw {
    Shaded(DrawUniforms),
    Textured {
        uniforms: DrawUniforms,
        view: wgpu::TextureView,
    },
}

/// GPU renderer with a CPU mirror surface and a full CPU fallback.
pub struct GpuRenderer {
    device: Option<GpuDevice>,
    fallback: CpuRenderer,
    mirror: SurfaceBuffer,
    resources: RenderResources,
    clip_stack: Vec<(Rect, f32)>,
    transform_stack: Vec<(Point, f32)>,
    image_textures: std::collections::HashMap<ImageId, (wgpu::Texture, wgpu::TextureView)>,
    mask_textures: std::collections::HashMap<u64, (wgpu::Texture, wgpu::TextureView)>,
    scratch: Option<CpuRenderer>,
    scratch_arena: zelo_paint::PaintArena,
    /// Pooled per-frame draw list (cleared and reused every frame).
    draws_pool: Vec<Draw>,
    /// Pooled packed-uniform buffer (cleared and reused every frame).
    packed_pool: Vec<u8>,
    /// Direct-present shared state (live `run_gpu` path); `None` headless.
    shared: Option<std::sync::Arc<SharedGpu>>,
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
    sampler: wgpu::Sampler,
    dummy_view: wgpu::TextureView,
    uniform_buffer: Option<wgpu::Buffer>,
    uniform_capacity: u64,
    shaded_groups: Vec<wgpu::BindGroup>,
    /// Textured bind groups cached by texture-view identity, so a frame
    /// creates none in steady state. Cleared when the uniform buffer is
    /// recreated (their bindings would point at the stale buffer).
    textured_groups: std::collections::HashMap<usize, wgpu::BindGroup>,
    readback_buffer: Option<wgpu::Buffer>,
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
        self.pipelines.entry(format).or_insert_with(|| {
            (
                build_pipeline(
                    &self.device,
                    &self.bind_group_layout,
                    format,
                    Some(wgpu::BlendState::ALPHA_BLENDING),
                ),
                build_pipeline(
                    &self.device,
                    &self.bind_group_layout,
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

fn create_device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = futures::executor::block_on(
        instance.request_adapter(&wgpu::RequestAdapterOptions::default()),
    )
    .ok()?;
    futures::executor::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()
}

fn make_target(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("zelo-gpu target"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn build_pipeline(
    device: &wgpu::Device,
    bind_group_layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("zelo-gpu paint"),
        source: wgpu::ShaderSource::Wgsl(shader::SHADER.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("zelo-gpu layout"),
        bind_group_layouts: &[Some(bind_group_layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("zelo-gpu pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        cache: None,
        multiview_mask: None,
    })
}

/// Assembles a `GpuDevice` on an existing device/queue pair: bind group
/// layout, sampler, dummy texture, and the offscreen target at `format`.
/// Pipelines are built lazily per format (`GpuDevice::pipelines_for`).
fn build_gpu_device(
    device: wgpu::Device,
    queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    physical_width: u32,
    physical_height: u32,
) -> GpuDevice {
    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("zelo-gpu bind group"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    // Nearest sampling: mask textures are 1:1 with destination pixels, and
    // linear filtering of straight-alpha masks darkens their edges.
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("zelo-gpu sampler"),
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });
    let dummy_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("zelo-gpu dummy"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &dummy_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &[255, 255, 255, 255],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    let dummy_view = dummy_texture.create_view(&wgpu::TextureViewDescriptor::default());
    let target_size = (physical_width.max(1), physical_height.max(1));
    let target = make_target(&device, target_size.0, target_size.1, format);
    GpuDevice {
        device,
        queue,
        pipelines: std::collections::HashMap::new(),
        bind_group_layout,
        sampler,
        dummy_view,
        uniform_buffer: None,
        uniform_capacity: 0,
        shaded_groups: Vec::new(),
        textured_groups: std::collections::HashMap::new(),
        readback_buffer: None,
        target,
        target_size,
        target_format: format,
    }
}

impl GpuRenderer {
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
        );
        Some(Self {
            device: Some(device),
            fallback: CpuRenderer::new(physical_width, physical_height),
            mirror: SurfaceBuffer::new(physical_width, physical_height),
            resources: RenderResources::new(),
            clip_stack: Vec::new(),
            transform_stack: Vec::new(),
            image_textures: std::collections::HashMap::new(),
            mask_textures: std::collections::HashMap::new(),
            scratch: None,
            scratch_arena: zelo_paint::PaintArena::new(),
            draws_pool: Vec::new(),
            packed_pool: Vec::new(),
            shared: None,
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
            fallback: CpuRenderer::new(physical_width, physical_height),
            mirror: SurfaceBuffer::new(physical_width, physical_height),
            resources: RenderResources::new(),
            clip_stack: Vec::new(),
            transform_stack: Vec::new(),
            image_textures: std::collections::HashMap::new(),
            mask_textures: std::collections::HashMap::new(),
            scratch: None,
            scratch_arena: zelo_paint::PaintArena::new(),
            draws_pool: Vec::new(),
            packed_pool: Vec::new(),
            shared: Some(shared),
        }
    }

    fn fallback_only(physical_width: u32, physical_height: u32) -> Self {
        Self {
            device: None,
            fallback: CpuRenderer::new(physical_width, physical_height),
            mirror: SurfaceBuffer::new(physical_width, physical_height),
            resources: RenderResources::new(),
            clip_stack: Vec::new(),
            transform_stack: Vec::new(),
            image_textures: std::collections::HashMap::new(),
            mask_textures: std::collections::HashMap::new(),
            scratch: None,
            scratch_arena: zelo_paint::PaintArena::new(),
            draws_pool: Vec::new(),
            packed_pool: Vec::new(),
            shared: None,
        }
    }

    /// True when a real GPU device backs this renderer.
    #[must_use]
    pub fn is_gpu(&self) -> bool {
        self.device.is_some()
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
        let format = self.render_format();
        self.ensure_target(physical_width, physical_height, format);
        self.mirror.resize(physical_width, physical_height);
        self.fallback.resize(physical_width, physical_height);
    }

    fn scratch_capacity(&self) -> (usize, usize) {
        self.fallback.scratch_capacity()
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
