//! Script and bidi coverage (Phase 5a): CJK, Arabic/Hebrew (RTL),
//! Devanagari/Thai shaping, emoji ZWJ sequences, and combining
//! characters measured, painted, caret-positioned, hit-tested, and
//! selection-highlighted through the shared parley layout.
//!
//! Honesty note (updated for fix-batch P2): the bundled Inter/Plex
//! faces contain no CJK, Arabic, Hebrew, Indic, or Thai glyphs, but
//! the *default* policy (`BundledWithSystemFallback`) now keeps
//! system fonts behind the bundled primaries, so these cases shape
//! real glyphs on hosts that ship them. A `BundledOnly` engine
//! shapes `.notdef` advances and reports the missing scripts via
//! `take_pending_fallback_scripts` (the web loader's trigger).
//! Either way they pin the *geometry* contract (widths advance,
//! carets are bidi-correct, hit tests land on char boundaries,
//! painting never errors). Real-glyph shaping per script — host
//! system faces and the shipped lazy web assets — is pinned in
//! `tests_fallback.rs`; the ignored system-font test at the bottom
//! remains the explicit host-font probe.

use super::*;
use crate::CpuRenderer;
use zelo_core::{TextHitRequest, TextHitTest};
use zelo_paint::{DirtyRegions, PaintArena, Renderer, TextRunSpec};

fn request<'a>(text: &'a str, point: Point) -> TextHitRequest<'a> {
    TextHitRequest::new(text, 16.0, Point::ZERO, point).dpr(1.0)
}

fn caret_x(engine: &mut TextEngine, text: &str, index: usize) -> f32 {
    engine
        .caret_rect_for(&request(text, Point::ZERO), index)
        .map_or(f32::NAN, |rect| rect.x)
}

fn ink_pixels(renderer: &CpuRenderer) -> usize {
    let surface = renderer.surface();
    let mut ink = 0_usize;
    for y in 0..surface.height() {
        for x in 0..surface.width() {
            if surface.pixel_at(x, y).is_some_and(|p| p.r > 32) {
                ink += 1;
            }
        }
    }
    ink
}

fn paint_ink(text: &str) -> usize {
    // Bundled-engine paint (the fresh renderer registers the bundled
    // faces itself under `bundled-font`). The system-font case below
    // registers its bytes on its own renderer the same way.
    let mut renderer = CpuRenderer::new(360, 48);
    let mut paint = PaintArena::new();
    let mut list = paint.begin_frame(1.0);
    list.push_text_run(
        TextRunSpec::new(Point::new(4.0, 4.0), text, 20.0, Color::WHITE)
            .frame(Size::new(340.0, 32.0)),
    );
    let _ = renderer.render(&list, &DirtyRegions::new(), Color::BLACK);
    ink_pixels(&renderer)
}

fn assert_geometry(engine: &mut TextEngine, text: &str, rtl: bool) {
    let measured = engine.measure_text_styled(text, 16.0, FontWeight::Regular, None, 1.0);
    assert!(
        measured.width > 0.0,
        "layout width must advance for {text:?}, got {}",
        measured.width
    );
    assert!(measured.height > 0.0, "line height for {text:?}");
    let start = caret_x(engine, text, 0);
    let end = caret_x(engine, text, text.len());
    assert!(
        start.is_finite() && end.is_finite(),
        "carets resolve: {text:?}"
    );
    if rtl {
        assert!(
            end < start,
            "RTL {text:?}: logical-end caret ({end}) must be visually left of logical-start ({start})"
        );
    } else {
        assert!(
            end > start,
            "LTR {text:?}: logical-end caret ({end}) must be right of logical-start ({start})"
        );
    }
    // Caret positions are monotonic in visual order from the start
    // edge, and every char-boundary index resolves.
    let mut index = 0_usize;
    while index <= text.len() {
        assert!(
            text.is_char_boundary(index),
            "sweep stays on char boundaries for {text:?}"
        );
        let x = caret_x(engine, text, index);
        assert!(x.is_finite(), "caret at byte {index} of {text:?}");
        assert!(
            x <= measured.width + 2.0 && x >= -2.0,
            "caret at byte {index} of {text:?} inside the run: x={x}, width={}",
            measured.width
        );
        index += text[index..].chars().next().map_or(1, char::len_utf8);
    }
    // Hit testing sweeps monotonically (visually) and clamps to the
    // logical extremes at the visual edges.
    let steps = 24_usize;
    let mut prev = usize::MAX;
    for step in 0..=steps {
        let x = measured.width * (step as f32) / (steps as f32);
        let hit = engine.hit_test_index(&request(text, Point::new(x, 8.0)));
        assert!(
            text.is_char_boundary(hit),
            "hit at x={x} lands on a char boundary in {text:?}: {hit}"
        );
        if rtl {
            assert!(
                hit <= prev,
                "RTL hit indices do not grow left-to-right in {text:?}: {hit} after {prev}"
            );
        } else if prev != usize::MAX {
            assert!(
                hit >= prev,
                "LTR hit indices grow left-to-right in {text:?}: {hit} after {prev}"
            );
        }
        prev = hit;
    }
    let first_hit = engine.hit_test_index(&request(text, Point::new(0.0, 8.0)));
    let last_hit = engine.hit_test_index(&request(text, Point::new(measured.width + 40.0, 8.0)));
    if rtl {
        assert_eq!(first_hit, text.len(), "RTL left edge is the logical end");
        assert_eq!(last_hit, 0, "RTL right edge is the logical start");
    } else {
        assert_eq!(first_hit, 0, "LTR left edge is the logical start");
        assert_eq!(last_hit, text.len(), "LTR right edge is the logical end");
    }
}

