//! Grapheme-safe text editing model behind single-line and multi-line inputs.
//!
//! Editing is pure model state: caret and selection maths live here, word and
//! line navigation in the private `words` module, pointer placement in the
//! private `pointer` module, and the painted input element plus IME caret
//! geometry in the private `view` module.

mod pointer;
mod view;
mod words;

#[cfg(test)]
mod tests;

use crate::grapheme::{next_grapheme, previous_grapheme, snap_grapheme};

/// One undo step: text plus cursor and selection anchor.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Snapshot {
    text: String,
    cursor: usize,
    anchor: usize,
}

const MAX_HISTORY: usize = 128;

/// Largest buffer the edit model will hold (1 MiB), enforced on every entry
/// path (`set_text`, `insert`/paste) at a char boundary. Without a cap, a
/// huge paste — times up to 128 full-buffer undo snapshots — is an
/// unbounded-memory footgun.
pub const MAX_TEXT_BYTES: usize = 1024 * 1024;
/// Total bytes retained across undo snapshots (16 MiB budget): oldest
/// steps drop first once the budget is exceeded.
const MAX_HISTORY_BYTES: usize = 16 * 1024 * 1024;

/// Truncates `value` to at most `max` bytes, floored to a char boundary.
fn floored_len(value: &str, max: usize) -> usize {
    if value.len() <= max {
        return value.len();
    }
    let mut end = max;
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    end
}

/// Grapheme-safe text edit state with selection, clipboard, undo/redo, and IME preedit.
#[derive(Debug, Clone)]
pub struct TextEdit {
    text: String,
    cursor: usize,
    anchor: usize,
    placeholder: String,
    /// Accessible name, kept separate from the placeholder (a placeholder is
    /// a hint, not a name: it vanishes once typed and must not label the field).
    label: Option<String>,
    multiline: bool,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    preedit: Option<String>,
    preedit_cursor: Option<(usize, usize)>,
    font_size: f32,
    /// Horizontal shift applied so the caret of a single-line field stays visible.
    scroll_x: f32,
    /// A press started a selection that pointer movement keeps extending.
    dragging: bool,
}

impl TextEdit {
    /// Single-line input: newlines in inserted text are dropped.
    #[must_use]
    pub fn single_line() -> Self {
        Self {
            text: String::new(),
            cursor: 0,
            anchor: 0,
            placeholder: String::new(),
            label: None,
            multiline: false,
            undo: Vec::new(),
            redo: Vec::new(),
            preedit: None,
            preedit_cursor: None,
            font_size: 14.0,
            scroll_x: 0.0,
            dragging: false,
        }
    }

    /// Multi-line input that keeps newlines.
    #[must_use]
    pub fn multiline() -> Self {
        let mut edit = Self::single_line();
        edit.multiline = true;
        edit
    }

