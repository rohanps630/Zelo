//! Deterministic quarter-pixel mask phase (T35c).
//!
//! Glyphs rasterize at integer coordinates so coverage is bit-identical
//! on every OS and compiler; the fractional part of the origin is then
//! applied by redistributing coverage between neighbouring pixels with
//! integer quarter weights. Rasterizing at fractional path coordinates
//! instead makes zeno's antialiasing drift across platforms, which
//! broke the cross-OS golden checksums.

use zeno::Placement;

/// Quantizes a sub-pixel fraction to a quarter-pixel phase (0..=3).
/// Fractions rounding up to a whole pixel wrap to phase 0 — the
/// caller carries the whole pixel in its floor, so the phase is the
/// remaining fraction of the snapped origin.
/// Synthesizes faux bold (T33e) by thickening coverage horizontally
/// with an integer max-filter: a stem of `k` pixels gains `k` extra
/// columns and counters shrink, the visual effect of a heavier face.
/// A zeno stroke with a fractional width instead produced
/// compiler-dependent AA coverage and broke the cross-OS golden
/// checksums; max-filter dilation is bit-identical everywhere.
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

pub(crate) fn quantize_phase(fraction: f32) -> u8 {
    ((fraction.clamp(0.0, 1.0) * 4.0).round() as u32 % 4) as u8
}

/// Shifts a coverage mask by a quarter-pixel phase: coverage moves
/// from each pixel into its right/lower neighbour. The box grows one
/// pixel right/bottom; `left`/`top` stay put so callers still blit at
/// `floor(origin)`.
pub(super) fn shift_mask(
    (mut mask, mut place): (Vec<u8>, Placement),
    phase_x: u8,
    phase_y: u8,
) -> (Vec<u8>, Placement) {
    if phase_x != 0 {
        let k = u32::from(phase_x);
        let width = place.width as usize;
        let height = place.height as usize;
        let mut shifted = vec![0_u8; (width + 1) * height];
        for row in 0..height {
            for col in 0..=width {
                let current = if col == width {
                    0
                } else {
                    mask[row * width + col]
                };
                let previous = if col == 0 {
                    0
                } else {
                    mask[row * width + (col - 1)]
                };
                let alpha = ((4 - k) * u32::from(current) + k * u32::from(previous) + 2) / 4;
                shifted[row * (width + 1) + col] = alpha as u8;
            }
        }
        mask = shifted;
        place.width += 1;
    }
    if phase_y != 0 {
        let k = u32::from(phase_y);
        let width = place.width as usize;
        let height = place.height as usize;
        let mut shifted = vec![0_u8; width * (height + 1)];
        for row in 0..=height {
            for col in 0..width {
                let current = if row == height {
                    0
                } else {
                    mask[row * width + col]
                };
                let previous = if row == 0 {
                    0
                } else {
                    mask[(row - 1) * width + col]
                };
                let alpha = ((4 - k) * u32::from(current) + k * u32::from(previous) + 2) / 4;
                shifted[row * width + col] = alpha as u8;
            }
        }
        mask = shifted;
        place.height += 1;
    }
    (mask, place)
}
