//! Device setup: adapter/device creation, render-target allocation,
//! pipeline compilation, and `GpuDevice` assembly. Extracted from
//! `lib.rs`/`helpers.rs` (pure move, Phase 8) for the 550-line ratchet.

use super::*;

pub(super) fn create_device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = futures::executor::block_on(
        instance.request_adapter(&wgpu::RequestAdapterOptions::default()),
    )
    .ok()?;
    let descriptor = wgpu::DeviceDescriptor {
        required_features: crate::timing::timestamp_features_for(adapter.features()),
        ..Default::default()
    };
    futures::executor::block_on(adapter.request_device(&descriptor)).ok()
}

pub(super) fn make_target(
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

pub(super) fn build_pipeline(
    device: &wgpu::Device,
    bind_group_layout: &wgpu::BindGroupLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("zelo-gpu layout"),
        bind_group_layouts: &[Some(bind_group_layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("zelo-gpu pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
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
pub(super) fn build_gpu_device(
    device: wgpu::Device,
    queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    physical_width: u32,
    physical_height: u32,
    error_sink: crate::shared_gpu::DeviceErrorSink,
    shared_generation: u64,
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
    let sampler_linear = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("zelo-gpu sampler linear"),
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
    let dummy_view = dummy_texture.create_view(&wgpu::TextureViewDescriptor::default());
    crate::shared_gpu::install_device_handlers(&device, error_sink.clone());
    let target_size = (physical_width.max(1), physical_height.max(1));
    let target = make_target(&device, target_size.0, target_size.1, format);
    let shader_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("zelo-gpu paint"),
        source: wgpu::ShaderSource::Wgsl(crate::shader::SHADER.into()),
    });
    GpuDevice {
        device,
        queue,
        pipelines: std::collections::HashMap::new(),
        bind_group_layout,
        shader_module,
        #[cfg(test)]
        shader_modules_created: 1,
        sampler,
        sampler_linear,
        dummy_view,
        uniform_buffer: None,
        uniform_capacity: 0,
        shaded_group: None,
        textured_groups: std::collections::HashMap::new(),
        readback_buffer: None,
        device_error: error_sink,
        shared_generation,
        pass_timer: crate::timing::GpuPassTimer::disabled(),
        target,
        target_size,
        target_format: format,
    }
}