    #[must_use]
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.set_text(text);
        self
    }

    #[must_use]
    pub fn with_placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// Sets the accessible name (screen-reader label) for the field. This is
    /// intentionally separate from the placeholder hint; when `None`, the
    /// placeholder is used as a last-resort name.
    #[must_use]
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The accessible name set via [`TextEdit::with_label`], if any.
    #[must_use]
    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    #[must_use]
    pub fn with_font_size(mut self, font_size: f32) -> Self {
        self.font_size = font_size.max(6.0);
        self
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    #[must_use]
    pub fn placeholder(&self) -> &str {
        &self.placeholder
    }

    #[must_use]
    pub fn is_multiline(&self) -> bool {
        self.multiline
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Approximate horizontal caret position in logical pixels.
    ///
    /// The exact advance needs a shaping engine, which views do not own; the
    /// 0.55em approximation is only used to decide whether to shift the well.
    #[must_use]
    pub fn caret_offset_x(&self) -> f32 {
        let caret = self.cursor.min(self.text.len());
        let chars = self
            .text
            .char_indices()
            .take_while(|(index, _)| *index < caret)
            .count();
        chars as f32 * self.font_size * 0.55
    }

    /// Current horizontal shift of a single-line field, in logical pixels.
    #[must_use]
    pub fn scroll_x(&self) -> f32 {
        self.scroll_x
    }

    /// Shifts a single-line field just enough to keep the caret visible.
    ///
    /// Multiline fields wrap, so they never scroll horizontally.
    pub fn scroll_caret_into_view(&mut self, content_width: f32) {
        if self.multiline || !content_width.is_finite() || content_width <= 0.0 {
            return;
        }
        let caret = self.caret_offset_x();
        if caret > self.scroll_x + content_width {
            self.scroll_x = caret - content_width;
        } else if caret < self.scroll_x {
            self.scroll_x = caret;
        }
        self.scroll_x = self.scroll_x.max(0.0);
    }

    #[must_use]
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    #[must_use]
    pub fn anchor(&self) -> usize {
        self.anchor
    }

    /// Normalized selection range, or [`None`] when the caret is collapsed.
    #[must_use]
    pub fn selection(&self) -> Option<(usize, usize)> {
        (self.anchor != self.cursor)
            .then(|| (self.anchor.min(self.cursor), self.anchor.max(self.cursor)))
    }

    #[must_use]
    pub fn preedit(&self) -> Option<&str> {
        self.preedit.as_deref()
    }

    /// Replaces the whole buffer (capped at [`MAX_TEXT_BYTES`]), resetting
    /// history and caret.
    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
        let capped = floored_len(&self.text, MAX_TEXT_BYTES);
        self.text.truncate(capped);
        self.cursor = self.text.len();
        self.anchor = self.cursor;
        self.undo.clear();
        self.redo.clear();
        self.preedit = None;
        self.preedit_cursor = None;
        self.dragging = false;
    }

    /// Places the caret at `index`, snapped to a grapheme boundary.
    pub fn set_cursor(&mut self, index: usize) {
        self.cursor = snap_grapheme(&self.text, index);
        self.anchor = self.cursor;
    }

    /// Extends the selection to `index`, snapped to a grapheme boundary.
    pub fn set_anchor(&mut self, index: usize) {
        self.anchor = snap_grapheme(&self.text, index);
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.text.len();
    }

    fn record(&mut self) {
        self.undo.push(Snapshot {
            text: self.text.clone(),
            cursor: self.cursor,
            anchor: self.anchor,
        });
        if self.undo.len() > MAX_HISTORY {
            let _ = self.undo.remove(0);
        }
        // Byte budget: with a near-cap buffer, 128 snapshots could retain
        // 128 MiB. Drop oldest steps until the retained total fits.
        let mut retained: usize = self.undo.iter().map(|s| s.text.len()).sum();
        while self.undo.len() > 1 && retained > MAX_HISTORY_BYTES {
            let oldest = self.undo.remove(0);
            retained -= oldest.text.len();
        }
        self.redo.clear();
    }

    /// Deletes every selected byte range, returning `true` if anything was removed.
    fn delete_selection(&mut self) -> bool {
        let Some((start, end)) = self.selection() else {
            return false;
        };
        self.text.replace_range(start..end, "");
        self.cursor = start;
        self.anchor = start;
        true
    }

    /// Inserts `insert` at the caret (or over the selection).
    pub fn insert(&mut self, insert: &str) {
        if insert.is_empty() {
            return;
        }
        let filtered: String = if self.multiline {
            insert.to_owned()
        } else {
            insert
                .chars()
                .filter(|c| *c != '\n' && *c != '\r')
                .collect()
        };
        if filtered.is_empty() {
            return;
        }
        // Cap the resulting buffer at MAX_TEXT_BYTES (accounting for the
        // selection this insert replaces), truncating the pasted text at a
        // char boundary rather than the buffer mid-grapheme.
        let selected_len = self
            .selection()
            .map_or(0, |(start, end)| end.saturating_sub(start));
        let room = MAX_TEXT_BYTES.saturating_sub(self.text.len().saturating_sub(selected_len));
        let mut filtered = filtered;
        let capped = floored_len(&filtered, room);
        filtered.truncate(capped);
        if filtered.is_empty() {
            return;
        }
        self.record();
        let _ = self.delete_selection();
        let at = self.cursor.min(self.text.len());
        self.text.insert_str(at, &filtered);
        self.cursor = at + filtered.len();
        self.anchor = self.cursor;
    }

    /// Deletes backwards by one grapheme, or the whole selection.
    pub fn backspace(&mut self) {
        if self.selection().is_some() {
            self.record();
            let _ = self.delete_selection();
            return;
        }
        if self.cursor == 0 {
            return;
        }
        let start = previous_grapheme(&self.text, self.cursor);
        self.record();
        self.text.replace_range(start..self.cursor, "");
        self.cursor = start;
        self.anchor = start;
    }

    /// Deletes forward by one grapheme, or the whole selection.
    pub fn delete_forward(&mut self) {
        if self.selection().is_some() {
            self.record();
            let _ = self.delete_selection();
            return;
        }
        if self.cursor >= self.text.len() {
            return;
        }
        let end = next_grapheme(&self.text, self.cursor);
        self.record();
        self.text.replace_range(self.cursor..end, "");
        self.anchor = self.cursor;
    }

    /// Moves the caret one grapheme left, extending the selection when `extend` is set.
    pub fn move_left(&mut self, extend: bool) {
        let target = previous_grapheme(&self.text, self.cursor.min(self.text.len()));
        self.move_caret(target, extend);
    }

    /// Moves the caret one grapheme right.
    pub fn move_right(&mut self, extend: bool) {
        let target = next_grapheme(&self.text, self.cursor.min(self.text.len()));
        self.move_caret(target, extend);
    }

    /// Moves the caret to the start of the current line (or the buffer start).
    pub fn move_line_start(&mut self, extend: bool) {
        let target = self.text[..self.cursor.min(self.text.len())]
            .rfind('\n')
            .map_or(0, |index| index + 1);
        self.move_caret(target, extend);
    }

    /// Moves the caret to the end of the current line (or the buffer end).
    pub fn move_line_end(&mut self, extend: bool) {
        let target = self.text[self.cursor.min(self.text.len())..]
            .find('\n')
            .map_or(self.text.len(), |index| self.cursor + index);
        self.move_caret(target, extend);
    }

    fn move_caret(&mut self, target: usize, extend: bool) {
        self.cursor = target;
        if !extend {
            self.anchor = target;
        }
    }

    /// Text content suitable for the clipboard, if anything is selected.
    #[must_use]
    pub fn copy_text(&self) -> Option<String> {
        let (start, end) = self.selection()?;
        self.text.get(start..end).map(str::to_owned)
    }

    /// Cuts the selection, returning the removed text.
    pub fn cut_text(&mut self) -> Option<String> {
        let copied = self.copy_text()?;
        self.record();
        let _ = self.delete_selection();
        Some(copied)
    }

    /// Replaces the selection with pasted text.
    pub fn paste(&mut self, text: &str) {
        self.insert(text);
    }

    pub fn undo(&mut self) {
        let Some(snapshot) = self.undo.pop() else {
            return;
        };
        self.redo.push(Snapshot {
            text: self.text.clone(),
            cursor: self.cursor,
            anchor: self.anchor,
        });
        self.restore(snapshot);
    }

    pub fn redo(&mut self) {
        let Some(snapshot) = self.redo.pop() else {
            return;
        };
        self.undo.push(Snapshot {
            text: self.text.clone(),
            cursor: self.cursor,
            anchor: self.anchor,
        });
        self.restore(snapshot);
    }

    fn restore(&mut self, snapshot: Snapshot) {
        self.text = snapshot.text;
        self.cursor = snap_grapheme(&self.text, snapshot.cursor);
        self.anchor = snap_grapheme(&self.text, snapshot.anchor);
    }

    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Applies an IME composition without committing it to the buffer.
    pub fn set_preedit(&mut self, text: Option<&str>, cursor: Option<(usize, usize)>) {
        self.preedit = text.map(str::to_owned);
        self.preedit_cursor = cursor;
    }

    #[must_use]
    pub fn preedit_cursor(&self) -> Option<(usize, usize)> {
        self.preedit_cursor
    }

    /// Commits the active composition into the buffer.
    pub fn commit_preedit(&mut self) {
        if let Some(preedit) = self.preedit.take() {
            self.insert(&preedit);
        }
        self.preedit_cursor = None;
    }

    /// Text shown to the painter: the buffer, the live composition, or the placeholder.
    #[must_use]
    pub fn display_text(&self) -> &str {
        if let Some(preedit) = self.preedit.as_deref() {
            return preedit;
        }
        if self.text.is_empty() {
            return &self.placeholder;
        }
        &self.text
    }

    #[must_use]
    pub fn is_placeholder(&self) -> bool {
        self.preedit.is_none() && self.text.is_empty()
    }

    /// Highlighted range shown by the painter (only for the real buffer).
    #[must_use]
    pub fn paint_selection(&self) -> Option<(usize, usize)> {
        if self.preedit.is_some() {
            return None;
        }
        self.selection()
    }
}
