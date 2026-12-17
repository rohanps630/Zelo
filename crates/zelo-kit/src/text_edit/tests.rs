use super::*;
use zelo_core::Rect;

#[test]
fn single_line_scrolling_keeps_the_caret_inside_the_well() -> Result<(), Box<dyn std::error::Error>>
{
    let mut edit = TextEdit::single_line().with_font_size(20.0);
    edit.insert("a long value that will not fit");

    // The caret is far past the 100px content box, so the field shifts by
    // exactly caret - width = 330 - 100.
    edit.scroll_caret_into_view(100.0);
    assert_eq!(edit.caret_offset_x(), 30.0 * 20.0 * 0.55);
    assert_eq!(edit.scroll_x(), 230.0);

    // The mounted view carries the shift as negative left padding.
    let theme = crate::Theme::dark();
    let mut arena = zelo_core::Arena::new();
    let node_id = edit
        .view_focused(&theme, false)
        .w(120.0)
        .mount(&mut arena)?;
    let node = arena.get(node_id).ok_or("mounted field node")?;
    assert_eq!(node.layout.padding.left, 10.0 - 230.0);

    // Moving back to the start scrolls the well back to zero.
    edit.move_line_start(false);
    edit.scroll_caret_into_view(100.0);
    assert_eq!(edit.scroll_x(), 0.0);

    // Multiline text wraps and never scrolls horizontally.
    let mut area = TextEdit::multiline().with_text("line one\nline two");
    area.scroll_caret_into_view(10.0);
    assert_eq!(area.scroll_x(), 0.0);
    Ok(())
}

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
fn single_line_newlines_become_spaces_and_placeholder_shows() {
    let mut edit = TextEdit::single_line().with_placeholder("Search…");
    assert!(edit.is_placeholder());
    assert_eq!(edit.display_text(), "Search…");

    edit.insert("two\nlines\r");
    // T27c: each newline sequence becomes one space (never glued words).
    assert_eq!(edit.text(), "two lines ");
    assert!(!edit.is_placeholder());
    assert_eq!(edit.display_text(), "two lines ");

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
fn ime_caret_rect_follows_the_composition_not_the_buffer() {
    let mut edit = TextEdit::single_line().with_text("ab");
    let bounds = Rect::new(0.0, 0.0, 200.0, 40.0);
    edit.set_cursor(1);
    let buffer = edit.ime_caret_rect(bounds);

    edit.set_preedit(Some("にほん"), Some((9, 9)));
    // The composition replaces the collapsed caret range at offset 1.
    assert_eq!(edit.display_text(), "aにほんb");
    let composed = edit.ime_caret_rect(bounds);
    assert!(
        composed.x > buffer.x,
        "the candidate window anchors at the visible preedit caret"
    );

    edit.set_preedit(Some("にほん"), Some((0, 0)));
    let start = edit.ime_caret_rect(bounds);
    assert!(
        start.x < composed.x,
        "a preedit caret at 0 sits at the start"
    );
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

#[test]
fn word_jumps_and_word_deletion_stop_at_word_boundaries() {
    let mut edit = TextEdit::single_line().with_text("alpha beta gamma");
    let end = edit.text().len();
    edit.set_cursor(end);

    // Option+Left walks a word's start, then the previous word's end.
    edit.move_word_left(false);
    assert_eq!(edit.cursor(), "alpha beta ".len());
    edit.move_word_left(false);
    assert_eq!(edit.cursor(), "alpha beta".len(), "a word start steps back");
    edit.move_word_left(false);
    assert_eq!(edit.cursor(), "alpha ".len());
    edit.move_word_left(false);
    assert_eq!(edit.cursor(), "alpha".len());
    edit.move_word_left(false);
    assert_eq!(edit.cursor(), 0, "the first word clamps to the start");

    edit.move_word_right(false);
    assert_eq!(edit.cursor(), "alpha".len());
    edit.move_word_right(false);
    assert_eq!(edit.cursor(), "alpha ".len());
    edit.move_word_right(false);
    assert_eq!(edit.cursor(), "alpha beta".len());
    edit.move_word_right(true);
    assert_eq!(edit.cursor(), "alpha beta ".len());
    assert_eq!(
        edit.selection(),
        Some(("alpha beta".len(), "alpha beta ".len())),
        "Shift extends the jump into a selection"
    );
    edit.move_word_right(false);
    assert_eq!(edit.selection(), None, "plain jumps collapse the selection");

    // Option+Backspace deletes the previous word, never one character.
    edit.select_all();
    edit.paste("alpha beta gamma");
    edit.delete_word_backward();
    assert_eq!(edit.text(), "alpha beta ");
    edit.delete_word_backward();
    assert_eq!(edit.text(), "alpha ", "the word and its trailing space go");
    edit.delete_word_backward();
    assert_eq!(edit.text(), "");
    edit.undo();
    assert_eq!(edit.text(), "alpha ");
    edit.set_cursor(0);
    edit.delete_word_backward();
    assert_eq!(edit.text(), "alpha ", "the start is a no-op");
}

#[test]
fn multiline_arrows_keep_the_column_across_lines() {
    let mut area = TextEdit::multiline().with_text("one\nthird\nfifth");
    area.set_cursor(2);
    area.move_line_down(false);
    assert_eq!(area.cursor(), "one\nth".len(), "column 2 of the next line");
    area.move_line_down(false);
    assert_eq!(area.cursor(), "one\nthird\nfi".len());
    area.move_line_up(false);
    assert_eq!(area.cursor(), "one\nth".len(), "the column comes back up");
    area.move_line_up(true);
    assert_eq!(area.cursor(), 2);
    assert_eq!(
        area.selection(),
        Some((2, "one\nth".len())),
        "Shift extends the line jump"
    );
    area.move_line_down(false);
    assert_eq!(area.cursor(), "one\nth".len());
    assert_eq!(area.anchor(), area.cursor());

    // The last line clamps to the end of the buffer.
    let end = area.text().len();
    area.set_cursor(end);
    area.move_line_down(false);
    assert_eq!(area.cursor(), end);
    // The first line clamps to the start of the buffer.
    area.set_cursor(2);
    area.move_line_up(false);
    assert_eq!(area.cursor(), 0);

    // A single-line field treats Up and Down as start and end of the buffer.
    let mut edit = TextEdit::single_line().with_text("short");
    edit.move_line_up(false);
    assert_eq!(edit.cursor(), 0);
    edit.move_line_down(false);
    assert_eq!(edit.cursor(), "short".len());
}

#[test]
fn pointer_placement_drags_a_selection_and_double_click_selects_a_word() {
    let mut edit = TextEdit::single_line().with_text("select this word");
    edit.pointer_down(3, 1);
    assert_eq!(edit.cursor(), 3);
    assert!(edit.is_dragging());

    assert!(edit.pointer_drag(9), "dragging extends the selection");
    assert_eq!(edit.selection(), Some((3, 9)));
    assert!(!edit.pointer_drag(9), "an unchanged drag reports nothing");
    edit.pointer_up();
    assert!(!edit.is_dragging());
    assert!(!edit.pointer_drag(20), "a finished drag never extends");
    assert_eq!(edit.selection(), Some((3, 9)));

    edit.pointer_down(8, 2);
    assert_eq!(edit.selection(), Some((7, 11)), "a double click selects");
    assert!(!edit.is_dragging());
    assert_eq!(edit.copy_text(), Some("this".to_owned()));

    // Placement snaps to a grapheme boundary instead of splitting an emoji.
    let mut emoji = TextEdit::single_line().with_text("héllo 🎉");
    emoji.pointer_down(8, 1);
    assert!(emoji.text().is_char_boundary(emoji.cursor()));
    assert_eq!(emoji.cursor(), 7, "the emoji start, never its bytes");
}

#[test]
fn buffer_and_history_stay_within_byte_budgets() {
    // set_text caps at MAX_TEXT_BYTES on a char boundary.
    let huge = "é".repeat(MAX_TEXT_BYTES); // 2 bytes per char, 2 MiB total
    let mut edit = TextEdit::multiline().with_text(huge);
    assert_eq!(edit.text().len(), MAX_TEXT_BYTES);
    assert!(edit.text().is_char_boundary(edit.text().len()));

    // Inserting into a full buffer is a no-op (and records no history).
    let before = edit.text().to_owned();
    edit.insert("more");
    assert_eq!(edit.text(), before);
    assert!(!edit.can_undo());

    // Replacing a selection in a full buffer fits exactly the freed room.
    edit.select_all();
    edit.insert("small");
    assert_eq!(edit.text(), "small");

    // Undo history respects its byte budget: 200 KiB steps would retain
    // ~38 MiB across 20 snapshots, so the oldest steps must drop.
    let mut growing = TextEdit::multiline();
    let chunk = "x".repeat(200 * 1024);
    for _ in 0..20 {
        growing.insert(&chunk);
    }
    assert!(growing.can_undo());
    let mut undos = 0_usize;
    while growing.can_undo() {
        growing.undo();
        undos += 1;
        if undos > 20 {
            break;
        }
    }
    assert!(
        undos < 20,
        "history byte budget dropped oldest steps: {undos}"
    );
}

#[test]
fn disabled_field_is_disabled_in_the_arena_and_label_separate_from_placeholder()
-> Result<(), Box<dyn std::error::Error>> {
    let theme = crate::Theme::dark();
    let edit = TextEdit::single_line()
        .with_placeholder("e.g. a@b.c")
        .with_label("Email address");
    let mut arena = zelo_core::Arena::new();
    let disabled = crate::InteractionState::IDLE.disable();
    let node = edit.view_state(&theme, disabled).mount(&mut arena)?;
    let node = arena.get(node).ok_or("field node mounted")?;
    assert!(node.disabled, "disabled state reaches the arena node");
    assert!(!node.focusable, "disabled field is not a Tab stop");
    assert_eq!(
        node.label.as_deref(),
        Some("Email address"),
        "accessible name comes from with_label, not the placeholder"
    );

    // Without an explicit label the placeholder remains the fallback name.
    let unnamed = TextEdit::single_line().with_placeholder("Search…");
    let mut arena = zelo_core::Arena::new();
    let node = unnamed
        .view_state(&theme, crate::InteractionState::IDLE)
        .mount(&mut arena)?;
    let node = arena.get(node).ok_or("field node mounted")?;
    assert!(!node.disabled);
    assert_eq!(node.label.as_deref(), Some("Search…"));
    Ok(())
}