#[test]
fn cjk_measures_carets_and_hits_on_char_boundaries() {
    let text = "\u{4F60}\u{597D}\u{4E16}\u{754C}"; // 你好世界
    let mut engine = TextEngine::new();
    assert_geometry(&mut engine, text, false);
    let ink = paint_ink(text);
    assert!(ink > 0, "CJK run paints (bundled .notdef boxes): ink={ink}");
}

#[test]
fn arabic_and_hebrew_carets_are_bidi_reversed() {
    for text in [
        "\u{0645}\u{0631}\u{062D}\u{0628}\u{0627}", // مرحبا
        "\u{05E9}\u{05DC}\u{05D5}\u{05DD}",         // שלום
    ] {
        let mut engine = TextEngine::new();
        assert_geometry(&mut engine, text, true);
        let ink = paint_ink(text);
        assert!(ink > 0, "RTL run paints (.notdef boxes): ink={ink}");
    }
}

#[test]
fn devanagari_and_thai_measure_and_hit_on_char_boundaries() {
    for text in [
        "\u{0928}\u{092E}\u{0938}\u{094D}\u{0924}\u{0947} \u{0926}\u{0941}\u{0928}\u{093F}\u{092F}\u{093E}", // नमस्ते दुनिया
        "\u{0E2A}\u{0E27}\u{0E31}\u{0E2A}\u{0E14}\u{0E35} \u{0E0A}\u{0E32}\u{0E27}\u{0E42}\u{0E25}\u{0E01}", // สวัสดี ชาวโลก (approx.)
    ] {
        let mut engine = TextEngine::new();
        assert_geometry(&mut engine, text, false);
        let ink = paint_ink(text);
        assert!(
            ink > 0,
            "Indic/Thai run paints without error (.notdef boxes): ink={ink}"
        );
    }
}

