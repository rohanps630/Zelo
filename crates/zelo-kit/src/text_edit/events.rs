//! Keyboard handling for [`TextEdit`]: one reusable key map (T27a) over
//! core input types, so the facade can route `AppEvent`s without the kit
//! depending on the facade (DAG: kit -> core only).

use zelo_core::{Key, KeyChord};

use super::TextEdit;

/// Clipboard surface text editing needs, abstracted over the platform
/// clipboard (facade) and test fakes (kit).
pub trait ClipboardText {
    /// Current clipboard text, or an error message to surface.
    fn get_text(&mut self) -> Result<String, String>;
    /// Replaces clipboard content, or an error message to surface.
    fn set_text(&mut self, text: &str) -> Result<(), String>;
}

/// Outcome of one handled key/edit event.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditOutcome {
    /// The key/event was consumed by the edit model.
    pub handled: bool,
    /// Text, caret, or selection changed (a rebuild/repaint is due).
    pub changed: bool,
    /// Clipboard failure to report (never silently discarded).
    pub error: Option<String>,
}

impl TextEdit {
    /// Applies one key chord (the keyboard half of text editing):
    /// grapheme/word/line movement with Shift-extension, selection
    /// collapse on plain arrows (T27b), Backspace/Delete, Home/End,
    /// Enter in multiline fields, and Ctrl/Cmd+A/C/X/V/Z/Y shortcuts.
    /// Clipboard errors are returned in `EditOutcome::error`.
    pub fn handle_key(&mut self, chord: KeyChord, clip: &mut dyn ClipboardText) -> EditOutcome {
        let before = (self.text.clone(), self.cursor, self.anchor);
        let mut outcome = EditOutcome {
            handled: true,
            changed: false,
            error: None,
        };
        let primary = chord.modifiers.ctrl || chord.modifiers.meta;
        let extend = chord.modifiers.shift;
        match chord.key {
            Key::Backspace => {
                if chord.modifiers.alt || chord.modifiers.ctrl {
                    self.delete_word_backward();
                } else {
                    self.backspace();
                }
            }
            Key::Delete => {
                if chord.modifiers.alt || chord.modifiers.ctrl {
                    self.delete_word_forward();
                } else {
                    self.delete_forward();
                }
            }
            Key::ArrowLeft => {
                if chord.modifiers.meta {
                    self.move_line_start(extend);
                } else if chord.modifiers.alt || chord.modifiers.ctrl {
                    self.move_word_left(extend);
                } else {
                    self.move_left(extend);
                }
            }
            Key::ArrowRight => {
                if chord.modifiers.meta {
                    self.move_line_end(extend);
                } else if chord.modifiers.alt || chord.modifiers.ctrl {
                    self.move_word_right(extend);
                } else {
                    self.move_right(extend);
                }
            }
            Key::ArrowUp if self.multiline => self.move_line_up(extend),
            Key::ArrowDown if self.multiline => self.move_line_down(extend),
            Key::Home => self.move_line_start(extend),
            Key::End => self.move_line_end(extend),
            Key::Enter if self.multiline => self.insert("\n"),
            Key::Character('a') if primary => self.select_all(),
            Key::Character('c') if primary => {
                if let Some(copied) = self.copy_text()
                    && let Err(error) = clip.set_text(&copied)
                {
                    outcome.error = Some(error);
                }
            }
            Key::Character('x') if primary => {
                if let Some(cut) = self.cut_text()
                    && let Err(error) = clip.set_text(&cut)
                {
                    outcome.error = Some(error);
                }
            }
            Key::Character('v') if primary => match clip.get_text() {
                Ok(pasted) => {
                    if !pasted.is_empty() {
                        self.paste(&pasted);
                    }
                }
                Err(error) => outcome.error = Some(error),
            },
            Key::Character('z') if primary => {
                if extend {
                    self.redo();
                } else {
                    self.undo();
                }
            }
            Key::Character('y') if primary => self.redo(),
            _ => {
                outcome.handled = false;
                return outcome;
            }
        }
        outcome.changed = before != (self.text.clone(), self.cursor, self.anchor);
        outcome
    }
}
