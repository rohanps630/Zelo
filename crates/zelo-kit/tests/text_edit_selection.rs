//! `TextEdit::select_range` contracts (T24e): byte indices,
//! grapheme-snapped, selection direction preserved.

use zelo_kit::TextEdit;

#[test]
fn select_range_sets_anchor_and_focus() {
    // "héllo": h=byte 0, é=bytes 1..3, l=3, l=4, o=5.
    let mut edit = TextEdit::single_line().with_text("héllo");
    edit.select_range(1, 5);
    assert_eq!(edit.anchor(), 1);
    assert_eq!(edit.cursor(), 5, "focus end is the caret");
    assert_eq!(edit.selection(), Some((1, 5)));
}

#[test]
fn select_range_preserves_reverse_direction() {
    let mut edit = TextEdit::single_line().with_text("héllo");
    edit.select_range(5, 1);
    assert_eq!(edit.anchor(), 5, "anchor stays where the gesture started");
    assert_eq!(edit.cursor(), 1);
    assert_eq!(
        edit.selection(),
        Some((1, 5)),
        "reported range stays normalized"
    );
}

#[test]
fn select_range_snaps_inside_graphemes_and_clamps_to_the_buffer() {
    let mut edit = TextEdit::single_line().with_text("héllo");
    // Byte 2 sits inside é (bytes 1..3); 999 is past the end.
    edit.select_range(2, 999);
    assert_eq!(edit.anchor(), 1, "floored to the grapheme boundary");
    assert_eq!(edit.cursor(), "héllo".len(), "clamped to the buffer end");
    assert_eq!(edit.selection(), Some((1, 6)));
}

#[test]
fn select_range_collapsed_places_a_caret() {
    let mut edit = TextEdit::single_line().with_text("héllo");
    edit.select_range(3, 3);
    assert_eq!(edit.anchor(), 3);
    assert_eq!(edit.cursor(), 3);
    assert_eq!(edit.selection(), None, "collapsed is not a selection");
}
