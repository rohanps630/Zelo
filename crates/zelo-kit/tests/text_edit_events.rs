//! TextEdit event handling and IME display contracts (T11b, T27).

use zelo_kit::TextEdit;

#[test]
fn ime_preedit_composes_into_existing_text_at_cursor() {
    let mut edit = TextEdit::single_line().with_text("hello world");
    edit.set_cursor(5);
    edit.set_preedit(Some("あ"), None);
    assert_eq!(edit.display_text(), "helloあ world");
    assert_eq!(
        edit.display_cursor(),
        5 + "あ".len(),
        "caret sits after the preedit inside the composed display text"
    );
    assert_eq!(edit.paint_selection(), Some((5, 5 + "あ".len())));

    edit.commit_preedit();
    assert_eq!(edit.text(), "helloあ world");
    assert_eq!(edit.preedit(), None);
}

#[test]
fn ime_preedit_replaces_the_selection() {
    let mut edit = TextEdit::single_line().with_text("hello world");
    edit.set_cursor(11);
    edit.set_anchor(6);
    edit.set_preedit(Some("世界"), Some((3, 3)));
    assert_eq!(edit.display_text(), "hello 世界");
    assert_eq!(edit.display_cursor(), 9, "start 6 + preedit cursor byte 3");
    edit.set_preedit(None, None);
    assert_eq!(
        edit.display_text(),
        "hello world",
        "cancel restores the buffer"
    );
}

#[test]
fn ime_preedit_on_empty_buffer_behaves_as_before() {
    let mut edit = TextEdit::single_line().with_placeholder("Search…");
    edit.set_preedit(Some("にほん"), None);
    assert_eq!(edit.display_text(), "にほん");
    assert_eq!(edit.display_cursor(), "にほん".len());
    edit.commit_preedit();
    assert_eq!(edit.text(), "にほん");
}

use zelo_core::{Key, KeyChord, Modifiers};
use zelo_kit::{ClipboardText, TextEdit as Edit2};

struct FakeClip {
    stored: Option<String>,
    fail_get: bool,
    fail_set: bool,
}

impl FakeClip {
    fn new() -> Self {
        Self {
            stored: None,
            fail_get: false,
            fail_set: false,
        }
    }
    fn failing() -> Self {
        Self {
            stored: None,
            fail_get: true,
            fail_set: true,
        }
    }
}

impl ClipboardText for FakeClip {
    fn get_text(&mut self) -> Result<String, String> {
        if self.fail_get {
            Err("clipboard unavailable".to_owned())
        } else {
            Ok(self.stored.clone().unwrap_or_default())
        }
    }
    fn set_text(&mut self, text: &str) -> Result<(), String> {
        if self.fail_set {
            Err("clipboard unavailable".to_owned())
        } else {
            self.stored = Some(text.to_owned());
            Ok(())
        }
    }
}

fn chord(key: Key) -> KeyChord {
    KeyChord::with_modifiers(key, Modifiers::NONE)
}

fn ctrl(key: Key) -> KeyChord {
    KeyChord::with_modifiers(
        key,
        Modifiers {
            shift: false,
            ctrl: true,
            alt: false,
            meta: false,
        },
    )
}

#[test]
fn handle_key_covers_movement_deletion_and_shortcuts() {
    let mut edit = Edit2::single_line().with_text("hello world");
    edit.set_cursor(11);
    let mut clip = FakeClip::new();

    let out = edit.handle_key(chord(Key::Backspace), &mut clip);
    assert!(out.handled && out.changed);
    assert_eq!(edit.text(), "hello worl");

    let out = edit.handle_key(ctrl(Key::Character('a')), &mut clip);
    assert!(out.handled);
    assert_eq!(edit.selection(), Some((0, 10)));

    let out = edit.handle_key(ctrl(Key::Character('c')), &mut clip);
    assert!(out.handled && !out.changed && out.error.is_none());
    assert_eq!(clip.stored.as_deref(), Some("hello worl"));

    let out = edit.handle_key(ctrl(Key::Character('x')), &mut clip);
    assert!(out.changed);
    assert_eq!(edit.text(), "");

    let out = edit.handle_key(ctrl(Key::Character('v')), &mut clip);
    assert!(out.changed);
    assert_eq!(edit.text(), "hello worl");

    let out = edit.handle_key(ctrl(Key::Character('z')), &mut clip);
    assert!(out.changed);
    assert_eq!(edit.text(), "", "undo reverts the paste");

    let out = edit.handle_key(
        KeyChord::with_modifiers(
            Key::Character('z'),
            Modifiers {
                shift: true,
                ctrl: true,
                alt: false,
                meta: false,
            },
        ),
        &mut clip,
    );
    assert!(out.handled);
    assert_eq!(edit.text(), "hello worl", "shift+ctrl+z redoes");

    // Word movement + Home/End.
    edit.set_cursor(0);
    let _ = edit.handle_key(ctrl(Key::ArrowRight), &mut clip);
    assert!(edit.cursor() > 0, "ctrl+Right jumps a word");
    let _ = edit.handle_key(chord(Key::End), &mut clip);
    assert_eq!(edit.cursor(), edit.text().len());
    let _ = edit.handle_key(chord(Key::Home), &mut clip);
    assert_eq!(edit.cursor(), 0);

    // Unbound keys are not handled.
    let out = edit.handle_key(chord(Key::Function(1)), &mut clip);
    assert!(!out.handled);
}

