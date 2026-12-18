use super::{ClipboardText, TextEdit};
use zelo_core::{Key, KeyChord, Modifiers};

#[derive(Default)]
struct Clipboard;

impl ClipboardText for Clipboard {
    fn get_text(&mut self) -> Result<String, String> {
        Ok(String::new())
    }

    fn set_text(&mut self, _text: &str) -> Result<(), String> {
        Ok(())
    }
}

fn chord(character: char, ctrl: bool, meta: bool, alt: bool) -> KeyChord {
    KeyChord {
        key: Key::Character(character),
        modifiers: Modifiers {
            ctrl,
            meta,
            alt,
            shift: false,
        },
    }
}

#[test]
fn altgr_shortcut_letters_do_not_run_editor_commands_before_text_insertion() {
    for character in ['a', 'c', 'x', 'v', 'z', 'y'] {
        let mut edit = TextEdit::single_line().with_text("seed");
        edit.move_line_start(false);
        let outcome = edit.handle_key(chord(character, true, false, true), &mut Clipboard);
        assert!(!outcome.handled, "AltGr+{character} must pass through");
        assert!(
            !outcome.changed,
            "AltGr+{character} must not run a shortcut"
        );
        edit.insert(&character.to_string());
        assert_eq!(edit.text(), format!("{character}seed"));
    }
}

#[test]
fn plain_ctrl_and_meta_still_run_select_all() {
    for primary in [
        chord('a', true, false, false),
        chord('a', false, true, false),
    ] {
        let mut edit = TextEdit::single_line().with_text("seed");
        let outcome = edit.handle_key(primary, &mut Clipboard);
        assert!(outcome.handled);
        assert!(outcome.changed);
        assert_eq!(edit.selection(), Some((0, 4)));
    }
}
