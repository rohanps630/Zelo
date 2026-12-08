//! Proportional scroll state shared by stateful scroll views and scrollbars.
//!
//! The app owns one [`ScrollState`] per scrolled region and feeds it wheel or
//! trackpad deltas, so a plain `col()` inside a card scrolls out of the box
//! instead of clipping its content and losing the overflow forever.

/// Scroll position of a clipped viewport riding over taller content.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScrollState {
    offset: f32,
    content_height: f32,
    viewport_height: f32,
}

impl ScrollState {
    /// Empty scroll state for content of `content_height` logical pixels.
    #[must_use]
    pub fn new(content_height: f32) -> Self {
        let mut state = Self {
            offset: 0.0,
            content_height: 0.0,
            viewport_height: 0.0,
        };
        state.set_content_height(content_height);
        state
    }

    /// The same state, already clipped to a viewport of `height` pixels.
    #[must_use]
    pub fn with_viewport(mut self, height: f32) -> Self {
        self.set_viewport_height(height);
        self
    }

    #[must_use]
    pub const fn offset(&self) -> f32 {
        self.offset
    }

    #[must_use]
    pub const fn content_height(&self) -> f32 {
        self.content_height
    }

    #[must_use]
    pub const fn viewport_height(&self) -> f32 {
        self.viewport_height
    }

    /// Largest legal offset: `0` when the content already fits the viewport.
    #[must_use]
    pub fn max_scroll(&self) -> f32 {
        (self.content_height - self.viewport_height).max(0.0)
    }

    #[must_use]
    pub fn is_scrollable(&self) -> bool {
        self.max_scroll() > 0.0
    }

    /// Position of the viewport inside the scroll range, in `0..=1`.
    #[must_use]
    pub fn progress(&self) -> f32 {
        let max = self.max_scroll();
        if max <= 0.0 {
            0.0
        } else {
            (self.offset / max).clamp(0.0, 1.0)
        }
    }

    /// Updates the content height (call when rows change) and re-clamps the offset.
    pub fn set_content_height(&mut self, height: f32) {
        if height.is_finite() {
            self.content_height = height.max(0.0);
        }
        self.clamp();
    }

    /// Updates the viewport height (call on resize) and re-clamps the offset.
    pub fn set_viewport_height(&mut self, height: f32) {
        if height.is_finite() {
            self.viewport_height = height.max(0.0);
        }
        self.clamp();
    }

    /// Advances the offset by `delta` pixels, returning `true` when it moved.
    pub fn scroll_by(&mut self, delta: f32) -> bool {
        if !delta.is_finite() {
            return false;
        }
        self.scroll_to(self.offset + delta)
    }

    /// Jumps to `offset`, clamped to the content; returns `true` when it moved.
    pub fn scroll_to(&mut self, offset: f32) -> bool {
        if !offset.is_finite() {
            return false;
        }
        let before = self.offset;
        self.offset = offset;
        self.clamp();
        self.offset != before
    }

    /// Pins the top of the content to the top of the viewport.
    pub fn scroll_to_start(&mut self) -> bool {
        self.scroll_to(0.0)
    }

    /// Pins the bottom of the content to the bottom of the viewport.
    pub fn scroll_to_end(&mut self) -> bool {
        self.scroll_to(self.max_scroll())
    }

    /// Clamps the offset into `0..=max_scroll()` (non-finite values return to `0`).
    pub fn clamp(&mut self) {
        if !self.offset.is_finite() {
            self.offset = 0.0;
        }
        self.offset = self.offset.clamp(0.0, self.max_scroll());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_clamps_and_reports_movement() {
        let mut state = ScrollState::new(1000.0).with_viewport(300.0);
        assert_eq!(state.max_scroll(), 700.0);
        assert_eq!(state.progress(), 0.0);

        assert!(state.scroll_by(120.0), "scrolling down moves the offset");
        assert_eq!(state.offset(), 120.0);
        assert!(
            !state.scroll_by(0.0),
            "an unchanged offset reports no movement"
        );
        assert!(!state.scroll_to(f32::NAN), "NaN offsets are ignored");
        assert_eq!(state.offset(), 120.0);

        assert!(state.scroll_by(10_000.0));
        assert_eq!(state.offset(), state.max_scroll(), "the bottom clamps");
        assert_eq!(state.progress(), 1.0);

        assert!(state.scroll_by(-10_000.0));
        assert_eq!(state.offset(), 0.0, "the top clamps");
        assert!(state.scroll_to_end());
        assert!(state.scroll_to_start());
        assert!(!state.scroll_to_start());
    }

    #[test]
    fn short_content_never_scrolls_and_grows_keep_the_offset_legal() {
        let mut state = ScrollState::new(120.0).with_viewport(300.0);
        assert_eq!(state.max_scroll(), 0.0);
        assert!(!state.is_scrollable());
        assert_eq!(state.progress(), 0.0);
        assert!(!state.scroll_by(80.0), "fitting content never scrolls");
        assert_eq!(state.offset(), 0.0);

        // Growing the content keeps a deep offset legal instead of past the end.
        state.scroll_by(0.0);
        state.set_content_height(900.0);
        assert_eq!(state.max_scroll(), 600.0);
        state.scroll_to(550.0);
        state.set_viewport_height(500.0);
        assert_eq!(state.max_scroll(), 400.0);
        assert_eq!(
            state.offset(),
            400.0,
            "a taller viewport re-clamps the offset"
        );

        // A non-finite content height never poisons the clamp maths.
        state.set_content_height(f32::INFINITY);
        assert_eq!(state.content_height(), 900.0);
    }
}
