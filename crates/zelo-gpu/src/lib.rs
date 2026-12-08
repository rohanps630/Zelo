//! Opt-in `wgpu` backend for Zelo's `PaintIR`.
//!
//! Shape commands (`RoundedRect`, `LinearGradient`, `BoxShadow`) shade in
//! WGSL from the same signed-distance math as the CPU rasterizer; text, path,
//! icon, and image commands arrive as CPU-rasterized masks sampled as
//! textured quads — the cached-mask contract a native glyph atlas replaces
//! later without changing the command stream. Every frame also mirrors to a
//! CPU surface via readback, so the generic `Runtime` drives this backend
//! through the same `RenderBackend` seam as `CpuRenderer`; with no adapter
//! present the renderer degrades to the CPU rasterizer outright.

mod masks;
mod presenter;
mod render;
mod shader;

#[cfg(test)]
mod tests;

pub use presenter::WgpuPresenter;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;
use zelo_core::{Color, ImageId, PathData, PathId, Point, Rect};
use zelo_cpu::{CpuRenderer, RenderBackend, RenderResources, SurfaceBuffer};
use zelo_paint::{DirtyRegions, PaintCommand, PaintList, Renderer};

/// Byte stride reserved per draw's uniforms (dynamic-offset alignment).
const DRAW_STRIDE: u64 = 512;
/// Gradient stops carried per draw (the shader array size).
const MAX_STOPS: usize = 8;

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
}

impl Default for DrawUniforms {
    fn default() -> Self {
        Self::zeroed()
    }
}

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
        texture: wgpu::Texture,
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
    image_textures: std::collections::HashMap<ImageId, wgpu::Texture>,
}

struct GpuDevice {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    dummy_texture: wgpu::Texture,
    target: wgpu::Texture,
    target_size: (u32, u32),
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

fn make_target(device: &wgpu::Device, width: u32, height: u32) -> wgpu::Texture {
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
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn build_pipeline(
    device: &wgpu::Device,
    bind_group_layout: &wgpu::BindGroupLayout,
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
                format: wgpu::TextureFormat::Rgba8Unorm,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        cache: None,
        multiview_mask: None,
    })
}

impl GpuRenderer {
    /// Creates a GPU renderer, or `None` when no adapter/device is available
    /// (the caller then falls back to `CpuRenderer`).
    #[must_use]
    pub fn try_new(physical_width: u32, physical_height: u32) -> Option<Self> {
        let (device, queue) = create_device()?;
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("zelo-gpu bind group"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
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
        let pipeline = build_pipeline(&device, &bind_group_layout);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("zelo-gpu sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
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
        let target_size = (physical_width.max(1), physical_height.max(1));
        let target = make_target(&device, target_size.0, target_size.1);
        Some(Self {
            device: Some(GpuDevice {
                device,
                queue,
                pipeline,
                bind_group_layout,
                sampler,
                dummy_texture,
                target,
                target_size,
            }),
            fallback: CpuRenderer::new(physical_width, physical_height),
            mirror: SurfaceBuffer::new(physical_width, physical_height),
            resources: RenderResources::new(),
            clip_stack: Vec::new(),
            transform_stack: Vec::new(),
            image_textures: std::collections::HashMap::new(),
        })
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

    fn ensure_target(&mut self, width: u32, height: u32) {
        let Some(gpu) = self.device.as_mut() else {
            return;
        };
        if gpu.target_size != (width, height) {
            gpu.target = make_target(&gpu.device, width, height);
            gpu.target_size = (width, height);
        }
    }

    fn upload_texture(&mut self, pixels: &[u8], width: u32, height: u32) -> Option<wgpu::Texture> {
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

    fn image_texture(&mut self, image: ImageId) -> Option<wgpu::Texture> {
        if let Some(texture) = self.image_textures.get(&image) {
            return Some(texture.clone());
        }
        let data = self.resources.images().get(image)?.clone();
        let texture = self.upload_texture(data.pixels(), data.width(), data.height())?;
        self.image_textures.insert(image, texture.clone());
        Some(texture)
    }

    /// CPU-rasterizes one fallback command into a fresh surface (its mask).
    fn rasterize_fallback(
        &self,
        width: u32,
        height: u32,
        build: impl FnOnce(&mut PaintList<'_>),
        scale: f32,
    ) -> SurfaceBuffer {
        let width = width.max(1);
        let height = height.max(1);
        let mut scratch = CpuRenderer::new(width, height);
        // Share the main text engine's shaping via the scratch renderer's own
        // engine: glyphs still rasterize identically (same font stack).
        let mut arena = zelo_paint::PaintArena::new();
        {
            let mut list = arena.begin_frame(scale);
            build(&mut list);
            let _ = scratch.render(&list, &DirtyRegions::new(), Color::TRANSPARENT);
        }
        let mut surface = SurfaceBuffer::new(width, height);
        surface
            .pixels_mut()
            .copy_from_slice(scratch.surface().pixels());
        surface
    }

    fn readback(&mut self) {
        let Some(gpu) = self.device.as_ref() else {
            return;
        };
        let (width, height) = gpu.target_size;
        let padded_row = (width * 4).next_multiple_of(256).max(256);
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("zelo-gpu readback"),
            size: u64::from(padded_row) * u64::from(height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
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
        let slice = buffer.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        let _ = gpu.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        let Ok(Ok(())) = receiver.recv() else {
            return;
        };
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
            }
        }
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
        self.ensure_target(physical_width, physical_height);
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
