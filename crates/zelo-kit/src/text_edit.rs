//! Grapheme-safe text editing model behind single-line and multi-line inputs.
//!
//! Editing is pure model state: caret and selection maths live here, word and
//! line navigation in the private `words` module, pointer placement in the
//! private `pointer` module, and the painted input element plus IME caret
//! geometry in the private `view` module.

mod events;
mod limits;
mod pointer;
mod view;
mod viewport;
mod words;

#[cfg(test)]
mod altgr_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_stress;
#[cfg(test)]
mod undo_budget_tests;

use std::borrow::Cow;
use std::sync::atomic::{AtomicU64, Ordering};

use zelo_core::FieldId;

use crate::grapheme::{next_grapheme, previous_grapheme, snap_grapheme};

pub use events::{ClipboardText, EditOutcome};
pub use limits::MAX_TEXT_BYTES;

use self::limits::{MAX_HISTORY, MAX_HISTORY_BYTES, floored_len};

/// Process-wide source of field instance ids (D3). `Relaxed` is enough: the
/// counter only needs to hand out distinct values, not order them across
/// threads. Starts at 1 so `0` stays a value no edit can own.
static NEXT_INSTANCE_ID: AtomicU64 = AtomicU64::new(1);

fn next_instance_id() -> FieldId {
    FieldId::from_raw(NEXT_INSTANCE_ID.fetch_add(1, Ordering::Relaxed))
}

/// One undo step: text plus cursor and selection anchor.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Snapshot {
    text: String,
    cursor: usize,
    anchor: usize,
}

/// Grapheme-safe text edit state with selection, clipboard, undo/redo, and IME preedit.
#[derive(Debug, Clone)]
pub struct TextEdit {
    /// Process-unique identity stamped on the painted node so editing routes
    /// by instance, not by key path (D3). A clone keeps the same id.
    id: FieldId,
    text: String,
    cursor: usize,
    anchor: usize,
    placeholder: String,
    /// Accessible name, kept separate from the placeholder (a placeholder is
    /// a hint, not a name: it vanishes once typed and must not label the field).
    label: Option<String>,
    multiline: bool,
    undo: Vec<Snapshot>,
    /// Running byte total of undo snapshots (T27c; no per-edit re-sum).
    undo_bytes: usize,
    redo: Vec<Snapshot>,
    preedit: Option<String>,
    preedit_cursor: Option<(usize, usize)>,
    font_size: f32,
    /// Horizontal shift applied so the caret of a single-line field stays visible.
    scroll_x: f32,
    /// Vertical shift for multiline fields (T29a); encoded into the
    /// well's top padding like `scroll_x` is into the left.
    scroll_y: f32,
    /// Viewport height for multiline caret-follow (default 96px well).
    view_height: f32,
    /// A press started a selection that pointer movement keeps extending.
    dragging: bool,
}

