//! Icon masks must not depend on the platform math library.
//!
//! The round caps and joins of a stroked icon are built by `zeno` from
//! `acos`/`atan2`/`sin_cos`/`tan`. With `zeno`'s default `std` feature those
//! call the host libm, and Apple's `acosf(-1.0)` returns 3.1415925 (one ulp
//! under pi) where glibc, the MSVC CRT and the pure-Rust `libm` crate return
//! 3.1415927, which moved one anti-aliased pixel of a toggle knob's check
//! glyph at 2.0x between macOS and Linux/Windows. `zelo-cpu` builds `zeno`
//! with its `libm` feature so every OS runs the same arithmetic.

use super::*;

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[test]
fn check_icon_mask_is_platform_independent() {
    // The toggle knob's check at 2.0x (28 px, stroke 28 * 0.13): the round
    // join and caps hit `acos(-1.0)` and `acos(-0.777245)`, the inputs on
    // which Apple libm and the pure-Rust `libm` crate disagree. The pinned
    // value is the `libm` result (the one Linux and Windows also produce);
    // building `zeno` with its default `std` feature on macOS gives
    // `f57c3209cc99b7ce` instead.
    let paint = build_icon_paint(IconKind::Check, 28.0, 28.0, 28.0_f32 * 0.13);
    assert_eq!((paint.width, paint.height), (20, 17));
    assert_eq!(fnv1a(&paint.alpha), 0xf516_6711_58b2_ee93);
}
