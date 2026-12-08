//! Weight-aware shaping: distinct faces, distinct metrics, distinct caches.

use super::*;
use zelo_paint::{DirtyRegions, PaintArena, Renderer, TextRunSpec};

use crate::CpuRenderer;

/// Draws one word at `weight`, warming the shared glyph atlas.
fn draw(renderer: &mut CpuRenderer, paint: &mut PaintArena, weight: FontWeight) {
    let mut list = paint.begin_frame(1.0);
    list.push_text_run(
        TextRunSpec::new(Point::new(4.0, 4.0), "Zelo", 22.0, Color::WHITE)
            .weight(weight)
            .frame(Size::new(150.0, 40.0)),
    );
    let dirty = DirtyRegions::new();
    let _ = renderer.render(&list, &dirty, Color::BLACK);
}

#[test]
fn heavier_weights_measure_at_least_as_wide_and_keep_the_line_height() {
    let mut engine = TextEngine::new();
    let regular = engine.measure_text_styled("Zelo Gallery", 22.0, FontWeight::Regular, None, 2.0);
    let medium = engine.measure_text_styled("Zelo Gallery", 22.0, FontWeight::Medium, None, 2.0);
    let bold = engine.measure_text_styled("Zelo Gallery", 22.0, FontWeight::Bold, None, 2.0);

    assert!(
        medium.width >= regular.width,
        "{} vs {}",
        medium.width,
        regular.width
    );
    assert!(bold.width >= medium.width);
    assert!(
        (bold.height - regular.height).abs() < 0.5,
        "weights share one line rhythm"
    );

    // The same text at the same weight measures identically (no drift).
    let again = engine.measure_text_styled("Zelo Gallery", 22.0, FontWeight::Bold, None, 2.0);
    assert_eq!(again, bold);
}

#[test]
fn bold_runs_fill_their_own_glyph_cache_entries() {
    let mut renderer = CpuRenderer::new(160, 64);
    let mut paint = PaintArena::new();

    draw(&mut renderer, &mut paint, FontWeight::Regular);
    let regular_glyphs = renderer.text_engine().atlas().len();
    assert!(regular_glyphs > 0, "the regular run rasterizes glyphs");

    draw(&mut renderer, &mut paint, FontWeight::Bold);
    let bold_glyphs = renderer.text_engine().atlas().len();
    assert!(
        bold_glyphs > regular_glyphs,
        "bold glyphs cache independently: {regular_glyphs} -> {bold_glyphs}"
    );

    // A warm atlas never re-rasterizes either weight.
    draw(&mut renderer, &mut paint, FontWeight::Bold);
    draw(&mut renderer, &mut paint, FontWeight::Regular);
    assert_eq!(renderer.text_engine().atlas().len(), bold_glyphs);
}

#[test]
fn tracking_and_line_height_follow_the_type_scale() {
    assert!(TextEngine::tracking(24.0) < 0.0, "headings tighten");
    assert_eq!(
        TextEngine::tracking(14.0),
        0.0,
        "body copy keeps default tracking"
    );
    assert!(TextEngine::tracking(11.0) > 0.0, "captions open up");

    assert!(TextEngine::line_height(24.0) < TextEngine::line_height(14.0));
    assert!(TextEngine::line_height(14.0) < TextEngine::line_height(11.0));
}
