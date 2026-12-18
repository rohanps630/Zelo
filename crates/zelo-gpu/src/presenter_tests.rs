use super::*;
use crate::surface_caps::negotiate_format;

#[test]
fn format_negotiation_prefers_rgba_then_bgra_non_srgb_first() {
    use wgpu::TextureFormat::*;
    assert_eq!(
        negotiate_format(&[Bgra8UnormSrgb, Rgba8UnormSrgb, Bgra8Unorm, Rgba8Unorm]),
        Some(Rgba8Unorm)
    );
    assert_eq!(
        negotiate_format(&[Bgra8UnormSrgb, Rgba8UnormSrgb]),
        Some(Rgba8UnormSrgb),
        "sRGB twins keep RGBA preference"
    );
    assert_eq!(negotiate_format(&[Bgra8Unorm]), Some(Bgra8Unorm));
    assert_eq!(negotiate_format(&[Bgra8UnormSrgb]), Some(Bgra8UnormSrgb));
    assert_eq!(negotiate_format(&[]), None);
}

#[test]
fn validate_frame_checks_length_and_stride() {
    assert_eq!(validate_frame(4 * 3 * 4, 4, 3).ok(), Some(256));
    assert!(
        validate_frame(10, 4, 3).is_err(),
        "short frames are rejected"
    );
    assert!(
        validate_frame(48, 4, 4).is_err(),
        "oversized frames are rejected"
    );
    assert!(validate_frame(usize::MAX, u32::MAX, u32::MAX).is_err());
}

#[test]
fn validate_frame_widens_before_multiplying_the_stride() {
    // The length check passes (u64 math); the u32 stride multiply used
    // to wrap in release and panic in debug. Widen first, then reject
    // the stride that cannot fit a u32, without panicking.
    let width = u32::MAX / 2;
    let len = (width as usize) * 4;
    assert!(validate_frame(len, width, 1).is_err());
}

#[test]
fn occluded_surface_does_not_spin() {
    let mut timeouts = 0;
    assert_eq!(
        acquisition_outcome(true, &mut timeouts),
        PresentOutcome::Skipped,
        "an occluded surface skips without requesting a redraw loop"
    );
    assert_eq!(timeouts, 0, "occlusion does not consume retry budget");
    for expected in [PresentOutcome::RetryRedraw; MAX_ACQUIRE_RETRIES as usize] {
        assert_eq!(acquisition_outcome(false, &mut timeouts), expected);
    }
    assert_eq!(
        acquisition_outcome(false, &mut timeouts),
        PresentOutcome::AcquisitionExhausted,
        "temporary acquisition timeouts are bounded and distinguished from occlusion"
    );
    assert_eq!(timeouts, MAX_ACQUIRE_RETRIES);
}
