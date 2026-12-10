//! Sub-pixel glyph positioning (T35c deferred item): glyph origins
//! keep their fractional offset instead of snapping to whole pixels.
//! The fraction is quantized to quarter pixels and baked into the
//! rasterized mask (phase-keyed in the atlas), so a glyph at x+.5
//! paints half a pixel right of the same glyph at x+.0 — verified at
//! the mask level (centroid shift) and at the surface level.

use super::atlas::{GlyphAtlas, GlyphRequest};
use super::*;
use crate::CpuRenderer;
use zelo_paint::{DirtyRegions, PaintArena, Renderer, TextRunSpec};

const BUNDLED_SANS: &[u8] = include_bytes!("../../assets/Inter-Regular.ttf");

fn mask_centroid_x(glyph: &crate::text::atlas::CachedGlyph) -> f64 {
    let (mut weighted, mut total) = (0_f64, 0_f64);
    for row in 0..glyph.height {
        for col in 0..glyph.width {
            let alpha = glyph.mask[(row * glyph.width + col) as usize];
            weighted += f64::from(alpha) * f64::from(col);
            total += f64::from(alpha);
        }
    }
    weighted / total.max(1.0)
}

fn mask_centroid_y(glyph: &crate::text::atlas::CachedGlyph) -> f64 {
    let (mut weighted, mut total) = (0_f64, 0_f64);
    for row in 0..glyph.height {
        for col in 0..glyph.width {
            let alpha = glyph.mask[(row * glyph.width + col) as usize];
            weighted += f64::from(alpha) * f64::from(row);
            total += f64::from(alpha);
        }
    }
    weighted / total.max(1.0)
}

#[test]
fn atlas_phase_shifts_the_mask_by_the_fraction() {
    let mut atlas = GlyphAtlas::new();
    let request = |glyph_id: u32, frac_x: f32, frac_y: f32| GlyphRequest {
        font_blob_id: 1,
        font_bytes: BUNDLED_SANS,
        font_index: 0,
        glyph_id,
        size_px: 48.0,
        weight: FontWeight::Regular,
        skew_degrees: 0.0,
        variations: &[],
        embolden: false,
        subpixel_x: frac_x,
        subpixel_y: frac_y,
    };
    let mut found = None;
    for glyph_id in 30..90_u32 {
        if let Some(glyph) = atlas.get_or_rasterize(&request(glyph_id, 0.0, 0.0))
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

    // Absolute ink position = placement origin + mask-local centroid:
    // when a phase shift crosses a pixel boundary zeno moves it into
    // `left`/`top` and the mask narrows by a pixel instead.
    let mask_at = |atlas: &mut GlyphAtlas, frac_x: f32, frac_y: f32| {
        atlas
            .get_or_rasterize(&request(glyph_id, frac_x, frac_y))
            .map(|g| {
                (
                    g.mask.clone(),
                    g.width,
                    f64::from(g.left) + mask_centroid_x(g),
                    f64::from(g.top) + mask_centroid_y(g),
                )
            })
    };
    let (mask0, width0, cx0, cy0) = mask_at(&mut atlas, 0.0, 0.0).unwrap_or_default();
    let (mask_half, width_half, cx_half, _cy_half) =
        mask_at(&mut atlas, 0.5, 0.0).unwrap_or_default();
    let (mask_q, _, _, cy_q) = mask_at(&mut atlas, 0.0, 0.5).unwrap_or_default();

    assert_ne!(mask0, mask_half, "a half-pixel phase changes the mask");
    let dx = cx_half - cx0;
    assert!(
        (0.25..0.75).contains(&dx),
        "half-phase ink shifts ~0.5px right absolutely: dx={dx:.2} (mask {width}x{height}, widths {width0}->{width_half})"
    );
    assert_ne!(mask0, mask_q, "a vertical half phase changes the mask");
    let dy = cy_q - cy0;
    assert!(
        (0.25..0.75).contains(&dy),
        "vertical half-phase ink shifts ~0.5px down absolutely: dy={dy:.2}"
    );
    assert!(
        width_half.abs_diff(width0) <= 1,
        "phase shift changes width by at most a pixel: {width0} -> {width_half}"
    );

    // Phases cache separately; a warm atlas never re-rasterizes.
    let cached = atlas.len();
    let _ = mask_at(&mut atlas, 0.5, 0.0);
    let _ = mask_at(&mut atlas, 0.0, 0.0);
    assert_eq!(atlas.len(), cached, "warm atlas never re-rasterizes");
}

fn surface_centroid_x(renderer: &CpuRenderer) -> f64 {
    let surface = renderer.surface();
    let (mut weighted, mut total) = (0_f64, 0_f64);
    for y in 0..surface.height() {
        for x in 0..surface.width() {
            if let Some(pixel) = surface.pixel_at(x, y) {
                weighted += f64::from(pixel.r) * f64::from(x);
                total += f64::from(pixel.r);
            }
        }
    }
    assert!(total > 0.0, "the run paints ink");
    weighted / total
}

fn draw_at(renderer: &mut CpuRenderer, paint: &mut PaintArena, origin_x: f32) {
    let mut list = paint.begin_frame(1.0);
    list.push_text_run(
        TextRunSpec::new(Point::new(origin_x, 4.0), "HH", 44.0, Color::WHITE)
            .frame(Size::new(320.0, 64.0)),
    );
    let dirty = DirtyRegions::new();
    let _ = renderer.render(&list, &dirty, Color::BLACK);
}

#[test]
fn fractional_origin_paints_at_the_fraction_not_rounded() {
    let mut renderer = CpuRenderer::new(340, 80);
    let mut paint = PaintArena::new();

    draw_at(&mut renderer, &mut paint, 4.0);
    let at_int = surface_centroid_x(&renderer);
    // +0.25px: integer snapping would round back to 4.0 (no shift);
    // sub-pixel positioning shifts the ink by the quarter pixel.
    draw_at(&mut renderer, &mut paint, 4.25);
    let at_quarter = surface_centroid_x(&renderer);
    let delta = at_quarter - at_int;
    assert!(
        (0.1..0.45).contains(&delta),
        "quarter-pixel origin shifts ink by ~0.25px, not 0 or 1: delta={delta:.2}"
    );
}
