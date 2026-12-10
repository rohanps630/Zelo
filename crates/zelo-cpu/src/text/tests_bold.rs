//! T33e faux bold (synthetic embolden path): when the shaped face is a
//! static Regular with no weight axis and no bolder face, parley reports
//! `synthesis.embolden()` and the atlas must thicken the outline instead
//! of painting the Regular glyph unchanged. With a real bold face
//! installed the slant/bold comes from the face; either way a Bold run
//! paints strictly more ink than the same run at Regular, and the
//! emboldened masks cache separately from the upright ones.

use super::atlas::{GlyphAtlas, GlyphRequest};
use super::*;
use crate::CpuRenderer;
use zelo_paint::{DirtyRegions, PaintArena, Renderer, TextRunSpec};

const BUNDLED_SANS: &[u8] = include_bytes!("../../assets/Inter-Regular.ttf");

fn ink_sum(renderer: &CpuRenderer) -> u64 {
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

fn draw_weighted(renderer: &mut CpuRenderer, paint: &mut PaintArena, weight: FontWeight) {
    let mut list = paint.begin_frame(1.0);
    list.push_text_run(
        TextRunSpec::new(Point::new(4.0, 4.0), "HHHH", 44.0, Color::WHITE)
            .weight(weight)
            .frame(Size::new(320.0, 64.0)),
    );
    let dirty = DirtyRegions::new();
    let _ = renderer.render(&list, &dirty, Color::BLACK);
}

#[test]
fn atlas_embolden_thickens_the_mask() {
    // Deterministic at the rasterizer: the bundled Regular face is
    // static (no wght axis), so the thickening must come from the
    // embolden stroke itself.
    let mut atlas = GlyphAtlas::new();
    let request = |glyph_id: u32, weight: FontWeight, embolden: bool| GlyphRequest {
        font_blob_id: 1,
        font_bytes: BUNDLED_SANS,
        font_index: 0,
        glyph_id,
        size_px: 48.0,
        weight,
        skew_degrees: 0.0,
        variations: &[],
        embolden,
        subpixel_x: 0.0,
        subpixel_y: 0.0,
    };
    let mut found = None;
    for glyph_id in 30..90_u32 {
        if let Some(glyph) = atlas.get_or_rasterize(&request(glyph_id, FontWeight::Regular, false))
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

    let mask_ink = |glyph: &crate::text::atlas::CachedGlyph| -> u64 {
        glyph.mask.iter().map(|&alpha| u64::from(alpha)).sum()
    };
    let regular = atlas
        .get_or_rasterize(&request(glyph_id, FontWeight::Regular, false))
        .map(|g| (g.mask.clone(), g.width, mask_ink(g)));
    let bold = atlas
        .get_or_rasterize(&request(glyph_id, FontWeight::Bold, true))
        .map(|g| (g.mask.clone(), g.width, mask_ink(g)));
    assert!(regular.is_some(), "regular glyph rasterizes");
    assert!(bold.is_some(), "emboldened glyph rasterizes");
    let (regular_mask, regular_width, regular_ink) = regular.unwrap_or_default();
    let (bold_mask, bold_width, bold_ink) = bold.unwrap_or_default();
    assert_ne!(regular_mask, bold_mask, "embolden changes the mask");
    assert!(
        bold_width >= regular_width,
        "emboldened glyph is at least as wide: {regular_width} -> {bold_width} (mask {width}x{height})"
    );
    assert!(
        bold_ink > regular_ink + regular_ink / 10,
        "emboldened glyph carries clearly more ink: {regular_ink} -> {bold_ink}"
    );

    // Emboldened masks cache independently and a warm atlas stays warm.
    let cached = atlas.len();
    let _ = atlas.get_or_rasterize(&request(glyph_id, FontWeight::Bold, true));
    let _ = atlas.get_or_rasterize(&request(glyph_id, FontWeight::Regular, false));
    assert_eq!(atlas.len(), cached, "warm atlas never re-rasterizes");
}

#[test]
fn bold_run_paints_more_ink_than_regular() {
    let mut renderer = CpuRenderer::new(340, 80);
    let mut paint = PaintArena::new();

    draw_weighted(&mut renderer, &mut paint, FontWeight::Regular);
    let regular_ink = ink_sum(&renderer);
    assert!(regular_ink > 0, "the regular run paints ink");

    draw_weighted(&mut renderer, &mut paint, FontWeight::Bold);
    let bold_ink = ink_sum(&renderer);
    assert!(
        bold_ink > regular_ink,
        "bold ink exceeds regular ink: {regular_ink} -> {bold_ink} \
         (real bold face, or synthetic embolden when the face is static)"
    );
}

#[test]
fn emboldened_glyphs_cache_separately_from_regular() {
    let mut renderer = CpuRenderer::new(340, 80);
    let mut paint = PaintArena::new();

    draw_weighted(&mut renderer, &mut paint, FontWeight::Regular);
    let regular_glyphs = renderer.text_engine().atlas().len();
    assert!(regular_glyphs > 0, "the regular run rasterizes glyphs");

    draw_weighted(&mut renderer, &mut paint, FontWeight::Bold);
    let bold_glyphs = renderer.text_engine().atlas().len();
    assert!(
        bold_glyphs > regular_glyphs,
        "bold glyphs cache independently: {regular_glyphs} -> {bold_glyphs}"
    );
}
