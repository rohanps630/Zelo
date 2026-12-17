//! Polarity-aware text-coverage contrast curve (fix-batch P1/A3).
//!
//! Glyph coverage from zeno is blended linearly in sRGB, which makes small
//! dark-on-light text read lighter than the same font in Chrome/CoreText
//! (measured: ~20% less ink at 13 px). A power-law boost `c' = c^(1/2)`
//! moves partial-coverage edge pixels toward solid without touching 0 or
//! 255, restoring ink mass toward the Chrome twin. Crucially the boost is
//! applied at *blend/upload* time and only for dark ink; light ink on a dark
//! surface keeps raw linear coverage so dark-mode text stays razor-crisp
//! instead of bloating. The curve is integer-only (a const-built lookup
//! table via integer roots), so it is bit-identical on every OS/compiler
//! and costs one table read per blended pixel — nothing per glyph at rest.

/// Gamma numerator: boosted = round(255 * (c/255)^(1/2)).
const GAMMA_NUM: u32 = 1;
/// Gamma denominator.
const GAMMA_DEN: u32 = 2;

/// Saturating `base^exp` in u128 (const-evaluable).
const fn pow_u128(base: u128, exp: u32) -> u128 {
    let mut result: u128 = 1;
    let mut i = 0;
    while i < exp {
        result = result.saturating_mul(base);
        i += 1;
    }
    result
}

/// Floor of the integer `n`-th root of `value` (Newton from above;
/// `value <= 255^n`, so 255 is a safe starting bound).
const fn nth_root_floor(value: u128, n: u32) -> u128 {
    if value == 0 {
        return 0;
    }
    let mut x: u128 = 255;
    let mut iter = 0;
    while iter < 64 {
        let denom = pow_u128(x, n - 1);
        let next = ((n - 1) as u128 * x + value / denom) / n as u128;
        if next >= x {
            break;
        }
        x = next;
        iter += 1;
    }
    while pow_u128(x + 1, n) <= value {
        x += 1;
    }
    while pow_u128(x, n) > value {
        x -= 1;
    }
    x
}

/// Builds the 256-entry boosted-alpha table: for input `i`,
/// `round(255 * (i/255)^(NUM/DEN))` computed in integers as the
/// rounded `DEN`-th root of `i^NUM * 255^(DEN-NUM)`.
const fn build_lut() -> [u8; 256] {
    let mut lut = [0_u8; 256];
    let mut i = 0_u128;
    while i <= 255 {
        let value = pow_u128(i, GAMMA_NUM) * pow_u128(255, GAMMA_DEN - GAMMA_NUM);
        let root = nth_root_floor(value, GAMMA_DEN);
        // Round to nearest: bump when (2*root+1)^DEN <= 2^DEN * value.
        let bumped = if pow_u128(2 * root + 1, GAMMA_DEN) <= pow_u128(2, GAMMA_DEN) * value {
            root + 1
        } else {
            root
        };
        lut[i as usize] = if bumped > 255 { 255 } else { bumped } as u8;
        i += 1;
    }
    lut
}

/// The boosted-alpha lookup table (const-built, zero steady-state cost).
pub(crate) static TEXT_ALPHA_LUT: [u8; 256] = build_lut();

/// Coverage of one mask byte for `ink`. Dark ink (luminance < 0.35) gets
/// the gamma lift; light ink keeps raw linear coverage.
#[must_use]
pub(crate) fn coverage_alpha(raw: u8, ink: zelo_core::Color) -> u8 {
    if ink.relative_luminance() < 0.35 {
        TEXT_ALPHA_LUT[usize::from(raw)]
    } else {
        raw
    }
}

/// Boosts the alpha channel of an RGBA mask buffer for dark ink. The GPU
/// backend applies this at mask-upload time, mirroring the CPU blend path.
pub fn boost_for_dark_ink(pixels: &mut [u8]) {
    for chunk in pixels.as_chunks_mut::<4>().0 {
        chunk[3] = TEXT_ALPHA_LUT[usize::from(chunk[3])];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lut_pins_endpoints_and_midpoints() {
        assert_eq!(TEXT_ALPHA_LUT[0], 0, "0 stays 0");
        assert_eq!(TEXT_ALPHA_LUT[255], 255, "255 stays 255");
        // sqrt(128/255)*255 = 180.7 -> 181; sqrt(64/255)*255 = 127.8 -> 128.
        assert_eq!(TEXT_ALPHA_LUT[128], 181, "mid coverage boosts up");
        assert_eq!(TEXT_ALPHA_LUT[64], 128, "quarter coverage boosts up");
        // Monotonic non-decreasing, and every interior value rises.
        for pair in TEXT_ALPHA_LUT.windows(2) {
            assert!(pair[0] <= pair[1], "LUT is monotonic");
        }
        for (raw, boosted) in TEXT_ALPHA_LUT.iter().enumerate().take(255).skip(1) {
            assert!(
                u32::from(*boosted) >= raw as u32,
                "boost never lowers coverage at {raw}"
            );
        }
    }

    #[test]
    fn dark_ink_is_boosted_but_light_ink_keeps_raw_coverage() {
        let dark = zelo_core::Color::rgb(74, 81, 96);
        let light = zelo_core::Color::rgb(241, 243, 247);
        assert!(dark.relative_luminance() < 0.35);
        assert!(light.relative_luminance() >= 0.35);
        assert_eq!(coverage_alpha(128, dark), 181, "dark ink lifts coverage");
        assert_eq!(coverage_alpha(128, light), 128, "light ink stays crisp");
        let mut rgba = [0_u8, 0, 0, 128, 0, 0, 0, 255];
        boost_for_dark_ink(&mut rgba);
        assert_eq!(rgba[3], 181);
        assert_eq!(rgba[7], 255, "solid coverage is unchanged");
    }
}