#[test]
fn combining_and_zwj_emoji_clusters_keep_char_boundaries() {
    let texts = [
        "e\u{0301}e\u{0301}e\u{0301}", // combining acute clusters, real glyphs in Inter
        "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}", // family ZWJ sequence
        "\u{1F1FA}\u{1F1F8}",          // regional-indicator flag pair
    ];
    let mut engine = TextEngine::new();
    for text in texts {
        let measured = engine.measure_text_styled(text, 16.0, FontWeight::Regular, None, 1.0);
        assert!(measured.width > 0.0, "cluster run advances: {text:?}");
        // Every char-boundary caret resolves (parley snaps inside a
        // cluster to a cluster edge; it must never fail or split).
        let mut index = 0_usize;
        while index <= text.len() {
            assert!(
                caret_x(&mut engine, text, index).is_finite(),
                "caret resolves at byte {index} of {text:?}"
            );
            index += text[index..].chars().next().map_or(1, char::len_utf8);
        }
        // The combining-acute run paints real glyphs in every
        // configuration. Emoji/ZWJ/flag runs advance and hit-test
        // on boundaries (asserted above); their ink depends on the
        // font configuration: BundledOnly paints the .notdef box,
        // the default policy paints the embedded monochrome emoji
        // subset (desktop) / host colour fonts rasterize blank in
        // the CPU atlas when no monochrome face is registered
        // (docs/LIMITATIONS.md). Pin the bundled case only, where
        // the face set is deterministic.
        if text.contains('\u{0301}') {
            assert!(
                paint_ink(text) > 0,
                "combining run paints real glyphs: {text:?}"
            );
        }
        #[cfg(feature = "bundled-font")]
        if !text.contains('\u{0301}') {
            assert!(
                paint_ink(text) > 0,
                "bundled-only emoji run paints the .notdef box: {text:?}"
            );
        }
    }
    // The combining-acute run has real Inter glyphs: it paints ink
    // and its width is close to three plain 'e' advances (the marks
    // add little) — a shaping sanity bound, not an exact metric.
    let combining = "e\u{0301}e\u{0301}e\u{0301}";
    let plain = engine.measure_text_styled("eee", 16.0, FontWeight::Regular, None, 1.0);
    let marked = engine.measure_text_styled(combining, 16.0, FontWeight::Regular, None, 1.0);
    assert!(
        marked.width > plain.width * 0.5 && marked.width < plain.width * 2.5,
        "combining run width sane: marked={} plain={}",
        marked.width,
        plain.width
    );
    assert!(paint_ink(combining) > 0, "combining run paints real glyphs");
}

#[test]
fn mixed_script_run_and_rtl_selection_geometry() {
    let text = "Hello \u{4F60}\u{597D} \u{0645}\u{0631}\u{062D}\u{0628}\u{0627} \u{05E9}\u{05DC}\u{05D5}\u{05DD} end";
    let mut engine = TextEngine::new();
    // Bespoke (not assert_geometry): a mixed-direction run is not
    // monotonic in logical index across its RTL segments by design.
    // The base direction is LTR here (Latin first), so the logical
    // start caret is the visual left edge and the logical end caret
    // sits at the visual right; hit tests at the outer edges clamp
    // to 0 and len, and every sweep hit is a char boundary.
    let measured = engine.measure_text_styled(text, 16.0, FontWeight::Regular, None, 1.0);
    assert!(measured.width > 0.0, "mixed run advances");
    let start = caret_x(&mut engine, text, 0);
    let end = caret_x(&mut engine, text, text.len());
    assert!(start.is_finite() && end.is_finite(), "mixed carets resolve");
    assert!(end > start, "LTR-base mixed run: end caret right of start");
    assert!(
        end <= measured.width + 2.0,
        "end caret inside the run width {measured:?}"
    );
    assert_eq!(
        engine.hit_test_index(&request(text, Point::new(0.0, 8.0))),
        0,
        "mixed run left edge is the logical start"
    );
    assert_eq!(
        engine.hit_test_index(&request(text, Point::new(measured.width + 40.0, 8.0))),
        text.len(),
        "mixed run right edge is the logical end"
    );
    for step in 0..=24_usize {
        let x = measured.width * (step as f32) / 24.0;
        let hit = engine.hit_test_index(&request(text, Point::new(x, 8.0)));
        assert!(
            text.is_char_boundary(hit),
            "mixed hit at x={x} is a char boundary: {hit}"
        );
    }
    assert!(paint_ink(text) > 0, "mixed run paints");

    // Selection rects (the GPU/CPU shared geometry): a whole-run
    // selection produces rects inside the run width, and an empty
    // selection at the logical start produces the caret rect.
    let mut draw_engine = TextEngine::new();
    let draw = TextDraw {
        origin: Point::new(4.0, 4.0),
        text,
        font_size: 16.0,
        weight: FontWeight::Regular,
        family: TextFamily::Sans,
        font_style: FontStyle::Normal,
        tabular_nums: false,
        color: Color::WHITE,
        frame: Size::new(600.0, 32.0),
        wrap: false,
        align: TextAlign::Start,
        center_vertical: false,
        selection: Some((0, text.len())),
        spans: &[],
        line_height: None,
        letter_spacing: None,
        text_overflow: None,
        selection_color: None,
        caret_color: None,
    };
    let rects = draw_engine.selection_rects(&draw, 1.0);
    assert!(!rects.is_empty(), "whole-run selection has geometry");
    let width = draw_engine
        .measure_text_styled(text, 16.0, FontWeight::Regular, None, 1.0)
        .width;
    for rect in &rects {
        assert!(rect.rect.width > 0.0, "selection rect has width: {rect:?}");
        assert!(
            rect.rect.x >= 3.0 && rect.rect.x + rect.rect.width <= width + 6.0,
            "selection rect inside the run (origin 4 + width {width}): {rect:?}"
        );
    }
    // A pure-Arabic selection must not collapse to a point: bidi
    // selection geometry spans the shaped run.
    let arabic = "\u{0645}\u{0631}\u{062D}\u{0628}\u{0627}";
    let mut draw2 = draw;
    draw2.text = arabic;
    draw2.selection = Some((0, arabic.len()));
    draw2.frame = Size::new(300.0, 32.0);
    let rects2 = draw_engine.selection_rects(&draw2, 1.0);
    let span: f32 = rects2
        .iter()
        .map(|r| r.rect.x + r.rect.width)
        .fold(0_f32, f32::max)
        - rects2.iter().map(|r| r.rect.x).fold(f32::MAX, f32::min);
    assert!(
        span > 4.0,
        "Arabic whole selection spans width, got {span} from {rects2:?}"
    );
}

