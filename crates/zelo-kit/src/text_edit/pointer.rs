//! Pointer interaction: click-to-place caret, double-click word select, and drag.

use crate::grapheme::snap_grapheme;

use super::TextEdit;

impl TextEdit {
    /// Places the caret at `index` and anchors a drag-select from there.
    ///
    /// `clicks` is the click count of the press: a double click selects the
    /// word under the pointer instead of collapsing the caret.
    pub fn pointer_down(&mut self, index: usize, clicks: u32) {
        self.preedit = None;
        self.preedit_cursor = None;
        let index = snap_grapheme(&self.text, index);
        if clicks >= 3 {
            self.cursor = index;
            self.anchor = index;
            self.move_line_start(false);
            self.move_line_end(true);
            self.dragging = false;
            return;
        }
        if clicks == 2 {
            self.select_word_at(index);
            self.dragging = false;
            return;
        }
        self.cursor = index;
        self.anchor = index;
        self.dragging = true;
    }

    /// Extends the selection to `index` while the pointer is held down.
    ///
    /// Returns `true` when the caret moved, so the app only rebuilds on a real
    /// selection change rather than on every pixel of pointer movement.
    pub fn pointer_drag(&mut self, index: usize) -> bool {
        if !self.dragging {
            return false;
        }
        let target = snap_grapheme(&self.text, index);
        if target == self.cursor {
            return false;
        }
        self.cursor = target;
        true
    }

    /// Ends a drag-select, keeping the selection that was made.
    pub fn pointer_up(&mut self) {
        self.dragging = false;
    }

    #[must_use]
    pub fn is_dragging(&self) -> bool {
        self.dragging
    }
}
