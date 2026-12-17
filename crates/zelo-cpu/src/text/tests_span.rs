//! Span-measurement oracle (V6-8): the bundled Inter is Regular-only, so a
//! dropped span is invisible in measured widths. The shaping-layout cache
//! key includes the spans, so a Bold span must produce a distinct cached
//! layout from the same text with no spans. If `measure.rs` drops the
//! spans (passes `&[]`), the second call hits the first call's entry.

use super::*;
use zelo_core::{FontFamily as ZeloFontFamily, MeasureSpec, TextMeasure, TextStyle};

#[test]
fn span_weight_changes_the_shaped_layout() {
    let mut engine = TextEngine::new();
    let bold = [TextSpan::new(0, 3).weight(FontWeight::Bold)];
    let _ = EngineMeasure::new(&mut engine, 1.0).measure_text_full(
        "abc",
        16.0,
        None,
        MeasureSpec {
            weight: FontWeight::Regular,
            family: ZeloFontFamily::Sans,
            font_style: FontStyle::Normal,
            tabular_nums: false,
            spans: &bold,
            style: TextStyle::default(),
        },
    );
    assert_eq!(engine.cached_layout_count(), 1);
    let _ = EngineMeasure::new(&mut engine, 1.0).measure_text_full(
        "abc",
        16.0,
        None,
        MeasureSpec {
            weight: FontWeight::Regular,
            family: ZeloFontFamily::Sans,
            font_style: FontStyle::Normal,
            tabular_nums: false,
            spans: &[],
            style: TextStyle::default(),
        },
    );
    assert_eq!(
        engine.cached_layout_count(),
        2,
        "span weight must be part of the shaped layout key"
    );
}
