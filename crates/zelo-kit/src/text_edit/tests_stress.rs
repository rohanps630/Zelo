//! Phase 5a editing/IME stress: 1 MiB buffer edges, undo/redo
//! accounting at both caps, large paste, CRLF graphemes, grapheme
//! deletion across combining/ZWJ/flag clusters, selection
//! replacement, caret scrolling (single- and multi-line), and IME
//! preedit update/commit/cancel against the pure edit model.
//!
//! These drive the same `TextEdit` model the runtime routes
//! `Text`/`ImePreedit`/key events into (see `cx.edit_text`); they are
//! not a native IME session — `docs/TYPOGRAPHY_CHECKLIST.md` marks
//! every native composition/dead-key row NOT VERIFIED.

use super::*;

#[test]
fn one_mib_cap_truncates_multibyte_paste_at_a_char_boundary() {
    // Fill to one byte below the cap, then paste a 2-byte char: the
    // paste contributes nothing (floored to 0 bytes), records no
    // undo step, and leaves the buffer intact; a 1-byte paste then
    // fits exactly.
    let mut edit = TextEdit::multiline();
    edit.set_text("a".repeat(MAX_TEXT_BYTES - 1));
    assert!(!edit.can_undo(), "set_text resets history");
    edit.paste("é");
    assert_eq!(
        edit.text().len(),
        MAX_TEXT_BYTES - 1,
        "a 2-byte paste cannot split the cap"
    );
    assert!(!edit.can_undo(), "truncated-to-empty paste records nothing");
    edit.paste("b");
    assert_eq!(edit.text().len(), MAX_TEXT_BYTES);
    assert!(edit.text().ends_with('b'));
    edit.paste("more");
    assert_eq!(edit.text().len(), MAX_TEXT_BYTES, "full buffer refuses");
}

#[test]
fn crlf_is_one_grapheme_for_movement_deletion_and_paste() {
    let mut area = TextEdit::multiline().with_text("a\r\nb");
    area.set_cursor(area.text().len());
    area.backspace();
    assert_eq!(area.text(), "a\r\n", "plain char goes first");
    area.backspace();
    assert_eq!(area.text(), "a", "CRLF deletes as one grapheme, not two");
    area.insert("\r\n");
    assert_eq!(area.text(), "a\r\n");
    area.move_left(false);
    assert_eq!(area.cursor(), 1, "left from after CRLF lands before CR");
    area.move_right(false);
    assert_eq!(area.cursor(), 3, "right crosses CRLF in one step");

    // Single-line paste: a CRLF sequence becomes ONE space (not two).
    let mut edit = TextEdit::single_line();
    edit.paste("one\r\ntwo\rthree\nfour");
    assert_eq!(edit.text(), "one two three four");
}

#[test]
fn grapheme_deletion_never_splits_combining_zwj_or_flag_clusters() {
    // e + combining acute, family ZWJ sequence, regional flag pair.
    let text = "a e\u{0301} \u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467} \u{1F1FA}\u{1F1F8} z";
    let mut edit = TextEdit::single_line().with_text(text);
    // Walk left from the end: every caret lands on a grapheme edge
    // and the cluster between successive carets is deleted whole.
    edit.backspace(); // z
    assert_eq!(edit.text(), &text[..34]);
    edit.backspace(); // space before z
    assert_eq!(edit.text(), &text[..33]);
    edit.backspace(); // whole flag pair (two regional indicators)
    assert_eq!(edit.text(), &text[..25], "flag pair deleted whole");
    edit.backspace(); // space before the flag
    assert_eq!(edit.text(), &text[..24]);
    edit.backspace(); // whole ZWJ family sequence
    assert_eq!(
        edit.text(),
        &text[..6],
        "ZWJ sequence deletes as one grapheme"
    );
    edit.backspace(); // space before the family
    assert_eq!(edit.text(), &text[..5]);
    edit.backspace(); // e + combining acute together
    assert_eq!(edit.text(), "a ");
    // Forward deletion mirrors it.
    edit.set_text(text);
    edit.set_cursor(0);
    edit.delete_forward(); // a
    edit.delete_forward(); // space
    edit.delete_forward(); // e + combining acute
    assert!(
        edit.text().starts_with(' '),
        "forward cluster delete: {:?}",
        edit.text()
    );
    // A full rightward walk visits exactly the grapheme boundaries.
    let boundaries = [0_usize, 1, 2, 5, 6, 24, 25, 33, 34, 35];
    assert_eq!(text.len(), 35);
    edit.set_text(text);
    edit.set_cursor(0);
    for expected in boundaries {
        assert_eq!(edit.cursor(), expected, "grapheme walk lands on {expected}");
        edit.move_right(false);
    }
    assert_eq!(edit.cursor(), text.len());
}

