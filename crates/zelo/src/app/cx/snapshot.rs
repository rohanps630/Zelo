//! Interaction-state reads: hover, press, focus, click count and hit
//! testing, split out of `cx.rs` to stay under the per-file ratchet.
//!
//! Aggregate reads (whole-snapshot getters) opt the whole view out of the
//! per-control fast path; per-control reads register just that control via
//! the `mark_*` helpers, which is what keeps a hover on an unread control a
//! paint-only frame.

use zelo_core::{NodeId, NodeKey, Point, hit_interactive_key, hit_label};
use zelo_kit::InteractionState;

use super::Cx;

impl Cx<'_> {
    /// Aggregate reads (whole-snapshot getters) opt the whole view out of
    /// the per-control fast path; per-control reads register just that
    /// control via `mark_label_read` / `mark_key_read`.
    fn mark_point_read(&self) {
        self.interaction_read.borrow_mut().mark_point();
    }

    fn mark_label_read(&self, label: &str) {
        self.interaction_read.borrow_mut().mark_label(label);
    }

    fn mark_key_read(&self, key: NodeKey) {
        self.interaction_read.borrow_mut().mark_key(key);
    }

    pub(super) fn mark_focus_read(&self) {
        self.interaction_read.borrow_mut().mark_focus();
    }

    /// Latest OS appearance reported to the runtime; `true` (dark) until
    /// the platform first reports otherwise (B1).
    #[must_use]
    pub fn prefers_dark(&self) -> bool {
        self.prefers_dark
    }

    /// Label of the element that held keyboard focus at frame start.
    #[must_use]
    pub fn focused_label(&self) -> Option<String> {
        self.mark_focus_read();
        self.focused_label.clone()
    }

    /// Stable key of the element that held keyboard focus at frame start.
    #[must_use]
    pub fn focused_key(&self) -> Option<NodeKey> {
        self.mark_focus_read();
        self.focused_key
    }

    /// Label of the interactive control under the pointer.
    #[must_use]
    pub fn hovered_label(&self) -> Option<String> {
        self.mark_point_read();
        self.hovered_label.clone()
    }

    /// Stable key of the interactive control under the pointer.
    #[must_use]
    pub fn hovered_key(&self) -> Option<NodeKey> {
        self.mark_point_read();
        self.hovered_key
    }

    /// Label of the interactive control under the pointer press.
    #[must_use]
    pub fn pressed_label(&self) -> Option<String> {
        self.mark_point_read();
        self.pressed_label.clone()
    }

    /// Stable key of the interactive control under the pointer press.
    #[must_use]
    pub fn pressed_key(&self) -> Option<NodeKey> {
        self.mark_point_read();
        self.pressed_key
    }

    /// Click count of the current press: `2` is a double click.
    #[must_use]
    pub fn clicks(&self) -> u32 {
        self.mark_point_read();
        self.clicks
    }

    /// Hover, press, and focus state of the control labelled `label`.
    ///
    /// One call replaces the per-app `ControlStates` struct every catalog-style
    /// app used to hand-write, and the returned state is exactly what widgets
    /// render from.
    #[must_use]
    pub fn state_of(&self, label: &str) -> InteractionState {
        self.mark_label_read(label);
        let mut state = InteractionState::IDLE;
        if self.hovered_label.as_deref() == Some(label) {
            state = state.hover();
        }
        if self.pressed_label.as_deref() == Some(label) {
            state = state.press();
        }
        if self.focused_label.as_deref() == Some(label) {
            state = state.focus();
        }
        state
    }

    /// Hover, press, and focus state of the element keyed by `key`.
    ///
    /// Two steppers whose buttons both read `"+"` keep distinct keys
    /// ([`NodeKey::path`]), so hovering, pressing, or focusing one never
    /// changes the other.
    #[must_use]
    pub fn state_of_key(&self, key: NodeKey) -> InteractionState {
        self.mark_key_read(key);
        let mut state = InteractionState::IDLE;
        if self.hovered_key == Some(key) {
            state = state.hover();
        }
        if self.pressed_key == Some(key) {
            state = state.press();
        }
        if self.focused_key == Some(key) {
            state = state.focus();
        }
        state
    }

    /// True when the pointer is over the element keyed by `key`.
    #[must_use]
    pub fn is_hovered(&self, key: NodeKey) -> bool {
        self.state_of_key(key).is_hovered()
    }

    /// True when the pointer pressed the element keyed by `key`.
    #[must_use]
    pub fn is_pressed(&self, key: NodeKey) -> bool {
        self.state_of_key(key).is_pressed()
    }

    /// True when the element keyed by `key` holds keyboard focus.
    #[must_use]
    pub fn is_focused(&self, key: NodeKey) -> bool {
        self.state_of_key(key).is_focused()
    }

    /// Nearest interactive node under `point`, preferring its stable key.
    #[must_use]
    pub fn hit_key(&self, point: Point) -> Option<(NodeKey, NodeId)> {
        hit_interactive_key(self.arena, point)
    }

    /// Nearest labelled node under `point`, preferring an interactive ancestor.
    #[must_use]
    pub fn hit_label(&self, point: Point) -> Option<(String, NodeId)> {
        hit_label(self.arena, point)
    }
}