#[test]
fn handle_key_clipboard_errors_are_reported_not_discarded() {
    let mut edit = Edit2::single_line().with_text("secret");
    edit.set_cursor(6);
    let _ = edit.handle_key(ctrl(Key::Character('a')), &mut FakeClip::new());
    let mut failing = FakeClip::failing();
    let out = edit.handle_key(ctrl(Key::Character('x')), &mut failing);
    assert_eq!(out.error.as_deref(), Some("clipboard unavailable"));
    let out = edit.handle_key(ctrl(Key::Character('v')), &mut failing);
    assert_eq!(out.error.as_deref(), Some("clipboard unavailable"));
}

#[test]
fn plain_arrows_collapse_selection_to_its_edge() {
    let mut edit = Edit2::single_line().with_text("hello");
    edit.set_cursor(4);
    edit.set_anchor(1);
    assert_eq!(edit.selection(), Some((1, 4)));
    let _ = edit.handle_key(chord(Key::ArrowLeft), &mut FakeClip::new());
    assert_eq!(edit.cursor(), 1, "Left collapses to selection start");
    assert_eq!(edit.selection(), None);

    edit.set_cursor(4);
    edit.set_anchor(1);
    let _ = edit.handle_key(chord(Key::ArrowRight), &mut FakeClip::new());
    assert_eq!(edit.cursor(), 4, "Right collapses to selection end");

    // Shift extends instead.
    edit.set_cursor(4);
    edit.set_anchor(1);
    let shift_left = KeyChord::with_modifiers(Key::ArrowLeft, Modifiers::SHIFT);
    let _ = edit.handle_key(shift_left, &mut FakeClip::new());
    assert_eq!(
        edit.selection(),
        Some((1, 3)),
        "shift+Left extends the focus end"
    );
}

#[test]
fn enter_inserts_newline_only_in_multiline() {
    let mut single = Edit2::single_line().with_text("ab");
    single.set_cursor(2);
    let out = single.handle_key(chord(Key::Enter), &mut FakeClip::new());
    assert!(!out.handled, "single-line Enter belongs to the app");
    assert_eq!(single.text(), "ab");

    let mut multi = Edit2::multiline().with_text("ab");
    multi.set_cursor(2);
    let out = multi.handle_key(chord(Key::Enter), &mut FakeClip::new());
    assert!(out.handled && out.changed);
    assert_eq!(multi.text(), "ab\n");
}

#[test]
fn crlf_is_one_grapheme_for_backspace() {
    let mut edit = Edit2::multiline().with_text("a\r\nb");
    edit.set_cursor(3);
    edit.backspace();
    assert_eq!(edit.text(), "ab", "Backspace over CRLF removes both bytes");
    assert_eq!(edit.cursor(), 1);
}

#[test]
fn single_line_paste_turns_newline_sequences_into_one_space() {
    let mut edit = Edit2::single_line();
    edit.paste("a\nb");
    assert_eq!(edit.text(), "a b");
    let mut edit = Edit2::single_line();
    edit.paste("a\r\nb");
    assert_eq!(edit.text(), "a b");
}

#[test]
fn undo_byte_budget_bounds_retained_snapshots() {
    let base = "x".repeat(600_000);
    let mut edit = Edit2::single_line().with_text(base);
    edit.set_cursor(edit.text().len());
    for _ in 0..40 {
        edit.insert("y");
    }
    let mut undos = 0usize;
    while edit.can_undo() {
        edit.undo();
        undos += 1;
    }
    assert!(
        (20..40).contains(&undos),
        "16 MiB byte budget retains ~27 of 40 snapshots, undid {undos}"
    );
}

