//! Grapheme-safe text editing model behind single-line and multi-line inputs.

use zelo_core::{Arena, Color, Edges, NodeId, PhaseError, Rect, SemanticRole, TextAlign};

use crate::grapheme::{next_grapheme, previous_grapheme, snap_grapheme};
use crate::{El, InteractionState, Theme};

/// One undo step: text plus cursor and selection anchor.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Snapshot {
    text: String,
    cursor: usize,
    anchor: usize,
}

const MAX_HISTORY: usize = 128;

/// Grapheme-safe text edit state with selection, clipboard, undo/redo, and IME preedit.
#[derive(Debug, Clone)]
pub struct TextEdit {
    text: String,
    cursor: usize,
    anchor: usize,
    placeholder: String,
    multiline: bool,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    preedit: Option<String>,
    preedit_cursor: Option<(usize, usize)>,
    font_size: f32,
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
            multiline: false,
            undo: Vec::new(),
            redo: Vec::new(),
            preedit: None,
            preedit_cursor: None,
            font_size: 14.0,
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

    /// Replaces the whole buffer, resetting history and caret.
    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.cursor = self.text.len();
        self.anchor = self.cursor;
        self.undo.clear();
        self.redo.clear();
        self.preedit = None;
        self.preedit_cursor = None;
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

    /// Approximate IME/caret rect in logical pixels, relative to `bounds`.
    #[must_use]
    pub fn ime_caret_rect(&self, bounds: Rect) -> Rect {
        let padding = Edges::xy(10.0, 8.0);
        let advance = self.font_size * 0.55;
        let line_start = self.text[..self.cursor.min(self.text.len())]
            .rfind('\n')
            .map_or(0, |index| index + 1);
        let column = self.text[line_start..self.cursor.min(self.text.len())]
            .chars()
            .count() as f32;
        let line = self.text[..line_start].matches('\n').count() as f32;
        Rect::new(
            bounds.x + padding.left + column * advance,
            bounds.y + padding.top + line * self.font_size * 1.32,
            2.0,
            self.font_size * 1.32,
        )
    }

    /// Builds the input element for this edit state (unfocused visual style).
    #[must_use]
    pub fn view(&self, theme: &Theme) -> El {
        self.view_state(theme, InteractionState::IDLE)
    }

    /// Builds the input element with an accent focus ring.
    #[must_use]
    pub fn view_focused(&self, theme: &Theme, focused: bool) -> El {
        let state = if focused {
            InteractionState::IDLE.focus()
        } else {
            InteractionState::IDLE
        };
        self.view_state(theme, state)
    }

    /// Builds the input element in `state`: recessed well, hairline border, and a
    /// crisp 2px accent ring while focused.
    #[must_use]
    pub fn view_state(&self, theme: &Theme, state: InteractionState) -> El {
        let placeholder = self.is_placeholder();
        let color: Color = if placeholder {
            theme.text_muted
        } else {
            theme.text
        };
        let height = if self.multiline { 96.0 } else { 34.0 };
        let (border_w, border_color) = if state.is_focused() {
            (2.0, theme.focus_ring)
        } else if state.is_hovered() {
            (1.0, theme.border_strong)
        } else {
            (1.0, theme.border)
        };
        let fill = if !state.is_enabled() {
            theme.surface
        } else {
            theme.input_bg
        };
        let focused = state.is_focused();
        let selection_or_caret = self.paint_selection().or_else(|| {
            focused.then(|| {
                let pos = if placeholder { 0 } else { self.cursor };
                (pos, pos)
            })
        });
        El::new()
            .role(SemanticRole::TextInput)
            .focusable(true)
            .focused(focused)
            .label(self.placeholder.clone())
            .text_align(TextAlign::Start)
            .center_vertical(!self.multiline)
            .font_size(self.font_size)
            .bg(fill)
            .fg(color)
            .border(border_w, border_color)
            .radius(theme.radius_sm)
            .px(10.0, 8.0)
            .h(height)
            .selection(selection_or_caret)
            .text_display(self.display_text())
    }

    /// Mounts the input element into `arena`, returning its node id.
    pub fn mount(&self, arena: &mut Arena, theme: &Theme) -> Result<NodeId, PhaseError> {
        self.view(theme).mount(arena)
    }
}

#[cfg(test)]
mod tests;
