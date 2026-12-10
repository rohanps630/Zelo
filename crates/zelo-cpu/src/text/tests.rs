//! Weight-aware shaping: distinct faces, distinct metrics, distinct caches.

use super::*;
use zelo_core::{TextHitRequest, TextHitTest};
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
    let regular = engine.measure_text_styled("Zelo Catalog", 22.0, FontWeight::Regular, None, 2.0);
    let medium = engine.measure_text_styled("Zelo Catalog", 22.0, FontWeight::Medium, None, 2.0);
    let bold = engine.measure_text_styled("Zelo Catalog", 22.0, FontWeight::Bold, None, 2.0);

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
    let again = engine.measure_text_styled("Zelo Catalog", 22.0, FontWeight::Bold, None, 2.0);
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

#[test]
fn hit_test_index_lands_on_the_character_under_the_point() {
    let mut engine = TextEngine::new();
    let origin = Point::new(10.0, 10.0);
    let probe = |x: f32| {
        TextHitRequest::new("Zelo", 16.0, origin, Point::new(10.0 + x, 16.0))
            .dpr(2.0)
            .max_width(Some(150.0))
    };

    assert_eq!(
        engine.hit_test_index(&probe(-40.0)),
        0,
        "a click left of the run stays at the start"
    );

    let mut last = 0;
    for x in [0.0, 5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 200.0] {
        let index = engine.hit_test_index(&probe(x));
        assert!(index >= last, "indices grow monotonically: {x}px");
        assert!("Zelo".is_char_boundary(index));
        last = index;
    }
    assert_eq!(last, "Zelo".len(), "past the run clamps to its end");

    // The middle of the run lands inside the word, never on either edge.
    let width = engine
        .measure_text_styled("Zelo", 16.0, FontWeight::Regular, None, 2.0)
        .width;
    let middle = engine.hit_test_index(&probe(width * 0.5));
    assert!(middle > 0 && middle < "Zelo".len(), "middle hit: {middle}");
}

#[test]
fn hit_test_index_follows_wrapped_line_metrics() {
    let mut engine = TextEngine::new();
    let text = "one two three four five six";
    let wrapped = engine.measure_text_styled(text, 14.0, FontWeight::Regular, Some(48.0), 1.0);
    assert!(
        wrapped.height > 14.0 * 2.0,
        "the run wraps onto several lines"
    );

    let first = TextHitRequest::new(text, 14.0, Point::ZERO, Point::new(1.0, 4.0))
        .max_width(Some(48.0))
        .dpr(1.0);
    let last_line = TextHitRequest::new(
        text,
        14.0,
        Point::ZERO,
        Point::new(1.0, wrapped.height - 2.0),
    )
    .max_width(Some(48.0))
    .dpr(1.0);

    let start = engine.hit_test_index(&first);
    let end = engine.hit_test_index(&last_line);
    assert_eq!(start, 0, "the first line starts the buffer");
    assert!(end > start, "the last line sits past the first: {end}");
    assert!(text.is_char_boundary(end));
}

fn run<'a>(origin: Point, text: &'a str, frame: Size, wrap: bool) -> TextDraw<'a> {
    TextDraw {
        origin,
        text,
        font_size: 14.0,
        weight: FontWeight::Regular,
        family: TextFamily::Sans,
        font_style: FontStyle::Normal,
        color: Color::WHITE,
        frame,
        wrap,
        align: TextAlign::Start,
        center_vertical: true,
        selection: None,
        spans: &[],
        line_height: None,
        letter_spacing: None,
        text_overflow: None,
        selection_color: None,
        caret_color: None,
    }
}

#[test]
fn zero_height_runs_far_from_the_clip_are_culled() {
    // A 16 px button with 8 px padding lays its label out in a zero-height
    // box; rows far above or below a hover repaint must not be reshaped.
    let clip = [0, 200, 400, 220];
    let above = run(Point::new(8.0, 40.0), "Row 2", Size::new(380.0, 0.0), false);
    let below = run(
        Point::new(8.0, 600.0),
        "Row 37",
        Size::new(380.0, 0.0),
        false,
    );
    assert!(run_misses_clip(&above, 1.0, clip));
    assert!(run_misses_clip(&below, 1.0, clip));
    assert!(run_misses_clip(&above, 2.0, [0, 400, 800, 440]));
}

