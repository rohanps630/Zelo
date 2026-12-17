//! Phase 5b real-face proof: bundled builds shape Bold/Italic with
//! the real Inter faces (no synthesis), bold advances are wider
//! than regular, and a Regular-only registration still synthesizes
//! (the static-face fallback path stays correct).
//!
//! The strict assertions run under `bundled-font` (the workspace
//! configuration, where the face set is deterministic); bare
//! `-p zelo-cpu` builds shape through host system fonts, whose
//! bold/italic faces are also real but whose metrics vary by host.

use super::*;
use crate::CpuRenderer;
use zelo_paint::{DirtyRegions, PaintArena, Renderer, TextRunSpec};

#[cfg(feature = "bundled-font")]
const REGULAR_ONLY: &[u8] = include_bytes!("../../assets/Inter-Regular.ttf");

fn layout_runs(
    engine: &mut TextEngine,
    text: &str,
    weight: FontWeight,
    style: FontStyle,
) -> Vec<(bool, f32)> {
    // (embolden, skew degrees) per glyph run.
    let layout = engine.build_layout(
        text,
        16.0,
        weight,
        TextFamily::Sans,
        style,
        false,
        1.0,
        None,
        &[],
        None,
        None,
    );
    let mut out = Vec::new();
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(glyph_run) = item else {
                continue;
            };
            let synthesis = glyph_run.run().synthesis();
            out.push((synthesis.embolden(), synthesis.skew().unwrap_or(0.0)));
        }
    }
    out
}

#[test]
fn bundled_bold_is_a_real_face_with_wider_advances() {
    let mut engine = TextEngine::new();
    let regular = engine.measure_text_styled("HHHHWWMM", 16.0, FontWeight::Regular, None, 1.0);
    let bold = engine.measure_text_styled("HHHHWWMM", 16.0, FontWeight::Bold, None, 1.0);
    #[cfg(feature = "bundled-font")]
    assert!(
        bold.width > regular.width,
        "real bold advances wider than regular: {} vs {}",
        bold.width,
        regular.width
    );
    #[cfg(not(feature = "bundled-font"))]
    assert!(
        bold.width >= regular.width,
        "host bold at least as wide: {} vs {}",
        bold.width,
        regular.width
    );
    let runs = layout_runs(&mut engine, "HHHHWWMM", FontWeight::Bold, FontStyle::Normal);
    assert!(!runs.is_empty(), "bold run shaped");
    assert!(
        runs.iter().all(|(embolden, _)| !embolden),
        "real bold face needs no synthetic embolden: {runs:?}"
    );
}

#[test]
fn bundled_italic_is_a_real_face_without_synthetic_skew() {
    let mut engine = TextEngine::new();
    let runs = layout_runs(
        &mut engine,
        "HHHHWWMM",
        FontWeight::Regular,
        FontStyle::Italic,
    );
    assert!(!runs.is_empty(), "italic run shaped");
    assert!(
        runs.iter().all(|(_, skew)| *skew == 0.0),
        "real italic face needs no synthetic skew: {runs:?}"
    );
    // Italic still paints slanted ink (the real face slants).
    let mut renderer = CpuRenderer::new(340, 80);
    let mut paint = PaintArena::new();
    let mut list = paint.begin_frame(1.0);
    list.push_text_run(
        TextRunSpec::new(Point::new(4.0, 4.0), "HHHH", 44.0, Color::WHITE)
            .font_style(FontStyle::Italic)
            .frame(Size::new(320.0, 64.0)),
    );
    let _ = renderer.render(&list, &DirtyRegions::new(), Color::BLACK);
    let surface = renderer.surface();
    let mut ink = 0_usize;
    for y in 0..surface.height() {
        for x in 0..surface.width() {
            if surface.pixel_at(x, y).is_some_and(|p| p.r > 32) {
                ink += 1;
            }
        }
    }
    assert!(ink > 0, "italic run paints real-glyph ink: {ink}");
}

#[test]
fn synthetic_fallback_remains_when_only_regular_is_registered() {
    // Regular-only engine: build one whose collection holds just
    // the bundled Regular face (no system scan, no bold/italic), so
    // parley must report synthesis for Bold/Italic. Only meaningful
    // under bundled-font (BundledOnly skips the system scan).
    #[cfg(feature = "bundled-font")]
    {
        let mut engine = TextEngine::with_policy(FontPolicy::BundledOnly);
        // with_policy registered the full bundled stack (one Inter
        // family); clear it so Regular is the *only* face, as this
        // synthesis probe requires.
        engine.font_cx.collection.clear();
        engine.register_font_data(REGULAR_ONLY.to_vec());
        let bold_runs = layout_runs(&mut engine, "HHHH", FontWeight::Bold, FontStyle::Normal);
        assert!(!bold_runs.is_empty(), "regular-only bold run shaped");
        assert!(
            bold_runs.iter().any(|(embolden, _)| *embolden),
            "regular-only bold synthesizes (embolden): {bold_runs:?}"
        );
        let italic_runs = layout_runs(&mut engine, "HHHH", FontWeight::Regular, FontStyle::Italic);
        assert!(
            italic_runs.iter().any(|(_, skew)| *skew != 0.0),
            "regular-only italic synthesizes (skew): {italic_runs:?}"
        );
        // And synthetic bold keeps regular advances (static-face rule):
        // emboldening thickens masks without changing shaping width.
        let regular = engine.measure_text_styled("HHHH", 16.0, FontWeight::Regular, None, 1.0);
        let synth_bold = engine.measure_text_styled("HHHH", 16.0, FontWeight::Bold, None, 1.0);
        assert_eq!(
            synth_bold.width, regular.width,
            "synthetic bold never changes advances"
        );
    }
    #[cfg(not(feature = "bundled-font"))]
    {
        // Host system fonts provide their own faces; the atlas-level
        // synthetic paths are covered deterministically by
        // tests_bold/tests_italic in every configuration.
        let mut engine = TextEngine::new();
        let _ = engine.measure_text_styled("HHHH", 16.0, FontWeight::Bold, None, 1.0);
    }
}

#[test]
fn bold_italic_combination_measures_and_paints() {
    // No BoldItalic face is bundled: one axis is real, the other is
    // synthesized by parley. That must still measure and paint.
    let mut engine = TextEngine::new();
    let measured = engine.measure_text_spanned(
        "HHHH",
        16.0,
        None,
        1.0,
        MeasureStyle {
            weight: FontWeight::Bold,
            family: TextFamily::Sans,
            font_style: FontStyle::Italic,
            tabular_nums: false,
            spans: &[],
            line_height: None,
            letter_spacing: None,
            text_overflow: None,
        },
    );
    assert!(measured.width > 0.0, "bold+italic measures: {measured:?}");
    let mut renderer = CpuRenderer::new(200, 48);
    let mut paint = PaintArena::new();
    let mut list = paint.begin_frame(1.0);
    list.push_text_run(
        TextRunSpec::new(Point::new(4.0, 4.0), "HHHH", 20.0, Color::WHITE)
            .weight(FontWeight::Bold)
            .font_style(FontStyle::Italic)
            .frame(Size::new(180.0, 32.0)),
    );
    assert_eq!(
        renderer.render(&list, &DirtyRegions::new(), Color::BLACK),
        Ok(())
    );
}
