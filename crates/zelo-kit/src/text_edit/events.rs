//! Keyboard handling for [`TextEdit`]: one reusable key map (T27a) over
//! core input types, so the facade can route `AppEvent`s without the kit
//! depending on the facade (DAG: kit -> core only).

use zelo_core::{Key, KeyChord};

use super::TextEdit;

/// Optional measured-path inputs for `handle_key_inner`: the field's
/// inner wrap width plus the shaping measure (`prefix -> logical px`).
type Measured<'a> = Option<(f32, &'a mut dyn FnMut(&str) -> f32)>;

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
#[must_use = "apply this outcome; `changed` means the frame needs a rebuild"]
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
        self.handle_key_inner(chord, clip, None)
    }

    /// [`Self::handle_key`] with a shaping measure supplied (T27d/T35b):
    /// `measure` maps a text prefix to logical pixels exactly as the
    /// painted run shapes it, and `wrap_width` is the field's inner
    /// content width. Supplied, vertical arrows travel wrapped visual
    /// lines preserving measured x (`move_line_by_with`), a
    /// single-line field scrolls its caret into view by measured
    /// prefix width after every key, and a multiline field scrolls
    /// its caret line into view vertically (H7); without it, the
    /// logical-line and 0.55em-approximation behaviour of
    /// [`Self::handle_key`] applies (multiline caret-follow included).
    /// The facade routes through this with the runtime's text engine
    /// and the focused field's laid-out inner width.
    pub fn handle_key_measured(
        &mut self,
        chord: KeyChord,
        clip: &mut dyn ClipboardText,
        wrap_width: f32,
        measure: &mut dyn FnMut(&str) -> f32,
    ) -> EditOutcome {
        self.handle_key_inner(chord, clip, Some((wrap_width, measure)))
    }

    fn handle_key_inner(
        &mut self,
        chord: KeyChord,
        clip: &mut dyn ClipboardText,
        mut measured: Measured<'_>,
    ) -> EditOutcome {
        let before = (
            self.text.clone(),
            self.cursor,
            self.anchor,
            self.scroll_x,
            self.scroll_y,
        );
        let mut outcome = EditOutcome {
            handled: true,
            changed: false,
            error: None,
        };
        // Ctrl+Alt is AltGr on many keyboard layouts. Keep Meta and plain
        // Ctrl shortcuts, while allowing those printable characters through
        // to the following Text event.
        let primary = chord.modifiers.meta || (chord.modifiers.ctrl && !chord.modifiers.alt);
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
            Key::ArrowUp if self.multiline => match &mut measured {
                Some((wrap_width, measure)) => {
                    self.move_line_by_with(false, extend, *wrap_width, &mut **measure)
                }
                None => self.move_line_up(extend),
            },
            Key::ArrowDown if self.multiline => match &mut measured {
                Some((wrap_width, measure)) => {
                    self.move_line_by_with(true, extend, *wrap_width, &mut **measure)
                }
                None => self.move_line_down(extend),
            },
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
        // Keep the caret inside its well after any key that moved it:
        // single-line horizontally by shaped width (measured path,
        // T27d), multiline vertically by logical line (H7) at the
        // model's viewport height, which is also the painted well
        // height.
        if let Some((wrap_width, measure)) = measured
            && !self.multiline
        {
            self.scroll_caret_into_view_with(wrap_width, measure);
        }
        if self.multiline {
            let height = self.view_height;
            self.scroll_caret_into_view_h(height);
        }
        outcome.changed = before
            != (
                self.text.clone(),
                self.cursor,
                self.anchor,
                self.scroll_x,
                self.scroll_y,
            );
        outcome
    }
}
