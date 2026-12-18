//! Surface capability validation shared by the standalone and shared
//! presenters (A06). Both construction paths build their configuration here,
//! so an unsupported surface usage fails cleanly before `configure`.

use zelo_platform::PlatformError;

/// Texture usages both presentation paths need: render attachment for the
/// swapchain image, and copy destination for GPU blits and CPU staging.
#[must_use]
pub(crate) const fn required_surface_usages() -> wgpu::TextureUsages {
    wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::COPY_DST)
}

/// Validates the surface usage flags before configuration (A06): a surface
/// lacking `COPY_DST` (or `RENDER_ATTACHMENT`) would fail inside wgpu's
/// validation with an opaque `UnsupportedUsage` error.
pub(crate) fn validate_surface_usages(usages: wgpu::TextureUsages) -> Result<(), PlatformError> {
    let required = required_surface_usages();
    if usages.contains(required) {
        return Ok(());
    }
    Err(PlatformError::PresentFailed(format!(
        "GPU surface does not support required usages {required:?} (available: {usages:?})"
    )))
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

/// Builds the surface configuration from raw capability lists, rejecting
/// unsupported usages and missing formats first (A06).
pub(crate) fn surface_config_for(
    formats: &[wgpu::TextureFormat],
    usages: wgpu::TextureUsages,
    alpha_modes: &[wgpu::CompositeAlphaMode],
    width: u32,
    height: u32,
) -> Result<wgpu::SurfaceConfiguration, PlatformError> {
    validate_surface_usages(usages)?;
    let format = negotiate_format(formats).ok_or_else(|| {
        PlatformError::PresentFailed("surface advertises no usable format".to_owned())
    })?;
    Ok(wgpu::SurfaceConfiguration {
        usage: required_surface_usages(),
        format,
        width: width.max(1),
        height: height.max(1),
        present_mode: wgpu::PresentMode::AutoVsync,
        alpha_mode: alpha_modes.first().copied().unwrap_or_default(),
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
    })
}

#[cfg(test)]
#[path = "surface_caps_tests.rs"]
mod tests;
