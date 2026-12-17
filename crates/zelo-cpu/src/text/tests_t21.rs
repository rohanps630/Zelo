//! T21 selection geometry seam: selection/caret rects are exposed as
//! logical rects relative to the run origin, with colors resolved by
//! the same rules the CPU painter uses, so the GPU can emit them as
//! separate shaded rects instead of baking them into the glyph mask.

use super::*;
use zelo_core::TextAlign;

fn draw<'a>(text: &'a str, selection: Option<(usize, usize)>) -> TextDraw<'a> {
    TextDraw {
        origin: Point::ZERO,
        text,
        font_size: 24.0,
        weight: FontWeight::Regular,
        family: TextFamily::Sans,
        font_style: FontStyle::Normal,
        tabular_nums: false,
        color: Color::WHITE,
        frame: Size::new(200.0, 40.0),
        wrap: false,
        align: TextAlign::Start,
        center_vertical: false,
        selection,
        spans: &[],
        line_height: None,
        letter_spacing: None,
        text_overflow: None,
        selection_color: Some(Color::rgba(200, 10, 10, 100)),
        caret_color: Some(Color::rgb(20, 200, 20)),
    }
}

#[test]
fn caret_rect_is_a_narrow_rect_at_the_requested_index() {
    let mut engine = TextEngine::new();
    let rects = engine.selection_rects(&draw("Zelo", Some((0, 0))), 1.0);
    assert_eq!(rects.len(), 1, "a collapsed selection is one caret rect");
    let crate::DecorationRect { rect, color } = rects[0];
    assert_eq!(color, Color::rgb(20, 200, 20), "caret colour override wins");
    assert!(rect.width > 0.0 && rect.width <= 4.0, "caret is narrow");
    assert!(rect.height > 10.0, "caret spans a line");

    // The caret moves right for a later index.
    let later = engine.selection_rects(&draw("Zelo", Some((4, 4))), 1.0);
    assert_eq!(later.len(), 1);
    assert!(
        later[0].rect.x > rect.x,
        "caret at the end sits right of the start: {} vs {}",
        later[0].rect.x,
        rect.x
    );
}

#[test]
fn range_selection_uses_the_override_colour_and_covers_ink() {
    let mut engine = TextEngine::new();
    let rects = engine.selection_rects(&draw("Zelo", Some((0, 4))), 1.0);
    assert!(
        !rects.is_empty(),
        "a range paints at least one selection rect"
    );
    for d in &rects {
        assert_eq!(d.color, Color::rgba(200, 10, 10, 100));
        assert!(d.rect.width > 0.0 && d.rect.height > 0.0);
    }
    let right: f32 = rects.iter().map(|d| d.rect.right()).fold(0.0, f32::max);
    assert!(
        right > 30.0,
        "the full-word selection covers the run's ink: right={right}"
    );
}

#[test]
fn selection_rects_ignore_selection_for_the_glyph_mask() {
    // The seam must not disturb the caller's paint spec: no selection
    // requested means no decoration, and glyph ink stays a separate
    // concern (the GPU rasterizes the mask with selection cleared).
    let mut engine = TextEngine::new();
    assert!(engine.selection_rects(&draw("Zelo", None), 1.0).is_empty());
}