#[test]
fn measured_caret_scroll_keeps_wide_text_visible() {
    // Fake measure: every char is 2x the approximation's advance
    // (e.g. CJK glyphs at this font size).
    let mut edit = Edit2::single_line().with_text("你好世界你好世界");
    edit.set_cursor(edit.text().len());
    let mut measure = |prefix: &str| prefix.chars().count() as f32 * 20.0;
    edit.scroll_caret_into_view_with(100.0, &mut measure);
    let caret_x = edit.caret_offset_x_with(&mut measure);
    assert!(
        caret_x - edit.scroll_x() <= 100.0,
        "measured caret {caret_x} must stay inside the 100px well (scroll {})",
        edit.scroll_x()
    );
    // The approximation would scroll far too little for the same text.
    let mut approx = Edit2::single_line().with_text("你好世界你好世界");
    approx.set_cursor(approx.text().len());
    approx.scroll_caret_into_view(100.0);
    assert!(
        approx.scroll_x() < edit.scroll_x(),
        "approximation under-scrolls wide text ({} vs {})",
        approx.scroll_x(),
        edit.scroll_x()
    );
}

#[test]
fn undo_snapshot_cost_is_measured() {
    // T27e measure-first: typing into a near-cap buffer clones the whole
    // text per keystroke (snapshot). Decision rule: >4 ms/keystroke in
    // release would justify coalescing; numbers recorded in the RUNLOG.
    let mut edit = Edit2::single_line().with_text("x".repeat(1024 * 1024 - 4096));
    edit.set_cursor(edit.text().len());
    let start = std::time::Instant::now();
    for _ in 0..100 {
        edit.insert("y");
    }
    let per_key_ms = start.elapsed().as_secs_f64() * 1000.0 / 100.0;
    eprintln!("undo snapshot cost: {per_key_ms:.3} ms/keystroke on a ~1 MiB buffer");
    assert!(
        per_key_ms < 100.0,
        "sanity bound only; decision rule is 4 ms"
    );
}

#[test]
fn textarea_caret_follows_and_wheel_clamps() {
    let mut edit = Edit2::multiline().with_text(
        "l1\nl2\nl3\nl4\nl5\nl6\nl7\nl8\nl9\nl10\nl11\nl12\nl13\nl14\nl15\nl16\nl17\nl18\nl19\nl20",
    );
    edit.set_cursor(edit.text().len());
    edit.scroll_caret_into_view_h(96.0);
    assert!(
        edit.scroll_y() > 0.0,
        "caret at line 20 must scroll the well"
    );
    let line_h = 14.0 * 1.32;
    let caret_bottom = 20.0 * line_h;
    assert!(
        caret_bottom <= edit.scroll_y() + 96.0 + 0.01,
        "caret bottom {caret_bottom} inside viewport [{}..{}]",
        edit.scroll_y(),
        edit.scroll_y() + 96.0
    );
    let max = edit.scroll_y();
    edit.scroll_by(10_000.0);
    assert_eq!(edit.scroll_y(), max, "wheel clamps at content end");
    edit.scroll_by(-20_000.0);
    assert_eq!(edit.scroll_y(), 0.0, "wheel clamps at content start");
    // Typing more lines keeps following.
    edit.set_cursor(edit.text().len());
    edit.insert("\nl21\nl22");
    edit.scroll_caret_into_view_h(96.0);
    assert!(edit.scroll_y() > max);
}

#[test]
fn arrow_up_down_walk_wrapped_visual_lines_by_x() {
    // T35b: with a monospace fake measure (10px/char) and a 50px wrap,
    // "abcdefghij" wraps after 5 chars; Up/Down move between *visual*
    // lines inside one logical line, preserving the x-offset.
    let mut mono = |s: &str| s.chars().count() as f32 * 10.0;
    let mut edit = TextEdit::multiline().with_text("abcdefghij");
    edit.set_cursor(7);
    edit.move_line_by_with(false, false, 50.0, &mut mono);
    assert_eq!(edit.cursor(), 2, "up: visual line 2 col 2 -> line 1 col 2");
    edit.move_line_by_with(true, false, 50.0, &mut mono);
    assert_eq!(edit.cursor(), 7, "down returns by x-offset");
    edit.move_line_by_with(true, false, 50.0, &mut mono);
    assert_eq!(edit.cursor(), 10, "down past the last visual line -> end");

    // Proportional fake measure: 'W' is 30px, others 10px. Caret x is
    // preserved, NOT the character column (logical Up would land at 3).
    let mut prop = |s: &str| {
        s.chars()
            .map(|c| if c == 'W' { 30.0 } else { 10.0 })
            .sum::<f32>()
    };
    let mut edit = TextEdit::multiline().with_text("WWWW");
    edit.set_cursor(4);
    edit.move_line_by_with(false, false, 100.0, &mut prop);
    assert_eq!(
        edit.cursor(),
        1,
        "x=30 in line 2 maps to x=30 (index 1) in line 1"
    );
}
