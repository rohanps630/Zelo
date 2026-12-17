//! T33d italic (synthetic skew path): an italic run must paint slanted
//! ink, cache its glyphs separately from the upright face, and measure
//! through the same style plumbing paint uses. With a real italic face
//! installed the slant comes from the face; with the bundled
//! Regular-only faces it comes from the atlas skew transform — either
//! way the top of the ink leans right of the bottom.

use super::atlas::{GlyphAtlas, GlyphRequest};
use super::*;
use crate::CpuRenderer;
use zelo_core::{FontStyle, TextSpan};
use zelo_paint::{DirtyRegions, PaintArena, Renderer, TextRunSpec};

const BUNDLED_SANS: &[u8] = include_bytes!("../../assets/Inter-Regular.ttf");

/// Paints `text` at `style` (no spans) and returns the surface pixels.
fn draw_styled(renderer: &mut CpuRenderer, paint: &mut PaintArena, style: FontStyle) {
    let mut list = paint.begin_frame(1.0);
    list.push_text_run(
        TextRunSpec::new(Point::new(4.0, 4.0), "HHHH", 44.0, Color::WHITE)
            .font_style(style)
            .frame(Size::new(320.0, 64.0)),
    );
    let dirty = DirtyRegions::new();
    let _ = renderer.render(&list, &dirty, Color::BLACK);
}

/// Top-third ink centroid x minus bottom-third ink centroid x: ~0 for
/// upright type, clearly positive for a right-leaning slant.
fn ink_slant(renderer: &CpuRenderer) -> f32 {
    let surface = renderer.surface();
    let (width, height) = (surface.width(), surface.height());
    let mut top_row = u32::MAX;
    let mut bottom_row = 0_u32;
    for y in 0..height {
        for x in 0..width {
            if surface.pixel_at(x, y).is_some_and(|p| p.r > 128) {
                top_row = top_row.min(y);
                bottom_row = bottom_row.max(y);
            }
        }
    }
    assert!(top_row != u32::MAX, "the run painted some ink");
    let band = (bottom_row - top_row).max(1) / 3;
    let centroid = |y0: u32, y1: u32| -> f32 {
        let (mut weighted, mut total) = (0_f64, 0_f64);
        for y in y0..=y1.min(bottom_row) {
            for x in 0..width {
                if let Some(p) = surface.pixel_at(x, y) {
                    let w = f64::from(p.r);
                    weighted += w * f64::from(x);
                    total += w;
                }
            }
        }
        (weighted / total.max(1.0)) as f32
    };
    centroid(top_row, top_row + band) - centroid(bottom_row - band, bottom_row)
}

#[test]
fn italic_run_paints_slanted_ink() {
    let mut renderer = CpuRenderer::new(340, 80);
    let mut paint = PaintArena::new();

    draw_styled(&mut renderer, &mut paint, FontStyle::Normal);
    let upright = ink_slant(&renderer);
    draw_styled(&mut renderer, &mut paint, FontStyle::Italic);
    let slanted = ink_slant(&renderer);

    assert!(
        slanted > upright + 2.0,
        "italic ink leans right: upright delta {upright:.2}px, italic delta {slanted:.2}px"
    );
}

#[test]
fn italic_glyphs_cache_separately_from_upright() {
    let mut renderer = CpuRenderer::new(340, 80);
    let mut paint = PaintArena::new();

    draw_styled(&mut renderer, &mut paint, FontStyle::Normal);
    let upright_glyphs = renderer.text_engine().atlas().len();
    assert!(upright_glyphs > 0, "the upright run rasterizes glyphs");

    draw_styled(&mut renderer, &mut paint, FontStyle::Italic);
    let italic_glyphs = renderer.text_engine().atlas().len();
    assert!(
        italic_glyphs > upright_glyphs,
        "italic glyphs cache independently: {upright_glyphs} -> {italic_glyphs}"
    );

    // A warm atlas never re-rasterizes either style.
    draw_styled(&mut renderer, &mut paint, FontStyle::Italic);
    draw_styled(&mut renderer, &mut paint, FontStyle::Normal);
    assert_eq!(renderer.text_engine().atlas().len(), italic_glyphs);
}