impl TextEdit {
    /// Single-line input: newlines in inserted text are dropped.
    #[must_use]
    pub fn single_line() -> Self {
        Self {
            id: next_instance_id(),
            text: String::new(),
            cursor: 0,
            anchor: 0,
            placeholder: String::new(),
            label: None,
            multiline: false,
            undo: Vec::new(),
            undo_bytes: 0,
            redo: Vec::new(),
            preedit: None,
            preedit_cursor: None,
            font_size: 14.0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            view_height: 96.0,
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

    /// Process-unique identity of this edit instance (D3).
    ///
    /// `view_auto` stamps it on the painted node, and a clone keeps it, so
    /// the runtime's `Cx::edit_field` routes typed text to the focused field
    /// without a key path. Keep the `TextEdit` in app state: an edit built
    /// inside `view()` gets a fresh id on every frame.
    #[must_use]
    pub fn id(&self) -> FieldId {
        self.id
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

    /// Replaces the whole buffer (capped at [`MAX_TEXT_BYTES`]), resetting
    /// history and caret.
    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
        let capped = floored_len(&self.text, MAX_TEXT_BYTES);
        self.text.truncate(capped);
        self.cursor = self.text.len();
        self.anchor = self.cursor;
        self.undo.clear();
        self.undo_bytes = 0;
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

    /// Sets the selection from byte-index `anchor` and `focus` ends
    /// (T24e), each snapped to a grapheme boundary and clamped to the
    /// buffer. Direction is preserved: `anchor` may sit after `focus`
    /// for a reverse selection, and equal ends place a collapsed caret.
    /// Indices address [`Self::text`], not the composed display text.
    pub fn select_range(&mut self, anchor: usize, focus: usize) {
        self.anchor = snap_grapheme(&self.text, anchor);
        self.cursor = snap_grapheme(&self.text, focus);
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.text.len();
    }

    fn record(&mut self) {
        self.push_undo(Snapshot {
            text: self.text.clone(),
            cursor: self.cursor,
            anchor: self.anchor,
        });
        self.redo.clear();
    }

    /// Pushes an undo snapshot, maintaining the running byte total and
    /// trimming oldest steps past the count/byte budgets (T27c).
    fn push_undo(&mut self, snapshot: Snapshot) {
        self.undo_bytes = self.undo_bytes.saturating_add(snapshot.text.len());
        self.undo.push(snapshot);
        while self.undo.len() > MAX_HISTORY
            || (self.undo.len() > 1 && self.undo_bytes > MAX_HISTORY_BYTES)
        {
            let oldest = self.undo.remove(0);
            self.undo_bytes = self.undo_bytes.saturating_sub(oldest.text.len());
        }
    }

    fn pop_undo(&mut self) -> Option<Snapshot> {
        let snapshot = self.undo.pop()?;
        self.undo_bytes = self.undo_bytes.saturating_sub(snapshot.text.len());
        Some(snapshot)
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
            // Each newline sequence becomes one space (never silently
            // glued words: "a\nb" pastes as "a b", T27c).
            let mut out = String::with_capacity(insert.len());
            let mut chars = insert.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '\r' {
                    if chars.peek() == Some(&'\n') {
                        let _ = chars.next();
                    }
                    out.push(' ');
                } else if c == '\n' {
                    out.push(' ');
                } else {
                    out.push(c);
                }
            }
            out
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
        if !extend && let Some((start, _)) = self.selection() {
            self.move_caret(start, false);
            return;
        }
        let target = previous_grapheme(&self.text, self.cursor.min(self.text.len()));
        self.move_caret(target, extend);
    }

    /// Moves the caret one grapheme right.
    pub fn move_right(&mut self, extend: bool) {
        if !extend && let Some((_, end)) = self.selection() {
            self.move_caret(end, false);
            return;
        }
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
        let Some(snapshot) = self.pop_undo() else {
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
        self.push_undo(Snapshot {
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

    /// Buffer range the live composition replaces: the selection, or the
    /// collapsed caret range when nothing is selected.
    fn composition_range(&self) -> (usize, usize) {
        let (start, end) = self.selection().unwrap_or((self.cursor, self.cursor));
        let start = snap_grapheme(&self.text, start.min(self.text.len()));
        let end = snap_grapheme(&self.text, end.min(self.text.len())).max(start);
        (start, end)
    }

    /// Caret byte offset inside [`Self::display_text`], accounting for a
    /// live composition (start of the replaced range plus the preedit
    /// cursor, or the end of the preedit).
    #[must_use]
    pub fn display_cursor(&self) -> usize {
        if let Some(preedit) = self.preedit.as_deref() {
            let (start, _) = self.composition_range();
            let offset = self
                .preedit_cursor
                .map_or(preedit.len(), |(cursor, _)| cursor.min(preedit.len()));
            return start + offset;
        }
        if self.text.is_empty() { 0 } else { self.cursor }
    }

    /// Text shown to the painter: while composing, the buffer with the
    /// replaced range swapped for the preedit (`text[..start] + preedit +
    /// text[end..]`); otherwise the buffer, or the placeholder when empty.
    /// Borrowed whenever nothing is composing.
    #[must_use]
    pub fn display_text(&self) -> Cow<'_, str> {
        if let Some(preedit) = self.preedit.as_deref() {
            let (start, end) = self.composition_range();
            let mut composed = String::with_capacity(self.text.len() + preedit.len());
            composed.push_str(&self.text[..start]);
            composed.push_str(preedit);
            composed.push_str(&self.text[end..]);
            return Cow::Owned(composed);
        }
        if self.text.is_empty() {
            return Cow::Borrowed(&self.placeholder);
        }
        Cow::Borrowed(&self.text)
    }

    #[must_use]
    pub fn is_placeholder(&self) -> bool {
        self.preedit.is_none() && self.text.is_empty()
    }

    /// Highlighted range shown by the painter. While composing this is
    /// the preedit's range inside the composed display text; otherwise
    /// the buffer selection.
    #[must_use]
    pub fn paint_selection(&self) -> Option<(usize, usize)> {
        if let Some(preedit) = self.preedit.as_deref() {
            let (start, _) = self.composition_range();
            return Some((start, start + preedit.len()));
        }
        self.selection()
    }
}