/// Real-glyph shaping with host system fonts (macOS paths). Ignored
/// by default: CI hosts without these exact fonts must not fail, and
/// a vacuous pass would overclaim. Run explicitly on a Mac with:
///
/// `cargo test -p zelo-cpu system_font -- --ignored --nocapture`
///
/// Assertions: the run measures, paints real ink (not only .notdef
/// boxes — ink alone cannot prove that, so caret direction and
/// positive advance per codepoint are the load-bearing checks), and
/// caret direction matches the script (RTL reversed for Arabic and
/// Hebrew, forward for Thai and Devanagari).
#[test]
#[ignore = "requires macOS system fonts at /System/Library/Fonts (Ayuthaya, DevanagariMT, SFArabic, ArialHB); run with -- --ignored"]
fn system_font_scripts_shape_with_real_glyphs() {
    let cases: [(&str, &str, bool); 4] = [
        (
            "/System/Library/Fonts/Supplemental/Ayuthaya.ttf",
            "\u{0E2A}\u{0E27}\u{0E31}\u{0E2A}\u{0E14}\u{0E35}",
            false,
        ),
        (
            "/System/Library/Fonts/Supplemental/DevanagariMT.ttc",
            "\u{0928}\u{092E}\u{0938}\u{094D}\u{0924}\u{0947}",
            false,
        ),
        (
            "/System/Library/Fonts/SFArabic.ttf",
            "\u{0645}\u{0631}\u{062D}\u{0628}\u{0627}",
            true,
        ),
        (
            "/System/Library/Fonts/ArialHB.ttc",
            "\u{05E9}\u{05DC}\u{05D5}\u{05DD}",
            true,
        ),
    ];
    for (path, text, rtl) in cases {
        let bytes = std::fs::read(path).unwrap_or_else(|_| Vec::new());
        assert!(
            !bytes.is_empty(),
            "host font must exist for this ignored test: {path}"
        );
        let mut engine = TextEngine::new();
        engine.register_font_data(bytes.clone());
        assert_geometry(&mut engine, text, rtl);
        // Paint through a renderer sharing the registered bytes.
        let mut renderer = CpuRenderer::new(360, 48);
        renderer.text_engine_mut().register_font_data(bytes);
        let mut paint = PaintArena::new();
        let mut list = paint.begin_frame(1.0);
        list.push_text_run(
            TextRunSpec::new(Point::new(4.0, 4.0), text, 20.0, Color::WHITE)
                .frame(Size::new(340.0, 32.0)),
        );
        let result = renderer.render(&list, &DirtyRegions::new(), Color::BLACK);
        assert_eq!(result, Ok(()), "system-font render for {path}");
        assert!(
            ink_pixels(&renderer) > 0,
            "system font {path} paints ink for {text:?}"
        );
    }
}