#[test]
fn runs_that_overflow_their_frame_into_the_clip_are_drawn() {
    // The label paints below its zero-height box, straight into the clip.
    let clip = [0, 200, 400, 220];
    let overflowing = run(
        Point::new(8.0, 196.0),
        "Row 9",
        Size::new(380.0, 0.0),
        false,
    );
    assert!(!run_misses_clip(&overflowing, 1.0, clip));
    // Multi-line text extends one line box per line.
    let tall = run(
        Point::new(8.0, 160.0),
        "a\nb\nc",
        Size::new(380.0, 0.0),
        false,
    );
    assert!(!run_misses_clip(&tall, 1.0, clip));
    // Unwrapped text spills right past a narrow frame into the clip.
    let wide = run(
        Point::new(0.0, 205.0),
        "overflowing label",
        Size::new(10.0, 14.0),
        false,
    );
    assert!(!run_misses_clip(&wide, 1.0, [100, 200, 400, 220]));
    // Wrapped text stays inside its frame width.
    let wrapped = run(
        Point::new(0.0, 205.0),
        "overflowing label",
        Size::new(10.0, 40.0),
        true,
    );
    assert!(run_misses_clip(&wrapped, 1.0, [100, 200, 400, 220]));
}

#[test]
fn a_dirty_repaint_of_overflowing_text_matches_a_full_repaint() {
    let mut renderer = CpuRenderer::new(160, 64);
    let mut paint = PaintArena::new();
    let mut list = paint.begin_frame(1.0);
    list.push_text_run(
        TextRunSpec::new(Point::new(4.0, 8.0), "Zelo", 22.0, Color::WHITE)
            .frame(Size::new(150.0, 0.0)),
    );
    let _ = renderer.render(&list, &DirtyRegions::new(), Color::BLACK);
    let full = renderer.surface().pixels().to_vec();
    assert!(full.iter().any(|&b| b > 128), "the overflowing run paints");

    // Repaint only the band under the zero-height box, where the glyphs are.
    let mut dirty = DirtyRegions::new();
    dirty.push(zelo_core::Rect::new(0.0, 12.0, 160.0, 20.0));
    let _ = renderer.render(&list, &dirty, Color::BLACK);
    assert!(
        renderer.surface().pixels() == full.as_slice(),
        "the dirty repaint redraws the overflowing glyphs"
    );
}

#[test]
fn unwrapped_centered_text_never_breaks_at_frame_width() {
    // Regression: centered (button) labels broke at frame width even
    // with wrap=false, spilling a second line out of the pill.
    assert_eq!(super::clip::break_width(false, 120.0), None);
    assert_eq!(super::clip::break_width(true, 120.0), Some(120.0));
    assert_eq!(super::clip::break_width(true, 0.0), None);
}

#[test]
fn monospace_runs_measure_with_equal_advances() {
    // In a monospace face every glyph advances the same amount, so
    // narrow and wide characters measure identically per char; in the
    // sans face they do not. Code blocks rely on the mono property for
    // column alignment.
    let mut engine = super::TextEngine::new();
    let narrow = engine.measure_text_family(
        "iiiiii",
        16.0,
        FontWeight::Regular,
        zelo_core::FontFamily::Monospace,
        None,
        1.0,
    );
    let wide = engine.measure_text_family(
        "WWWWWW",
        16.0,
        FontWeight::Regular,
        zelo_core::FontFamily::Monospace,
        None,
        1.0,
    );
    assert!(
        (narrow.width - wide.width).abs() < 0.5,
        "mono advances match: {narrow:?} vs {wide:?}"
    );
    let sans_narrow = engine.measure_text_family(
        "iiiiii",
        16.0,
        FontWeight::Regular,
        zelo_core::FontFamily::Sans,
        None,
        1.0,
    );
    assert!(
        (sans_narrow.width - narrow.width).abs() > 1.0,
        "sans differs from mono: {sans_narrow:?} vs {narrow:?}"
    );
}