#[test]
fn undo_history_count_cap_drops_oldest_steps() {
    let mut edit = TextEdit::single_line();
    for _ in 0..130 {
        edit.insert("x");
    }
    assert_eq!(edit.text().len(), 130);
    scan_undos(&mut edit);
    // 130 inserts record 130 snapshots; the 128-step cap drops the
    // two oldest, so 128 undos remain and two x's cannot be undone.
    assert_eq!(edit.text(), "xx", "oldest steps dropped at the count cap");
    assert!(!edit.can_undo());
    edit.redo();
    assert_eq!(edit.text(), "xxx", "redo replays the newest undone step");
}

fn scan_undos(edit: &mut TextEdit) {
    let mut undos = 0_usize;
    while edit.can_undo() {
        edit.undo();
        undos += 1;
        assert!(undos <= 128, "undo loop bounded by the history cap");
    }
    assert_eq!(undos, 128, "exactly MAX_HISTORY steps retained");
}

#[test]
fn undo_redo_accounting_at_the_byte_cap() {
    // Two 400 KiB inserts fit under both the 1 MiB buffer cap and
    // the 16 MiB history budget; undo/redo must round-trip sizes
    // exactly (the running byte total must not drift).
    let mut edit = TextEdit::multiline();
    let chunk = "y".repeat(400 * 1024);
    edit.insert(&chunk);
    edit.insert(&chunk);
    assert_eq!(edit.text().len(), 800 * 1024);
    edit.undo();
    assert_eq!(edit.text().len(), 400 * 1024);
    assert!(edit.can_redo());
    edit.redo();
    assert_eq!(edit.text().len(), 800 * 1024);
    edit.undo();
    edit.undo();
    assert!(edit.is_empty());
    assert!(!edit.can_undo());
    edit.redo();
    assert_eq!(edit.text().len(), 400 * 1024);
}

#[test]
fn selection_replacement_cut_and_paste_roundtrip() {
    let mut edit = TextEdit::single_line().with_text("héllo wörld 🎉");
    // Reverse selection (anchor after focus) normalizes.
    edit.select_range("héllo wörld 🎉".len(), "héllo ".len());
    assert_eq!(
        edit.selection(),
        Some(("héllo ".len(), "héllo wörld 🎉".len())),
        "reverse selection normalizes to (start, end)"
    );
    assert_eq!(edit.copy_text(), Some("wörld 🎉".to_owned()));
    edit.insert("there ");
    assert_eq!(edit.text(), "héllo there ", "insert replaces the selection");
    // Cut then paste at a new caret round-trips the exact bytes.
    let mut edit = TextEdit::single_line().with_text("alpha beta gamma");
    edit.select_range(6, 10);
    assert_eq!(edit.cut_text(), Some("beta".to_owned()));
    assert_eq!(edit.text(), "alpha  gamma");
    edit.set_cursor(0);
    edit.paste("beta ");
    assert_eq!(edit.text(), "beta alpha  gamma");
    edit.undo();
    assert_eq!(
        edit.text(),
        "alpha  gamma",
        "undo of paste restores cut state"
    );
}

#[test]
fn ime_preedit_update_cancel_commit_and_selection_replacement() {
    let mut edit = TextEdit::single_line().with_text("hello world");
    // Compose over the selection "world".
    edit.select_range(6, 11);
    edit.set_preedit(Some("せかい"), Some((3, 3)));
    // Display swaps the replaced range for the preedit; the buffer
    // itself is untouched and no undo step exists yet.
    assert_eq!(edit.display_text(), "hello せかい");
    assert_eq!(edit.preedit_cursor(), Some((3, 3)));
    assert_eq!(edit.display_cursor(), 6 + 3);
    assert_eq!(edit.paint_selection(), Some((6, 6 + "せかい".len())));
    assert_eq!(
        edit.text(),
        "hello world",
        "preedit never mutates the buffer"
    );
    assert!(!edit.can_undo(), "preedit records no history");
    // Update the composition in place.
    edit.set_preedit(Some("世界"), None);
    assert_eq!(edit.display_text(), "hello 世界");
    assert_eq!(
        edit.display_cursor(),
        6 + "世界".len(),
        "no cursor: end of preedit"
    );
    // Cancel: buffer, selection and history are exactly as before.
    edit.set_preedit(None, None);
    assert!(edit.preedit().is_none());
    assert_eq!(edit.display_text(), "hello world");
    assert_eq!(
        edit.selection(),
        Some((6, 11)),
        "cancel restores the selection view"
    );
    assert!(!edit.can_undo(), "cancel records nothing");
    // Re-compose and commit: the selection is replaced, one undo
    // step restores the pre-commit buffer.
    edit.set_preedit(Some("世界"), Some((99, 99)));
    assert_eq!(
        edit.display_cursor(),
        6 + "世界".len(),
        "preedit cursor clamps to the preedit length"
    );
    edit.commit_preedit();
    assert_eq!(edit.text(), "hello 世界");
    assert!(edit.preedit().is_none());
    assert!(edit.can_undo(), "commit is one undoable insert");
    edit.undo();
    assert_eq!(
        edit.text(),
        "hello world",
        "undo restores the replaced selection text"
    );
    // Empty commit clears the composition without touching the buffer.
    edit.set_preedit(Some(""), None);
    let before = edit.text().to_owned();
    let could_undo = edit.can_undo();
    edit.commit_preedit();
    assert_eq!(edit.text(), before);
    assert_eq!(edit.can_undo(), could_undo, "empty commit records nothing");
    assert!(edit.preedit().is_none());
}

