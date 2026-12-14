//! Phase 3(d): `set_text` clears the undo history AND its running
//! byte total, so a stale `undo_bytes` cannot trim every later
//! history to a single step.

use super::*;

#[test]
fn set_text_resets_the_undo_byte_budget() {
    // Build history past the byte budget: ~1 MiB snapshots, edited
    // back and forth 18 times (each edit records the pre-edit buffer).
    let mut edit = TextEdit::single_line();
    edit.set_text("a".repeat(MAX_TEXT_BYTES));
    for _ in 0..9 {
        edit.backspace();
        edit.insert("a");
    }
    assert!(
        edit.undo_bytes > 0,
        "setup: history must have accumulated undo bytes"
    );
    assert!(edit.can_undo(), "setup: history must be present");

    edit.set_text("");
    assert_eq!(
        edit.undo_bytes, 0,
        "set_text must reset the running undo byte total with the history"
    );
    assert!(edit.undo.is_empty(), "set_text clears the undo steps");

    // Three separate undoable edits must all survive (the stale total
    // used to trim each push back to a single retained step).
    edit.insert("a");
    edit.insert("b");
    edit.insert("c");
    assert_eq!(edit.text(), "abc");
    assert_eq!(
        edit.undo.len(),
        3,
        "all three post-set_text steps must be retained"
    );

    edit.undo();
    assert_eq!(edit.text(), "ab");
    edit.undo();
    assert_eq!(edit.text(), "a");
    edit.undo();
    assert_eq!(edit.text(), "", "all three edits undo");
    assert!(!edit.can_undo());
}
