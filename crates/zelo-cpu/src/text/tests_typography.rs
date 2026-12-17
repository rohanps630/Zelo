//! Typography-scale and OpenType-feature regressions (pure move from
//! `tests.rs` for the per-file LOC ratchet).

use super::*;

#[test]
fn tabular_figures_get_their_own_shaped_layout() {
    let mut engine = TextEngine::new();
    let shape = |engine: &mut TextEngine, tabular: bool| {
        engine.build_layout(
            "1234",
            14.0,
            FontWeight::Regular,
            TextFamily::Sans,
            FontStyle::Normal,
            tabular,
            1.0,
            None,
            &[],
            None,
            None,
        )
    };
    let tabular = shape(&mut engine, true);
    let again = shape(&mut engine, true);
    assert_eq!(
        engine.cached_layout_count(),
        1,
        "same feature reuses the layout"
    );
    let proportional = shape(&mut engine, false);
    assert_eq!(
        engine.cached_layout_count(),
        2,
        "tnum is part of the shaping key"
    );
    let _ = (tabular, again, proportional);
}

#[test]
fn tracking_and_line_height_follow_the_type_scale() {
    assert_eq!(TextEngine::tracking(24.0), -0.48, "display tightens 2%");
    assert_eq!(TextEngine::tracking(18.0), -0.216, "heading tightens 1.2%");
    assert_eq!(
        TextEngine::tracking(14.0),
        0.0,
        "body copy keeps default tracking"
    );
    assert_eq!(TextEngine::tracking(11.0), 0.15, "captions open up");

    assert!(TextEngine::line_height(24.0) < TextEngine::line_height(14.0));
    assert!(TextEngine::line_height(14.0) < TextEngine::line_height(11.0));
}
