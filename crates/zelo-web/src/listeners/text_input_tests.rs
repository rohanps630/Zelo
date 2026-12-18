//! A07: the browser keyboard bridge commits AltGr and Option characters,
//! ignores plain shortcuts, and never double-commits during IME composition.

use super::browser_commits_text;

#[test]
fn web_altgr_printable_character_commits() {
    // Windows AltGr arrives as Ctrl+Alt with the character in `event.key`.
    assert!(browser_commits_text("@", true, false, true, false));
    assert!(browser_commits_text("{", true, false, true, false));
    assert!(browser_commits_text("€", true, false, true, false));
}

#[test]
fn web_option_printable_character_commits() {
    // macOS Option-composed characters arrive with Alt only.
    assert!(browser_commits_text("é", false, false, true, false));
    assert!(browser_commits_text("å", false, false, true, false));
    assert!(browser_commits_text("a", false, false, false, false));
}

#[test]
fn web_shortcuts_do_not_insert_text() {
    // Cmd/Meta chords and plain Ctrl chords are shortcuts, not text.
    assert!(!browser_commits_text("c", false, true, false, false));
    assert!(!browser_commits_text("a", true, false, false, false));
    assert!(!browser_commits_text("a", false, true, true, false));
    // Non-printable and multi-character key values never commit.
    assert!(!browser_commits_text("", false, false, false, false));
    assert!(!browser_commits_text("Enter", false, false, false, false));
    assert!(!browser_commits_text("Process", false, false, false, false));
}

#[test]
fn web_composition_does_not_double_commit() {
    // While an IME composition is active, keydown echoes are suppressed;
    // compositionend owns the single commit.
    assert!(!browser_commits_text("a", false, false, false, true));
    assert!(!browser_commits_text("@", true, false, true, true));
    assert!(!browser_commits_text("é", false, false, true, true));
}
