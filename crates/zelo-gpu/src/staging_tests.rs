//! Host-side tests for the staging row swizzle (no adapter needed).

use crate::staging::{copy_row, is_bgra_format};

#[test]
fn staging_bgra_swizzles_red_pixel() {
    // RGBA red must land as BGRA blue-channel-first: [0, 0, 255, 255].
    // A verbatim copy leaves [255, 0, 0, 255] and fails this test.
    let mut dst = [0u8; 4];
    copy_row(&mut dst, &[255, 0, 0, 255], true);
    assert_eq!(dst, [0, 0, 255, 255]);
}

#[test]
fn staging_bgra_swizzles_each_pixel_and_keeps_green_alpha() {
    let mut dst = [0u8; 8];
    copy_row(&mut dst, &[10, 20, 30, 40, 1, 2, 3, 4], true);
    assert_eq!(dst, [30, 20, 10, 40, 3, 2, 1, 4]);
}

#[test]
fn staging_rgba_copies_verbatim() {
    let mut dst = [0u8; 8];
    copy_row(&mut dst, &[255, 0, 0, 255, 10, 20, 30, 40], false);
    assert_eq!(dst, [255, 0, 0, 255, 10, 20, 30, 40]);
}

#[test]
fn staging_bgra_leaves_row_padding_untouched() {
    // Destination row is 12 bytes (2 pixels + 4 padding sentinels);
    // only the 8 source bytes may be written.
    let mut dst = [0xAAu8; 12];
    copy_row(&mut dst, &[255, 0, 0, 255, 10, 20, 30, 40], true);
    assert_eq!(
        dst,
        [0, 0, 255, 255, 30, 20, 10, 40, 0xAA, 0xAA, 0xAA, 0xAA]
    );
}

#[test]
fn staging_rgba_leaves_row_padding_untouched() {
    let mut dst = [0xAAu8; 12];
    copy_row(&mut dst, &[255, 0, 0, 255, 10, 20, 30, 40], false);
    assert_eq!(
        dst,
        [255, 0, 0, 255, 10, 20, 30, 40, 0xAA, 0xAA, 0xAA, 0xAA]
    );
}

#[test]
fn staging_format_detection_matches_bgra_variants_only() {
    assert!(is_bgra_format(wgpu::TextureFormat::Bgra8Unorm));
    assert!(is_bgra_format(wgpu::TextureFormat::Bgra8UnormSrgb));
    assert!(!is_bgra_format(wgpu::TextureFormat::Rgba8Unorm));
    assert!(!is_bgra_format(wgpu::TextureFormat::Rgba8UnormSrgb));
}
