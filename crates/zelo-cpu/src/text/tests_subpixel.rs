//! Sub-pixel glyph positioning (T35c deferred item, revised by
//! fix-batch P1/A1): glyph X origins keep their fractional offset,
//! quantized to quarter pixels and rasterized at the phase in the
//! atlas (phase-keyed), so a glyph at x+.5 paints half a pixel
//! right of the same glyph at x+.0 — verified at the mask level
//! (centroid shift) and at the surface level. Y origins always snap
//! whole: a vertical phase request must produce the phase-0 mask.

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
    let request = |glyph_id: u32, frac_x: f32| GlyphRequest {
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

    // Absolute ink position = placement origin + mask-local centroid:
    // when a phase shift crosses a pixel boundary zeno moves it into
    // `left`/`top` and the mask narrows by a pixel instead.
    let mask_at = |atlas: &mut GlyphAtlas, frac_x: f32| {
        atlas.get_or_rasterize(&request(glyph_id, frac_x)).map(|g| {
            (
                g.mask.clone(),
                g.width,
                f64::from(g.left) + mask_centroid_x(g),
                f64::from(g.top) + mask_centroid_y(g),
            )
        })
    };
    let (mask0, width0, cx0, cy0) = mask_at(&mut atlas, 0.0).unwrap_or_default();
    let (mask_half, width_half, cx_half, cy_half) = mask_at(&mut atlas, 0.5).unwrap_or_default();

    assert_ne!(mask0, mask_half, "a half-pixel phase changes the mask");
    let dx = cx_half - cx0;
    assert!(
        (0.25..0.75).contains(&dx),
        "half-phase ink shifts ~0.5px right absolutely: dx={dx:.2} (mask {width}x{height}, widths {width0}->{width_half})"
    );
    // A1: the X phase translation leaves Y untouched (there is no
    // vertical phase to request any more).
    let dy = cy_half - cy0;
    assert!(
        dy.abs() < 0.2,
        "X phase leaves vertical ink put (a Y phase would move it ~0.5): dy={dy:.2}"
    );
    assert!(
        width_half.abs_diff(width0) <= 1,
        "phase shift changes width by at most a pixel: {width0} -> {width_half}"
    );

    // Phases cache separately; a warm atlas never re-rasterizes.
    let cached = atlas.len();
    let _ = mask_at(&mut atlas, 0.5);
    let _ = mask_at(&mut atlas, 0.0);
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
fn container_origins_are_pixel_snapped_for_cross_os_determinism() {
    let mut renderer = CpuRenderer::new(340, 80);
    let mut paint = PaintArena::new();

    draw_at(&mut renderer, &mut paint, 4.0);
    let at_int = surface_centroid_x(&renderer);
    draw_at(&mut renderer, &mut paint, 4.25);
    let at_quarter = surface_centroid_x(&renderer);
    let delta = (at_quarter - at_int).abs();
    assert!(
        delta < 0.1,
        "container fractions snap to whole pixels so tiny cross-platform layout drift \
         cannot flip a glyph phase: delta={delta:.2}"
    );
}

#[test]
fn shaped_glyph_advances_carry_subpixel_phases() {
    // The sub-pixel positioning that remains is on glyph advances
    // (parley shapes with the deterministic bundled font), not on the
    // container origin. Multiple distinct quarter phases from one run
    // prove the phase-keyed atlas is actually exercised by painting.
    let mut engine = TextEngine::new();
    let layout = engine.build_layout(
        "AVAVAWA",
        37.0,
        FontWeight::Regular,
        TextFamily::Sans,
        FontStyle::Normal,
        false,
        1.0,
        None,
        &[],
        None,
        None,
    );
    let mut phases = std::collections::BTreeSet::new();
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(run) = item else {
                continue;
            };
            for glyph in run.positioned_glyphs() {
                phases.insert((
                    glyph.id,
                    super::atlas::shift::quantize_phase(glyph.x.fract()),
                ));
            }
        }
    }
    assert!(
        phases.iter().any(|(_, phase)| *phase != 0),
        "shaped advances have non-zero quarter phases: {phases:?}"
    );

    let mut renderer = CpuRenderer::new(340, 80);
    let mut paint = PaintArena::new();
    let mut list = paint.begin_frame(1.0);
    list.push_text_run(
        TextRunSpec::new(Point::new(4.0, 4.0), "AVAVAWA", 37.0, Color::WHITE)
            .frame(Size::new(320.0, 64.0)),
    );
    let _ = renderer.render(&list, &DirtyRegions::new(), Color::BLACK);
    assert!(
        renderer.text_engine().atlas().len() >= phases.len(),
        "each distinct (glyph, phase) pair caches its own mask"
    );
}

fn surface_centroid_y(renderer: &CpuRenderer) -> f64 {
    let surface = renderer.surface();
    let (mut weighted, mut total) = (0_f64, 0_f64);
    for y in 0..surface.height() {
        for x in 0..surface.width() {
            if let Some(pixel) = surface.pixel_at(x, y) {
                weighted += f64::from(pixel.r) * f64::from(y);
                total += f64::from(pixel.r);
            }
        }
    }
    assert!(total > 0.0, "the run paints ink");
    weighted / total
}

#[test]
fn vertical_centering_snaps_to_whole_pixels_and_frames_are_deterministic() {
    // A1 surface proof: a 1px-taller centered frame moves the
    // baseline by half a pixel. With Y snapped whole the ink
    // centroid moves by a whole pixel (or not at all); a vertical
    // quarter-phase resample would move it by ~0.5 and blur rows.
    let draw_centered = |renderer: &mut CpuRenderer, paint: &mut PaintArena, frame_h: f32| {
        let mut list = paint.begin_frame(1.0);
        list.push_text_run(
            TextRunSpec::new(Point::new(4.0, 4.0), "HH", 44.0, Color::WHITE)
                .frame(Size::new(320.0, frame_h))
                .center_vertical(true),
        );
        let _ = renderer.render(&list, &DirtyRegions::new(), Color::BLACK);
    };
    let mut renderer = CpuRenderer::new(340, 80);
    let mut paint = PaintArena::new();
    draw_centered(&mut renderer, &mut paint, 64.0);
    let at_64 = surface_centroid_y(&renderer);
    let first_frame_pixels = renderer.surface().pixels().to_vec();
    // Warm-atlas determinism: the identical frame is bit-identical.
    draw_centered(&mut renderer, &mut paint, 64.0);
    assert_eq!(
        renderer.surface().pixels(),
        first_frame_pixels.as_slice(),
        "identical warm-atlas frames are bit-identical"
    );
    let glyphs_at_64 = renderer.text_engine().atlas().len();
    draw_centered(&mut renderer, &mut paint, 65.0);
    assert_eq!(
        renderer.text_engine().atlas().len(),
        glyphs_at_64,
        "a half-pixel Y move must not rasterize new (Y-phase) masks"
    );
    let at_65 = surface_centroid_y(&renderer);
    let dy = (at_65 - at_64).abs();
    let whole = dy.round();
    assert!(
        (dy - whole).abs() < 0.05,
        "centered Y moves by whole pixels only: dy={dy:.2} ({at_64:.2} -> {at_65:.2})"
    );
}
