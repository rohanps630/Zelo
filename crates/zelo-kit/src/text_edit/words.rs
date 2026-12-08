//! Word and line navigation: word jumps, word deletion, and multi-line travel.

use unicode_segmentation::UnicodeSegmentation;

use crate::grapheme::{next_grapheme, snap_grapheme};

use super::TextEdit;

/// Byte ranges of every alphanumeric run, ignoring spaces and punctuation.
fn word_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut offset = 0usize;
    for segment in text.split_word_bounds() {
        let start = offset;
        offset += segment.len();
        if segment.chars().next().is_some_and(char::is_alphanumeric) {
            spans.push((start, offset));
        }
    }
    spans
}

/// Byte range of the word containing `index`, or a collapsed caret when none does.
fn word_at(text: &str, index: usize) -> (usize, usize) {
    word_spans(text)
        .into_iter()
        .find(|(start, end)| index >= *start && index <= *end)
        .unwrap_or((index, index))
}

impl TextEdit {
    /// Word boundary before `index`: a word end first, then the next word start.
    ///
    /// Visiting both stops keeps the native Option+Left rhythm instead of
    /// skipping a whole word on every press.
    fn word_before(&self, index: usize) -> usize {
        word_spans(&self.text)
            .into_iter()
            .rev()
            .flat_map(|(start, end)| [end, start])
            .find(|stop| *stop < index)
            .unwrap_or(0)
    }

    /// Word boundary after `index`, symmetrically to [`TextEdit::word_before`].
    fn word_after(&self, index: usize) -> usize {
        word_spans(&self.text)
            .into_iter()
            .flat_map(|(start, end)| [start, end])
            .find(|stop| *stop > index)
            .unwrap_or(self.text.len())
    }

    /// Start of the word before `index`, skipping the whitespace in between.
    fn word_start_before(&self, index: usize) -> usize {
        word_spans(&self.text)
            .into_iter()
            .map(|(start, _)| start)
            .rfind(|start| *start < index)
            .unwrap_or(0)
    }

    /// Jumps the caret to the previous word boundary, extending the selection.
    pub fn move_word_left(&mut self, extend: bool) {
        let target = self.word_before(self.cursor.min(self.text.len()));
        self.move_caret(target, extend);
    }

    /// Jumps the caret to the next word boundary, extending the selection.
    pub fn move_word_right(&mut self, extend: bool) {
        let target = self.word_after(self.cursor.min(self.text.len()));
        self.move_caret(target, extend);
    }

    /// Deletes from the previous word boundary to the caret (or the selection).
    pub fn delete_word_backward(&mut self) {
        if self.selection().is_some() {
            self.record();
            let _ = self.delete_selection();
            return;
        }
        if self.cursor == 0 {
            return;
        }
        let target = self.word_start_before(self.cursor.min(self.text.len()));
        self.record();
        self.text.replace_range(target..self.cursor, "");
        self.cursor = target;
        self.anchor = target;
    }

    /// Selects the whole word around `index` (a double click inside the text).
    pub fn select_word_at(&mut self, index: usize) {
        let index = snap_grapheme(&self.text, index);
        let (start, end) = word_at(&self.text, index);
        self.anchor = start;
        self.cursor = end;
    }

    /// Moves the caret one line up, keeping the character column (multi-line only).
    pub fn move_line_up(&mut self, extend: bool) {
        self.move_line_by(false, extend);
    }

    /// Moves the caret one line down, keeping the character column (multi-line only).
    pub fn move_line_down(&mut self, extend: bool) {
        self.move_line_by(true, extend);
    }

    fn move_line_by(&mut self, down: bool, extend: bool) {
        if !self.multiline {
            let target = if down { self.text.len() } else { 0 };
            self.move_caret(target, extend);
            return;
        }
        let cursor = self.cursor.min(self.text.len());
        let line_start = self.text[..cursor].rfind('\n').map_or(0, |index| index + 1);
        let column = self.text[line_start..cursor].chars().count();
        let target = if down {
            match self.text[cursor..].find('\n') {
                Some(offset) => {
                    let next_start = cursor + offset + 1;
                    let end = self.text[next_start..]
                        .find('\n')
                        .map_or(self.text.len(), |index| next_start + index);
                    self.column_index(next_start, end, column)
                }
                None => self.text.len(),
            }
        } else if line_start == 0 {
            0
        } else {
            let previous_end = line_start - 1;
            let start = self.text[..previous_end]
                .rfind('\n')
                .map_or(0, |index| index + 1);
            self.column_index(start, previous_end, column)
        };
        self.move_caret(target, extend);
    }

    /// Byte index `column` characters after `start`, never past `end`.
    fn column_index(&self, start: usize, end: usize, column: usize) -> usize {
        let mut index = start;
        for _ in 0..column {
            if index >= end {
                break;
            }
            index = next_grapheme(&self.text, index);
        }
        index.min(end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_spans_ignore_spaces_and_punctuation() {
        assert_eq!(
            word_spans("alpha beta, gamma"),
            vec![(0, 5), (6, 10), (12, 17)]
        );
        assert_eq!(word_spans("   "), Vec::new());
        assert_eq!(word_at("alpha beta", 6), (6, 10));
        assert_eq!(word_at("alpha beta", 5), (0, 5), "a word end belongs left");
        assert_eq!(word_at("alpha beta", 0), (0, 5));
    }
}