#[test]
fn ellipsis_truncates_paint_and_measure_to_the_frame() {
    // Measure: truncated width fits the frame.
    let mut engine = TextEngine::new();
    let measured = engine.measure_text_spanned(
        "a very long piece of text that overflows",
        14.0,
        Some(60.0),
        1.0,
        MeasureStyle {
            weight: FontWeight::Regular,
            family: TextFamily::Sans,
            font_style: FontStyle::Normal,
            spans: &[],
            line_height: None,
            letter_spacing: None,
            text_overflow: Some(zelo_core::TextOverflow::Ellipsis),
        },
    );
    assert!(
        measured.width <= 60.0,
        "ellipsis measure must fit 60px, got {}",
        measured.width
    );

    // Paint: ink stays inside the frame (origin 4 + width 60).
    let mut renderer = CpuRenderer::new(200, 48);
    let mut paint = PaintArena::new();
    let mut list = paint.begin_frame(1.0);
    list.push_text_run(
        TextRunSpec::new(
            Point::new(4.0, 4.0),
            "a very long piece of text that overflows",
            14.0,
            Color::WHITE,
        )
        .frame(Size::new(60.0, 24.0))
        .text_overflow(zelo_core::TextOverflow::Ellipsis),
    );
    assert_eq!(
        renderer.render(&list, &DirtyRegions::new(), Color::BLACK),
        Ok(())
    );
    let mut rightmost = 0_u32;
    let mut ink_pixels = 0_usize;
    for y in 0..renderer.surface().height() {
        for x in 0..renderer.surface().width() {
            if renderer.surface().pixel_at(x, y).is_some_and(|p| p.r > 128) {
                rightmost = rightmost.max(x);
                ink_pixels += 1;
            }
        }
    }
    assert!(ink_pixels > 0, "truncated text must paint something");
    assert!(
        rightmost <= 4 + 60 + 2,
        "painted ink must stay in the 60px frame, rightmost={rightmost}"
    );
}

#[test]
fn emoji_and_cjk_runs_measure_and_render_without_error() {
    // T35d: colour-emoji/CJK glyphs are absent from the bundled faces
    // (they draw blank) but must never panic, error the render, or
    // collapse layout width to zero.
    let mut engine = TextEngine::new();
    for text in [
        "\u{1F600} smile",
        "\u{4F60}\u{597D}\u{4E16}\u{754C}",
        "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
    ] {
        let measured = engine.measure_text_styled(text, 16.0, FontWeight::Regular, None, 1.0);
        assert!(
            measured.width > 0.0,
            "layout width must advance for {text:?}, got {}",
            measured.width
        );
        let mut renderer = CpuRenderer::new(200, 40);
        let mut paint = PaintArena::new();
        {
            let mut list = paint.begin_frame(1.0);
            list.push_text_run(
                TextRunSpec::new(Point::new(4.0, 4.0), text, 16.0, Color::WHITE)
                    .frame(Size::new(190.0, 24.0)),
            );
            assert_eq!(
                renderer.render(&list, &DirtyRegions::new(), Color::BLACK),
                Ok(()),
                "render must not error for {text:?}"
            );
        }
    }
}

#[test]
fn centred_caret_sits_on_the_first_glyph_edge() {
    // T35b reproduction: an unwrapped centred run paints its glyphs at
    // origin + align_offset, but the caret was x-positioned from the raw
    // origin (prefix shaping), so the caret for index 0 sat at the frame
    // edge instead of on the first glyph.
    let render_caret = |selection: (usize, usize)| {
        let mut renderer = CpuRenderer::new(220, 40);
        let mut paint = PaintArena::new();
        {
            let mut list = paint.begin_frame(1.0);
            list.push_text_run(
                TextRunSpec::new(Point::new(0.0, 4.0), "hi", 16.0, Color::WHITE)
                    .frame(Size::new(200.0, 24.0))
                    .align(TextAlign::Center)
                    .selection(Some(selection))
                    .caret_color(Color::rgb(255, 0, 0)),
            );
            assert_eq!(
                renderer.render(&list, &DirtyRegions::new(), Color::BLACK),
                Ok(())
            );
        }
        let surface = renderer.surface();
        let mut ink_min = u32::MAX;
        let mut caret_min = u32::MAX;
        let mut caret_max = 0_u32;
        for y in 0..surface.height() {
            for x in 0..surface.width() {
                let px = surface.pixel_at(x, y).unwrap_or(Color::BLACK);
                if px.r > 200 && px.g < 80 {
                    caret_min = caret_min.min(x);
                    caret_max = caret_max.max(x);
                } else if px.r > 200 && px.g > 200 {
                    ink_min = ink_min.min(x);
                }
            }
        }
        (ink_min, caret_min, caret_max)
    };
    let (ink_min, caret0_min, _caret0_max) = render_caret((0, 0));
    assert!(ink_min < u32::MAX, "glyphs painted");
    assert!(
        caret0_min >= ink_min.saturating_sub(2) && caret0_min <= ink_min + 2,
        "caret at index 0 must sit on the first glyph edge: ink_min={ink_min}, caret_min={caret0_min}"
    );
    let (ink_min2, caret_end_min, caret_end_max) = render_caret((2, 2));
    // Caret at end sits just past the last glyph ('i' ends near ink_max);
    // at minimum it must be far right of the frame edge, in the centred band.
    assert!(
        caret_end_min > 60,
        "end caret must be in the centred text band: ink_min={ink_min2}, caret=({caret_end_min},{caret_end_max})"
    );
}

