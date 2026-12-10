//! Surface size limits: a resize must never expose stale bytes at the new
//! stride (T4), and oversized requests clamp inside the byte cap (T37l).

use zelo_core::Color;
use zelo_cpu::SurfaceBuffer;

#[test]
fn resize_clears_stale_bytes() {
    let mut surface = SurfaceBuffer::new(4, 4);
    for pixel in surface.pixels_mut().as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&[255, 255, 255, 255]);
    }
    surface.resize(8, 2);
    assert_eq!(surface.width(), 8);
    assert_eq!(surface.height(), 2);
    assert!(
        surface.pixels().iter().all(|byte| *byte == 0),
        "resized surface must start cleared, not stale bytes at a new stride"
    );
    assert_eq!(surface.pixel_at(0, 0), Some(Color::rgba(0, 0, 0, 0)));
}

#[test]
fn resize_to_same_size_keeps_pixels() {
    let mut surface = SurfaceBuffer::new(4, 4);
    surface.pixels_mut()[0] = 77;
    surface.resize(4, 4);
    assert_eq!(surface.pixels()[0], 77);
}

#[test]
fn overflowing_size_returns_error_without_aborting() {
    let result = SurfaceBuffer::try_new(u32::MAX, u32::MAX);
    assert!(
        matches!(result, Err(zelo_cpu::SurfaceError::SizeOverflow { .. })),
        "absurd size must error, got {result:?}"
    );
}

#[test]
fn over_cap_request_clamps_and_reports() -> Result<(), Box<dyn std::error::Error>> {
    // 20000x20000 RGBA = 1.6 GB > 512 MiB cap: clamped, reported.
    let surface = SurfaceBuffer::try_new(20_000, 20_000)?;
    assert_eq!(surface.clamp_info(), Some((20_000, 20_000)));
    assert!(
        (surface.width() as usize) * (surface.height() as usize) * 4 <= 512 * 1024 * 1024,
        "clamped surface respects the byte cap"
    );
    let exact = SurfaceBuffer::try_new(64, 48)?;
    assert_eq!(exact.clamp_info(), None);
    assert_eq!((exact.width(), exact.height()), (64, 48));
    Ok(())
}
