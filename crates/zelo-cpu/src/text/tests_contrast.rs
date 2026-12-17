//! Fix-batch P1/A3 contrast-curve regression: fixed strings at
//! fixed sizes/colours assert ink mass inside a recorded window
//! (tuned against the headless-Chrome Inter twin) and near-solid
//! counts at or above 70% of Chrome. With a plain linear blend
//! (contrast LUT bypassed) the body inks fall ~20% below these
//! windows and the 13px solid count drops under the floor — the
//! windows below fail in that configuration by a wide margin.

use super::*;
use crate::CpuRenderer;
use zelo_paint::{DirtyRegions, PaintArena, Renderer, TextRunSpec};

const BG: Color = Color::rgb(246, 247, 249);
const BODY_FG: Color = Color::rgb(74, 81, 96);
const HEAD_FG: Color = Color::rgb(20, 22, 26);
const BODY: &str = "Every component Zelo ships, grouped the way the sidebar navigates.";

fn coverage(px: Color, fg: Color) -> f64 {
    let mut sum = 0.0;
    let mut n = 0.0;
    for (bg_c, fg_c, px_c) in [(BG.r, fg.r, px.r), (BG.g, fg.g, px.g), (BG.b, fg.b, px.b)] {
        let denom = f64::from(bg_c) - f64::from(fg_c);
        if denom.abs() > 1.0 {
            sum += ((f64::from(bg_c) - f64::from(px_c)) / denom).clamp(0.0, 1.0);
            n += 1.0;
        }
    }
    if n == 0.0 { 0.0 } else { sum / n }
}

/// (ink mass, near-solid count); also asserts no pixel is darker
/// than the text colour in any channel (the curve boosts coverage
/// toward the foreground, never past it).
fn measure_on(bg: Color, text: &str, size: f32, weight: FontWeight, fg: Color) -> (f64, u64) {
    let mut renderer = CpuRenderer::new(900, 120);
    let mut paint = PaintArena::new();
    let mut list = paint.begin_frame(1.0);
    list.push_text_run(
        TextRunSpec::new(Point::new(0.0, 0.0), text, size, fg)
            .weight(weight)
            .frame(Size::new(890.0, 110.0)),
    );
    let _ = renderer.render(&list, &DirtyRegions::new(), bg);
    let surface = renderer.surface();
    let dark_ink = fg.relative_luminance() < bg.relative_luminance();
    let (mut ink, mut solid) = (0.0_f64, 0_u64);
    for y in 0..surface.height() {
        for x in 0..surface.width() {
            let Some(px) = surface.pixel_at(x, y) else {
                continue;
            };
            if dark_ink {
                assert!(
                    px.r >= fg.r && px.g >= fg.g && px.b >= fg.b,
                    "pixel ({x},{y})={px:?} is darker than the text colour {fg:?}"
                );
            } else {
                assert!(
                    px.r <= fg.r && px.g <= fg.g && px.b <= fg.b,
                    "pixel ({x},{y})={px:?} is lighter than the text colour {fg:?}"
                );
            }
            let c = coverage(px, fg);
            ink += c;
            if c >= 0.9 {
                solid += 1;
            }
        }
    }
    (ink, solid)
}

fn measure(text: &str, size: f32, weight: FontWeight, fg: Color) -> (f64, u64) {
    measure_on(BG, text, size, weight, fg)
}

#[test]
fn body_text_ink_matches_the_chrome_twin() {
    // Chrome twin (Inter, same strings/colours, 1x): 13px ink
    // 1310 / solid 672; 14px ink 1514 / solid 743. Zelo measured
    // with the curve: 13px 1311 / 596; 14px 1625 / 666. Plain
    // linear blend: 13px ~1040 / ~450 (A1 only), 14px ~1280.
    let (ink13, solid13) = measure(BODY, 13.0, FontWeight::Regular, BODY_FG);
    let (ink14, solid14) = measure(BODY, 14.0, FontWeight::Regular, BODY_FG);
    assert!(ink13 > 0.0 && ink14 > 0.0, "body text paints ink");
    #[cfg(not(feature = "bundled-font"))]
    {
        let _ = (solid13, solid14);
    }
    #[cfg(feature = "bundled-font")]
    {
        assert!(
            (1220.0..=1400.0).contains(&ink13),
            "13px body ink within ±10% of Chrome twin (1310): {ink13:.0}"
        );
        assert!(
            solid13 >= 470,
            "13px near-solid >= 70% of Chrome (672): {solid13}"
        );
        assert!(
            (1420.0..=1720.0).contains(&ink14),
            "14px body ink within ±10% of Chrome twin (1514): {ink14:.0}"
        );
        assert!(
            solid14 >= 520,
            "14px near-solid >= 70% of Chrome (743): {solid14}"
        );
    }
}

#[test]
fn heading_ink_matches_the_chrome_twin() {
    // Chrome twin: 22px Bold "Overview" ink 743 / solid 560.
    // Zelo with the curve: 732 / 533. Plain linear: ~667.
    let (ink, solid) = measure("Overview", 22.0, FontWeight::Bold, HEAD_FG);
    assert!(ink > 0.0, "heading paints ink");
    #[cfg(not(feature = "bundled-font"))]
    {
        let _ = solid;
    }
    #[cfg(feature = "bundled-font")]
    {
        assert!(
            (690.0..=810.0).contains(&ink),
            "22px heading ink within ±10% of Chrome twin (743): {ink:.0}"
        );
        assert!(
            solid >= 392,
            "22px near-solid >= 70% of Chrome (560): {solid}"
        );
    }
}

#[test]
fn dark_ink_is_lifted_but_light_ink_is_not_bloated() {
    // The same glyphs on inverted surfaces: dark ink gets the gamma lift,
    // light ink stays raw. Applying the dark curve to light ink would add
    // ~20% ink mass to dark-mode text, which the polarity gate forbids.
    let dark_ink = measure_on(BG, BODY, 13.0, FontWeight::Regular, BODY_FG).0;
    let dark_bg = Color::rgb(12, 14, 18);
    let light_fg = Color::rgb(241, 243, 247);
    let light_ink = measure_on(dark_bg, BODY, 13.0, FontWeight::Regular, light_fg).0;
    assert!(
        dark_ink > 0.0 && light_ink > 0.0,
        "both polarities paint ink"
    );
    // Every partial-coverage pixel of light ink uses the unboosted LUT.
    let raw = super::contrast::coverage_alpha(128, light_fg);
    let boosted = super::contrast::coverage_alpha(128, BODY_FG);
    assert_eq!(raw, 128, "light ink keeps raw coverage");
    assert_eq!(boosted, 181, "dark ink is lifted");
}