#[test]
fn arabic_caret_geometry_is_visually_consistent() {
    // T35b: for a strong-RTL string, logical index 0 is the RIGHT visual
    // edge and the logical end is the LEFT edge. Assert consistency
    // only (bundled faces lack Arabic glyphs; shapes are .notdef):
    // caret_end.x < caret_start.x and both sit within the ink band.
    let text = "\u{0645}\u{0631}\u{062D}\u{0628}\u{0627}"; // "مرحبا"
    let mut engine = TextEngine::new();
    let request =
        |point: Point| zelo_core::TextHitRequest::new(text, 16.0, Point::ZERO, point).dpr(1.0);
    let start = engine.caret_rect_for(&request(Point::ZERO), 0);
    let end = engine.caret_rect_for(&request(Point::ZERO), text.len());
    assert!(
        start.is_some() && end.is_some(),
        "caret rects must resolve for Arabic text"
    );
    let (start, end) = match (start, end) {
        (Some(s), Some(e)) => (s, e),
        _ => (zelo_core::Rect::ZERO, zelo_core::Rect::ZERO),
    };
    assert!(
        end.x < start.x,
        "RTL: logical-end caret ({}) must be visually left of logical-start caret ({})",
        end.x,
        start.x
    );
    assert!(
        start.x > 0.0 && end.x >= 0.0,
        "carets inside the run: {start:?} {end:?}"
    );
}

#[test]
fn shaping_cache_hits_on_identical_measure_and_misses_on_scale_change() {
    // T35a: measure + paint of the same run shape once; a DPR (scale)
    // change must NOT return the stale layout (planted-fault guard:
    // dropping scale from the key fails the miss assertion below).
    let mut engine = TextEngine::new();
    let first = engine.measure_text_styled("Zelo cache", 14.0, FontWeight::Regular, None, 1.0);
    let misses_after_first = engine.layout_cache.misses;
    let second = engine.measure_text_styled("Zelo cache", 14.0, FontWeight::Regular, None, 1.0);
    assert_eq!(first, second, "cached layout measures identically");
    assert_eq!(
        engine.layout_cache.misses, misses_after_first,
        "second identical measure must hit the cache"
    );
    assert!(engine.layout_cache.hits >= 1, "hit recorded");
    let hits_before = engine.layout_cache.hits;
    let misses_before = engine.layout_cache.misses;
    let scaled = engine.measure_text_styled("Zelo cache", 14.0, FontWeight::Regular, None, 2.0);
    assert_eq!(
        engine.layout_cache.misses,
        misses_before + 1,
        "scale change must miss (no stale DPR layout)"
    );
    assert_eq!(engine.layout_cache.hits, hits_before);
    // Hinting may shift advances slightly at 2x; the logical size is
    // still sane (the miss above is the real no-stale-layout proof).
    assert!(
        scaled.width > 0.0 && first.width > 0.0,
        "both scales measure: {} vs {}",
        scaled.width,
        first.width
    );
    // Font (re)registration clears the cache.
    let bundled: &[u8] = include_bytes!("../../assets/Inter-Regular.ttf");
    engine.register_font_data(bundled.to_vec());
    assert_eq!(engine.layout_cache.len(), 0, "registration clears layouts");
}

#[test]
fn icon_masks_are_cached_across_repaints() {
    // T37d: the second repaint of the same icon at the same size builds
    // no new mask.
    let mut renderer = CpuRenderer::new(80, 40);
    let build = |renderer: &mut CpuRenderer| {
        let mut paint = PaintArena::new();
        {
            let mut list = paint.begin_frame(1.0);
            list.push_icon(
                zelo_core::Rect::new(4.0, 4.0, 24.0, 24.0),
                zelo_core::IconKind::Search,
                Color::WHITE,
            );
            assert_eq!(
                renderer.render(&list, &zelo_paint::DirtyRegions::new(), Color::BLACK),
                Ok(())
            );
        }
    };
    build(&mut renderer);
    let after_first = renderer.icon_cache.builds;
    assert_eq!(after_first, 1, "first repaint builds the mask");
    build(&mut renderer);
    assert_eq!(
        renderer.icon_cache.builds, after_first,
        "second repaint reuses the cached mask"
    );
}