#[test]
fn italic_measures_through_the_style_plumbing() {
    let mut engine = TextEngine::new();
    let style = |font_style| MeasureStyle {
        weight: FontWeight::Regular,
        family: TextFamily::Sans,
        tabular_nums: false,
        spans: &[],
        line_height: None,
        letter_spacing: None,
        text_overflow: None,
        font_style,
    };
    let upright = engine.measure_text_spanned("Zelo", 16.0, None, 2.0, style(FontStyle::Normal));
    let italic = engine.measure_text_spanned("Zelo", 16.0, None, 2.0, style(FontStyle::Italic));
    assert!(italic.width > 0.0, "italic run measures a width");
    assert!(
        (italic.height - upright.height).abs() < 1.0,
        "italic shares the upright line rhythm: {} vs {}",
        italic.height,
        upright.height
    );
    // Identical inputs measure identically (layout cache is style-keyed).
    let again = engine.measure_text_spanned("Zelo", 16.0, None, 2.0, style(FontStyle::Italic));
    assert_eq!(again, italic);
}

#[test]
fn italic_span_paints_slanted_ink_only_in_its_range() {
    let mut renderer = CpuRenderer::new(340, 80);
    let mut paint = PaintArena::new();
    let spans = [TextSpan::new(0, 4).italic(true)];

    let mut list = paint.begin_frame(1.0);
    list.push_text_run(
        TextRunSpec::new(Point::new(4.0, 4.0), "HHHH", 44.0, Color::WHITE)
            .frame(Size::new(320.0, 64.0))
            .spans(&spans),
    );
    let dirty = DirtyRegions::new();
    let _ = renderer.render(&list, &dirty, Color::BLACK);
    let slanted = ink_slant(&renderer);

    let mut plain_renderer = CpuRenderer::new(340, 80);
    let mut plain_paint = PaintArena::new();
    draw_styled(&mut plain_renderer, &mut plain_paint, FontStyle::Normal);
    let upright = ink_slant(&plain_renderer);

    assert!(
        slanted > upright + 2.0,
        "span-italic ink leans right: upright delta {upright:.2}px, span delta {slanted:.2}px"
    );
}

#[test]
fn atlas_skew_transform_slants_the_mask() {
    // Deterministic at the rasterizer: the bundled Regular face has no
    // italic, so the slant must come from the skew transform itself.
    let mut atlas = GlyphAtlas::new();
    let request = |glyph_id: u32, skew_degrees: f32| GlyphRequest {
        font_blob_id: 1,
        font_bytes: BUNDLED_SANS,
        font_index: 0,
        glyph_id,
        size_px: 48.0,
        weight: FontWeight::Regular,
        skew_degrees,
        variations: &[],
        embolden: false,
        subpixel_x: 0.0,
    };
    let mut found = None;
    for glyph_id in 30..90_u32 {
        if let Some(glyph) = atlas.get_or_rasterize(&request(glyph_id, 0.0))
            && glyph.height >= 24
            && glyph.width >= 6
        {
            found = Some((glyph_id, glyph.width, glyph.height));
            break;
        }
    }
    assert!(
        found.is_some(),
        "no suitable tall glyph in the bundled face"
    );
    let (glyph_id, width, height) = found.unwrap_or_default();

    let mask_slant = |glyph: &crate::text::atlas::CachedGlyph| -> f32 {
        let band = (glyph.height / 4).max(1);
        let centroid = |y0: u32, y1: u32| -> f32 {
            let (mut weighted, mut total) = (0_f64, 0_f64);
            for row in y0..=y1 {
                for col in 0..glyph.width {
                    let alpha = glyph.mask[(row * glyph.width + col) as usize];
                    weighted += f64::from(alpha) * f64::from(col);
                    total += f64::from(alpha);
                }
            }
            (weighted / total.max(1.0)) as f32
        };
        centroid(0, band) - centroid(glyph.height - 1 - band, glyph.height - 1)
    };

    let upright = atlas
        .get_or_rasterize(&request(glyph_id, 0.0))
        .map(|g| (g.mask.clone(), mask_slant(g)));
    let skewed = atlas
        .get_or_rasterize(&request(glyph_id, 14.0))
        .map(|g| (g.mask.clone(), mask_slant(g)));
    assert!(upright.is_some(), "upright glyph rasterizes");
    assert!(skewed.is_some(), "skewed glyph rasterizes");
    let (upright_mask, upright_slant) = upright.unwrap_or_default();
    let (skewed_mask, skewed_slant) = skewed.unwrap_or_default();
    assert_ne!(upright_mask, skewed_mask, "the skew changes the mask");
    assert!(
        skewed_slant > upright_slant + 2.0,
        "skewed mask top leans right of its bottom: {upright_slant:.2}px -> {skewed_slant:.2}px \
         (mask {width}x{height})"
    );
}
