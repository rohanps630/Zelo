//! Staging-row conversion for CPU-byte uploads to the swapchain surface.
//!
//! The presenter uploads RGBA CPU frames, but a `Bgra8Unorm` /
//! `Bgra8UnormSrgb` surface expects blue in byte 0 and red in byte 2.
//! Rows are converted in place into the reused `staging_data` buffer, so
//! the steady-state present path allocates nothing per row or per frame.

/// Whether `format` stores blue in byte 0 and red in byte 2.
#[must_use]
pub(crate) fn is_bgra_format(format: wgpu::TextureFormat) -> bool {
    matches!(
        format,
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
    )
}

/// Copies one source row into its staging destination row.
///
/// With `bgra`, bytes 0 and 2 of each 4-byte pixel are swapped
/// (RGBA → BGRA); otherwise the row is copied verbatim (RGBA → RGBA).
/// Only the first `min(dst.len(), src.len())` bytes are written, so any
/// destination padding past the source row is left untouched. A trailing
/// partial pixel (fewer than 4 bytes) is copied verbatim.
pub(crate) fn copy_row(dst: &mut [u8], src: &[u8], bgra: bool) {
    let n = dst.len().min(src.len());
    let (Some(dst), Some(src)) = (dst.get_mut(..n), src.get(..n)) else {
        return;
    };
    if bgra {
        for (dst_pixel, src_pixel) in dst
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(src.as_chunks::<4>().0.iter())
        {
            dst_pixel[0] = src_pixel[2];
            dst_pixel[1] = src_pixel[1];
            dst_pixel[2] = src_pixel[0];
            dst_pixel[3] = src_pixel[3];
        }
        let full = dst.as_chunks::<4>().0.len() * 4;
        if let (Some(dst_tail), Some(src_tail)) = (dst.get_mut(full..), src.get(full..)) {
            dst_tail.copy_from_slice(src_tail);
        }
    } else {
        dst.copy_from_slice(src);
    }
}
