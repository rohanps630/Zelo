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

    /// Deletes from the caret to the next word boundary (or the selection).
    pub fn delete_word_forward(&mut self) {
        if self.selection().is_some() {
            self.record();
            let _ = self.delete_selection();
            return;
        }
        let cursor = self.cursor.min(self.text.len());
        if cursor >= self.text.len() {
            return;
        }
        let target = self.word_after(cursor);
        self.record();
        self.text.replace_range(cursor..target, "");
        self.anchor = self.cursor;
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

    /// Moves the caret one *visual* line up/down through wrapped lines,
    /// preserving the measured x-offset within the line (T35b). `measure`
    /// maps a text prefix to logical pixels (the same engine-free seam
    /// as `caret_offset_x_with`); `wrap_width` is the field's inner
    /// width. Falls back to logical-line movement when the width is
    /// unusable. The facade supplies a real engine measure + the
    /// field's inner width through `handle_key_measured` (T27d/T35b);
    /// engine-less `handle_key` keeps the logical path.
    pub fn move_line_by_with(
        &mut self,
        down: bool,
        extend: bool,
        wrap_width: f32,
        measure: &mut dyn FnMut(&str) -> f32,
    ) {
        if !self.multiline || !wrap_width.is_finite() || wrap_width <= 0.0 {
            self.move_line_by(down, extend);
            return;
        }
        let lines = self.visual_lines(wrap_width, measure);
        if lines.is_empty() {
            return;
        }
        let cursor = self.cursor.min(self.text.len());
        let current = lines
            .iter()
            .position(|&(start, end)| cursor >= start && cursor < end)
            .or_else(|| {
                lines
                    .iter()
                    .position(|&(start, end)| cursor == end && start <= cursor)
            })
            .unwrap_or(lines.len() - 1);
        let caret_x = measure(&self.text[lines[current].0..cursor]);
        let target_line = if down {
            current + 1
        } else {
            current.saturating_sub(1)
        };
        if target_line >= lines.len() || (target_line == current && !down) {
            self.move_caret(if down { self.text.len() } else { 0 }, extend);
            return;
        }
        let (start, end) = lines[target_line];
        // Grapheme in the target line whose measured x is closest.
        let mut best = start;
        let mut best_delta = f32::INFINITY;
        let mut index = start;
        loop {
            let dx = (measure(&self.text[start..index]) - caret_x).abs();
            if dx < best_delta {
                best_delta = dx;
                best = index;
            }
            if index >= end {
                break;
            }
            index = next_grapheme(&self.text, index).min(end);
        }
        self.move_caret(best, extend);
    }

    /// Visual (wrapped) line ranges `(start, end)` in byte offsets, split
    /// at logical newlines first, then greedily at `wrap_width` measured
    /// pixels (T35b). Line ends exclude the `\n` itself.
    fn visual_lines(
        &self,
        wrap_width: f32,
        measure: &mut dyn FnMut(&str) -> f32,
    ) -> Vec<(usize, usize)> {
        let mut lines = Vec::new();
        let mut seg_start = 0_usize;
        loop {
            let seg_end = self.text[seg_start..]
                .find('\n')
                .map_or(self.text.len(), |o| seg_start + o);
            let mut start = seg_start;
            loop {
                if measure(&self.text[start..seg_end]) <= wrap_width || start >= seg_end {
                    lines.push((start, seg_end));
                    break;
                }
                // Largest grapheme prefix fitting the width (at least one).
                let mut index = start;
                let mut fit = start;
                while index < seg_end {
                    let next = next_grapheme(&self.text, index).min(seg_end);
                    if next > start && measure(&self.text[start..next]) > wrap_width {
                        break;
                    }
                    fit = next;
                    index = next;
                    if fit >= seg_end {
                        break;
                    }
                }
                if fit == start {
                    fit = next_grapheme(&self.text, start).min(seg_end);
                }
                lines.push((start, fit));
                start = fit;
            }
            if seg_end >= self.text.len() {
                break;
            }
            seg_start = seg_end + 1;
        }
        lines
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
