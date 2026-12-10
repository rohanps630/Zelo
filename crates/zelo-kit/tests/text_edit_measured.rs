//! Measured key handling (T27d/T35b facade-supply path): with a real
//! measure + wrap width supplied, ArrowUp/Down travel *visual*
//! (wrapped) lines preserving measured x, and single-line caret
//! scrolling follows measured prefix widths — not the 0.55em
//! approximation or the logical-line column.

use zelo_core::{Key, KeyChord, Modifiers};

fn chord(key: Key) -> KeyChord {
    KeyChord::with_modifiers(key, Modifiers::NONE)
}
use zelo_kit::{ClipboardText, TextEdit};

struct NullClip;

impl ClipboardText for NullClip {
    fn get_text(&mut self) -> Result<String, String> {
        Ok(String::new())
    }
    fn set_text(&mut self, _text: &str) -> Result<(), String> {
        Ok(())
    }
}

/// Fake engine measure: every char is 20px wide (2x the 0.55em
/// approximation at the default 14px font would only give 7.7px).
fn wide_measure(prefix: &str) -> f32 {
    prefix.chars().count() as f32 * 20.0
}

/// Monospace fake measure: 10px per char.
fn mono_measure(prefix: &str) -> f32 {
    prefix.chars().count() as f32 * 10.0
}

#[test]
fn measured_end_scrolls_the_caret_into_view_with_real_widths() {
    // 10 chars at 20px = 200px caret; a 100px well must scroll 100px.
    // The approximation (10 * 14 * 0.55 = 77px) would not scroll at all.
    let mut edit = TextEdit::single_line().with_text("ああああああああああ");
    edit.set_cursor(0);
    let mut clip = NullClip;
    let outcome = edit.handle_key_measured(chord(Key::End), &mut clip, 100.0, &mut wide_measure);
    assert!(outcome.handled && outcome.changed, "End moved the caret");
    assert_eq!(edit.cursor(), edit.text().len());
    assert_eq!(
        edit.scroll_x(),
        100.0,
        "measured caret width 200px scrolls a 100px well by 100px"
    );

    // Contrast: the unmeasured path keeps the approximation (no scroll).
    let mut plain = TextEdit::single_line().with_text("ああああああああああ");
    plain.set_cursor(0);
    let outcome = plain.handle_key(chord(Key::End), &mut clip);
    assert!(outcome.handled && outcome.changed);
    assert_eq!(
        plain.scroll_x(),
        0.0,
        "approximation leaves the well unscrolled"
    );
}

#[test]
fn measured_down_moves_to_the_next_visual_line() {
    // One logical line of 30 chars wrapped at 50px (5 chars/line).
    // Down from column 0 lands at the next visual line's start (5),
    // preserving x — the logical path would jump to the buffer end.
    let text = "a".repeat(30);
    let mut edit = TextEdit::multiline().with_text(text.clone());
    edit.set_cursor(0);
    let mut clip = NullClip;
    let outcome =
        edit.handle_key_measured(chord(Key::ArrowDown), &mut clip, 50.0, &mut mono_measure);
    assert!(outcome.handled && outcome.changed, "Down moved the caret");
    assert_eq!(
        edit.cursor(),
        5,
        "caret lands at the second visual line, same x (column 0)"
    );

    // Contrast: logical-line Down has no next line, so it goes to end.
    let mut plain = TextEdit::multiline().with_text(text.clone());
    plain.set_cursor(0);
    let _ = plain.handle_key(chord(Key::ArrowDown), &mut clip);
    assert_eq!(
        plain.cursor(),
        plain.text().len(),
        "logical Down clamps to end"
    );
}

#[test]
fn measured_down_preserves_x_offset_within_the_line() {
    // Caret at x=20px (char 2) on visual line 1; Down keeps x=20px on
    // visual line 2 (char 7), not character column 2 of a logical line.
    let text = "a".repeat(30);
    let mut edit = TextEdit::multiline().with_text(text);
    edit.set_cursor(2);
    let mut clip = NullClip;
    let _ = edit.handle_key_measured(chord(Key::ArrowDown), &mut clip, 50.0, &mut mono_measure);
    assert_eq!(edit.cursor(), 7, "x preserved: line2 start 5 + 2 chars");
}

#[test]
fn measured_up_from_second_visual_line_returns() {
    let text = "a".repeat(30);
    let mut edit = TextEdit::multiline().with_text(text);
    edit.set_cursor(7);
    let mut clip = NullClip;
    let _ = edit.handle_key_measured(chord(Key::ArrowUp), &mut clip, 50.0, &mut mono_measure);
    assert_eq!(
        edit.cursor(),
        2,
        "Up returns to the first visual line, same x"
    );
}
