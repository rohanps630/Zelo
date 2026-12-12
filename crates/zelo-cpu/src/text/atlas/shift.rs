//! Deterministic quarter-pixel phase quantization (T35c, revised in
//! fix-batch P1/A1).
//!
//! The fractional X origin is quantized to exact quarter pixels and
//! the hinted outline is translated by that phase before zeno
//! rasterizes it, so coverage is computed analytically at the phase
//! instead of being resampled from an integer-origin mask (the old
//! post-hint box blur in X and Y). There is no vertical phase: the
//! baseline always snaps to whole pixels. Quantizing to exact
//! quarters keeps the rasterization inputs bit-identical on every
//! OS/compiler at 1.0 DPR, where shaped advances are reproducible
//! (see `docs/TYPOGRAPHY.md`); fractional scales keep integer
//! placement for the documented cross-compiler reason.

use zeno::Placement;

/// Quantizes a sub-pixel fraction to a quarter-pixel phase (0..=3).
/// Fractions rounding up to a whole pixel wrap to phase 0 — the
/// caller carries the whole pixel in its floor, so the phase is the
/// remaining fraction of the snapped origin.
pub(crate) fn quantize_phase(fraction: f32) -> u8 {
    ((fraction.clamp(0.0, 1.0) * 4.0).round() as u32 % 4) as u8
}

/// Synthesizes faux bold (T33e) by thickening coverage horizontally
/// with an integer max-filter: a stem of `k` pixels gains `k` extra
/// columns and counters shrink, the visual effect of a heavier face.
/// A zeno stroke with a fractional width instead produced
/// compiler-dependent AA coverage and broke the cross-OS golden
/// checksums; max-filter dilation is bit-identical everywhere.
/// Callers gate this to display sizes (fix-batch P1/A2): at UI
/// sizes a 1 px dilation reads as a smear, not as weight.
pub(super) fn embolden_x(
    (mask, mut place): (Vec<u8>, Placement),
    pixels: u32,
) -> (Vec<u8>, Placement) {
    if pixels == 0 {
        return (mask, place);
    }
    let width = place.width as usize;
    let height = place.height as usize;
    let grown = width + pixels as usize;
    let mut out = vec![0_u8; grown * height];
    for row in 0..height {
        for col in 0..grown {
            let mut best = 0_u8;
            for distance in 0..=pixels as usize {
                if col >= distance && col - distance < width {
                    best = best.max(mask[row * width + col - distance]);
                }
            }
            out[row * grown + col] = best;
        }
    }
    place.width += pixels;
    (out, place)
}
