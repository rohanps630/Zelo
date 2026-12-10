use super::*;

#[test]
fn approximation_wraps_at_max_width_and_reports_taller_box() {
    let mut measure = ApproxTextMeasure;
    let unwrapped = measure.measure_text("the quick brown fox jumps", 16.0, None);
    let wrapped = measure.measure_text("the quick brown fox jumps", 16.0, Some(80.0));

    assert!(wrapped.width <= unwrapped.width);
    assert!(wrapped.height > unwrapped.height);
    assert!(wrapped.height >= 16.0 * ApproxTextMeasure::LINE_HEIGHT_RATIO);
}

#[test]
fn explicit_newlines_and_empty_text_stay_stable() {
    let mut measure = ApproxTextMeasure;
    let one = measure.measure_text("a", 20.0, None);
    let three = measure.measure_text("a\nb\nc", 20.0, None);
    let empty = measure.measure_text("", 20.0, None);

    assert!((three.height - one.height * 3.0).abs() < 1e-3);
    assert!(empty.height >= one.height);
    assert!((one.width - 20.0 * ApproxTextMeasure::ADVANCE_RATIO).abs() < 1e-3);
}

#[test]
fn heavier_weights_measure_wider_and_wrap_earlier() {
    let mut measure = ApproxTextMeasure;
    let regular = measure.measure_text_styled("Semibold label", 16.0, FontWeight::Regular, None);
    let medium = measure.measure_text_styled("Semibold label", 16.0, FontWeight::Medium, None);
    let semi_bold = measure.measure_text_styled("Semibold label", 16.0, FontWeight::SemiBold, None);
    let bold = measure.measure_text_styled("Semibold label", 16.0, FontWeight::Bold, None);

    assert!(regular.width < medium.width);
    assert!(medium.width < semi_bold.width);
    assert!(semi_bold.width < bold.width);
    assert!(
        (bold.height - regular.height).abs() < 1e-3,
        "weights never change line height"
    );

    // A width that fits the regular run wraps once the run is bold.
    let fitted = regular.width + 1.0;
    let wrapped =
        measure.measure_text_styled("Semibold label", 16.0, FontWeight::Bold, Some(fitted));
    assert!(wrapped.height > bold.height);
}

#[test]
fn caret_rect_tracks_lines_columns_and_snaps_breakable_text() {
    let bounds = Rect::new(10.0, 20.0, 200.0, 96.0);
    let padding = Edges::xy(10.0, 8.0);
    let first = caret_rect("one\ntwo 🎉", 0, bounds, 14.0, padding);
    let second = caret_rect("one\ntwo 🎉", 8, bounds, 14.0, padding);
    let third = caret_rect("one\ntwo 🎉", 4, bounds, 14.0, padding);

    assert!(
        first.x < second.x && first.y < second.y,
        "later lines sit below"
    );
    assert!(
        third.y > first.y && third.x < second.x,
        "newlines start a line"
    );
    assert!((second.height - 14.0 * ApproxTextMeasure::LINE_HEIGHT_RATIO).abs() < 1e-3);

    // A caret inside a multi-byte emoji never splits it.
    let snapped = caret_rect("one\ntwo 🎉", 10, bounds, 14.0, padding);
    assert!((snapped.x - second.x).abs() < 1e-3 || snapped.x > second.x);
    assert!((snapped.y - second.y).abs() < 1e-3);
    let past_end = caret_rect("ab", 99, bounds, 14.0, padding);
    assert!(past_end.x > bounds.x + padding.left);
}
