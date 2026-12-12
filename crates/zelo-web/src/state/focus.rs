//! Canvas + window focus tracking (pure-move extraction from
//! `state.rs` for the per-file LOC ratchet; behavior unchanged).

/// Canvas + window focus as two DOM facts; the runtime hears
/// `FocusChanged` only on conjunction changes (window handlers are an
/// idempotent backstop; duplicate edges collapse to one event).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FocusTracker {
    canvas_focused: bool,
    window_focused: bool,
}

impl FocusTracker {
    /// At mount the canvas is unfocused; the window counts as focused
    /// (its initial `focus` may have fired before listeners attached).
    pub(crate) fn new() -> Self {
        Self {
            canvas_focused: false,
            window_focused: true,
        }
    }

    /// Whether the runtime currently believes the app is focused.
    #[must_use]
    pub(crate) fn reported(&self) -> bool {
        self.canvas_focused && self.window_focused
    }

    /// Folds a canvas `focus`/`blur` edge in; returns the payload to
    /// dispatch when the reported state actually changed.
    pub(crate) fn canvas_focus(&mut self, focused: bool) -> Option<bool> {
        let before = self.reported();
        self.canvas_focused = focused;
        settle(before, self.reported())
    }

    /// Folds a window `focus`/`blur` edge in (see [`Self::canvas_focus`]).
    pub(crate) fn window_focus(&mut self, focused: bool) -> Option<bool> {
        let before = self.reported();
        self.window_focused = focused;
        settle(before, self.reported())
    }
}

impl Default for FocusTracker {
    fn default() -> Self {
        Self::new()
    }
}

fn settle(before: bool, after: bool) -> Option<bool> {
    (after != before).then_some(after)
}
