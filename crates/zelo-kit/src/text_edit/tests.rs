use super::*;

#[test]
fn multibyte_editing_never_splits_a_boundary() {
    let mut edit = TextEdit::single_line().with_text("héllo wörld 🎉");
    assert_eq!(edit.cursor(), "héllo wörld 🎉".len());

    edit.move_left(false);
    assert_eq!(
        edit.cursor(),
        "héllo wörld ".len(),
        "one grapheme, not one byte"
    );
    edit.delete_forward();
    assert_eq!(edit.text(), "héllo wörld ", "the whole 4-byte emoji goes");
    edit.insert("🚀");
    assert_eq!(edit.text(), "héllo wörld 🚀");

    // Backspace also removes a whole grapheme cluster, never a partial one.
    let mut emoji = TextEdit::single_line().with_text("héllo 🎉");
    emoji.backspace();
    assert_eq!(emoji.text(), "héllo ");

    // Moving through every grapheme and back is always on a char boundary.
    edit.set_cursor(0);
    for _ in 0..edit.text().len() + 4 {
        assert!(edit.text().is_char_boundary(edit.cursor()));
        edit.move_right(false);
    }
    assert_eq!(edit.cursor(), edit.text().len());
}

#[test]
fn selection_copy_cut_paste_and_undo_redo() {
    let mut edit = TextEdit::single_line().with_text("alpha beta");
    edit.select_all();
    assert_eq!(edit.selection(), Some((0, 10)));
    assert_eq!(edit.copy_text(), Some("alpha beta".to_owned()));

    let cut = edit.cut_text();
    assert_eq!(cut, Some("alpha beta".to_owned()));
    assert!(edit.is_empty());

    edit.paste("gamma");
    assert_eq!(edit.text(), "gamma");
    edit.undo();
    assert_eq!(edit.text(), "");
    edit.redo();
    assert_eq!(edit.text(), "gamma");

    edit.set_cursor(0);
    edit.insert("delta ");
    assert_eq!(edit.text(), "delta gamma");
}

#[test]
fn single_line_drops_newlines_and_placeholder_shows() {
    let mut edit = TextEdit::single_line().with_placeholder("Search…");
    assert!(edit.is_placeholder());
    assert_eq!(edit.display_text(), "Search…");

    edit.insert("two\nlines\r");
    assert_eq!(edit.text(), "twolines");
    assert!(!edit.is_placeholder());
    assert_eq!(edit.display_text(), "twolines");

    let mut area = TextEdit::multiline();
    area.insert("a\nb");
    assert_eq!(area.text(), "a\nb");
    area.set_cursor(0);
    area.move_line_end(true);
    assert_eq!(area.cursor(), 1, "line end of the first line");
}

#[test]
fn ime_preedit_commits_into_the_buffer() {
    let mut edit = TextEdit::single_line();
    edit.set_preedit(Some("にほん"), Some((0, 6)));
    assert_eq!(edit.display_text(), "にほん");
    assert_eq!(edit.preedit_cursor(), Some((0, 6)));
    assert!(!edit.can_undo());

    edit.commit_preedit();
    assert_eq!(edit.text(), "にほん");
    assert!(edit.preedit().is_none());
    assert_eq!(edit.display_text(), "にほん");
}

#[test]
fn caret_rect_tracks_lines_and_columns() {
    let mut edit = TextEdit::multiline().with_text("one\ntwo");
    let bounds = Rect::new(10.0, 20.0, 200.0, 96.0);
    edit.set_cursor(0);
    let first = edit.ime_caret_rect(bounds);
    assert!(first.y > bounds.y);

    edit.move_line_end(false);
    let second = edit.ime_caret_rect(bounds);
    assert!(second.x > first.x);
    edit.insert("\nthree");
    let third = edit.ime_caret_rect(bounds);
    assert!(third.y > second.y);
}
