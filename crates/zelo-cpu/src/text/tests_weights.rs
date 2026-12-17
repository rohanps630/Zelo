//! Fix-batch P1/A2 weight-resolution proof: with the bundled faces
//! registered, Medium (500) and SemiBold (600) resolve to their real
//! Inter faces — no synthesis embolden, advances and ink strictly
//! ordered Regular < Medium < SemiBold < Bold — and the synthetic
//! dilation path never fires at UI sizes. Before this change,
//! Medium was Regular + a 1px max-filter and SemiBold rendered the
//! Bold outlines bit-identically (measured ink at 13px: Regular
//! 302, Medium 470, SemiBold = Bold 494).

use super::atlas::{GlyphAtlas, GlyphRequest};
use super::*;
use crate::CpuRenderer;
use zelo_paint::{DirtyRegions, PaintArena, Renderer, TextRunSpec};

const BUNDLED_SANS: &[u8] = include_bytes!("../../assets/Inter-Regular.ttf");
const WEIGHTS: [FontWeight; 4] = [
    FontWeight::Regular,
    FontWeight::Medium,
    FontWeight::SemiBold,
    FontWeight::Bold,
];

fn ink_at(weight: FontWeight) -> u64 {
    let mut renderer = CpuRenderer::new(340, 80);
    let mut paint = PaintArena::new();
    let mut list = paint.begin_frame(1.0);
    list.push_text_run(
        TextRunSpec::new(
            Point::new(4.0, 4.0),
            "Container AccessKit",
            13.0,
            Color::WHITE,
        )
        .weight(weight)
        .frame(Size::new(320.0, 64.0)),
    );
    let _ = renderer.render(&list, &DirtyRegions::new(), Color::BLACK);
    let surface = renderer.surface();
    let mut total = 0_u64;
    for y in 0..surface.height() {
        for x in 0..surface.width() {
            if let Some(pixel) = surface.pixel_at(x, y) {
                total += u64::from(pixel.r);
            }
        }
    }
    total
}

#[test]
fn bundled_weights_resolve_to_real_faces_without_synthesis() {
    let mut engine = TextEngine::new();
    let text = "Container AccessKit";
    let mut widths = Vec::new();
    for weight in WEIGHTS {
        widths.push(
            engine
                .measure_text_styled(text, 16.0, weight, None, 1.0)
                .width,
        );
        let layout = engine.build_layout(
            text,
            16.0,
            weight,
            TextFamily::Sans,
            FontStyle::Normal,
            false,
            1.0,
            None,
            &[],
            None,
            None,
        );
        for line in layout.lines() {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(run) = item else {
                    continue;
                };
                let embolden = run.run().synthesis().embolden();
                #[cfg(feature = "bundled-font")]
                assert!(
                    !embolden,
                    "{weight:?} must use a real face, not synthetic embolden"
                );
                #[cfg(not(feature = "bundled-font"))]
                let _ = embolden;
            }
        }
    }
    // Bundled Inter advances widen strictly with weight; SemiBold
    // must not share Bold's advances (it did when 600 resolved to
    // the 700 face). Host fonts vary, so only the bundled config
    // pins the strict ordering.
    #[cfg(feature = "bundled-font")]
    for pair in widths.windows(2) {
        assert!(
            pair[1] > pair[0],
            "bundled advances widen with weight: {widths:?}"
        );
    }
    #[cfg(not(feature = "bundled-font"))]
    let _ = &widths;
}

#[test]
fn bundled_weight_ink_is_strictly_ordered_at_ui_size() {
    let inks: Vec<u64> = WEIGHTS.iter().map(|&w| ink_at(w)).collect();
    for ink in &inks {
        assert!(*ink > 0, "every weight paints ink: {inks:?}");
    }
    // Medium must be distinguishable from Regular (it was a 1px
    // dilation of it) and lighter than SemiBold and Bold; SemiBold
    // must be lighter than Bold (it rendered Bold's outlines).
    #[cfg(feature = "bundled-font")]
    for pair in inks.windows(2) {
        assert!(
            pair[1] > pair[0],
            "ink strictly increases Regular<Medium<SemiBold<Bold: {inks:?}"
        );
    }
    #[cfg(not(feature = "bundled-font"))]
    let _ = &inks;
}

fn atlas_mask(glyph_id: u32, size: f32, embolden: bool) -> Vec<u8> {
    let mut atlas = GlyphAtlas::new();
    atlas
        .get_or_rasterize(&GlyphRequest {
            font_blob_id: 1,
            font_bytes: BUNDLED_SANS,
            font_index: 0,
            glyph_id,
            size_px: size,
            weight: FontWeight::Regular,
            skew_degrees: 0.0,
            variations: &[],
            embolden,
            subpixel_x: 0.0,
        })
        .map_or_else(Vec::new, |g| g.mask.clone())
}

#[test]
fn synthetic_embolden_never_dilates_at_ui_sizes() {
    // A2 gate: at 13px a requested synthetic embolden must paint
    // the undilated mask (the old `.max(1.0)` always added 1px).
    // At display size (48px, dilation >= 2px) it still thickens —
    // the measured special case covered by tests_bold.
    let mut exercised = false;
    for glyph_id in 30..90_u32 {
        let plain_13 = atlas_mask(glyph_id, 13.0, false);
        if plain_13.is_empty() {
            continue;
        }
        exercised = true;
        assert_eq!(
            atlas_mask(glyph_id, 13.0, true),
            plain_13,
            "13px glyph {glyph_id}: synthetic embolden must not dilate"
        );
        let plain_22 = atlas_mask(glyph_id, 22.0, false);
        assert_eq!(
            atlas_mask(glyph_id, 22.0, true),
            plain_22,
            "22px glyph {glyph_id}: synthetic embolden must not dilate"
        );
        let plain_48 = atlas_mask(glyph_id, 48.0, false);
        let bold_48 = atlas_mask(glyph_id, 48.0, true);
        assert!(
            !plain_48.is_empty() && bold_48 != plain_48,
            "48px glyph {glyph_id}: display-size embolden still thickens"
        );
        break;
    }
    assert!(exercised, "a suitable glyph exists in the bundled face");
}