#[test]
fn caret_scrolling_keeps_caret_visible_single_and_multiline() {
    // Measured single-line path: 10px per char prefix measure.
    let mut edit = TextEdit::single_line().with_font_size(20.0);
    edit.insert(&"a".repeat(40));
    edit.scroll_caret_into_view_with(100.0, &mut |prefix: &str| {
        prefix.chars().count() as f32 * 10.0
    });
    assert_eq!(edit.scroll_x(), 300.0, "caret at 400px, well is 100px");
    edit.set_cursor(0);
    edit.scroll_caret_into_view_with(100.0, &mut |prefix: &str| {
        prefix.chars().count() as f32 * 10.0
    });
    assert_eq!(edit.scroll_x(), 0.0, "caret home scrolls back to zero");
    // Typing further while scrolled keeps the caret in the well.
    edit.set_cursor(edit.text().len());
    edit.scroll_caret_into_view_with(100.0, &mut |prefix: &str| {
        prefix.chars().count() as f32 * 10.0
    });
    let before = edit.scroll_x();
    edit.insert("aaaaa");
    edit.scroll_caret_into_view_with(100.0, &mut |prefix: &str| {
        prefix.chars().count() as f32 * 10.0
    });
    assert!(
        edit.scroll_x() > before,
        "scroll follows the caret as it types past the well"
    );

    // Multiline vertical following.
    let mut area = TextEdit::multiline().with_font_size(10.0);
    area.insert(&"\n".repeat(30));
    area.set_viewport_height(52.0);
    area.scroll_caret_into_view_h(52.0);
    let line_h = 10.0_f32 * 1.32;
    assert!(area.scroll_y() > 0.0, "deep caret scrolls the well down");
    assert!(
        area.scroll_y() <= 31.0 * line_h - 52.0 + 0.01,
        "scroll stops at the content end: {}",
        area.scroll_y()
    );
    // Caret line (line 30 of 31) is inside [scroll_y, scroll_y+height).
    let caret_top = 30.0 * line_h;
    assert!(
        caret_top >= area.scroll_y() - 0.01 && caret_top < area.scroll_y() + 52.0,
        "caret line visible: top={caret_top}, scroll_y={}",
        area.scroll_y()
    );
    area.set_cursor(0);
    area.scroll_caret_into_view_h(52.0);
    assert_eq!(area.scroll_y(), 0.0, "caret home scrolls back to the top");
}

#[test]
fn large_paste_into_single_line_converts_every_newline() {
    let mut edit = TextEdit::single_line();
    let mut pasted = String::new();
    for i in 0..2000_usize {
        pasted.push_str(&format!("w{i}\r\n"));
    }
    edit.paste(&pasted);
    assert!(
        !edit.text().contains('\n'),
        "no LF survives single-line paste"
    );
    assert!(
        !edit.text().contains('\r'),
        "no CR survives single-line paste"
    );
    // Each CRLF became exactly one space; 2000 words + 2000 spaces.
    let expected_len: usize = (0..2000_usize).map(|i| format!("w{i}").len() + 1).sum();
    assert_eq!(edit.text().len(), expected_len);
    assert!(edit.text().starts_with("w0 w1 w2 "));
    // Multiline keeps the same paste verbatim (under the 1 MiB cap).
    let mut area = TextEdit::multiline();
    area.paste(&pasted);
    assert_eq!(area.text(), pasted.as_str());
}
