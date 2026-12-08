//! Proportional scroll state shared by stateful scroll views and draggable scrollbars.
//!
//! The app owns one [`ScrollState`] per scrolled region and feeds it wheel deltas
//! or scrollbar thumb drags, so a clipped container scrolls smoothly by wheel,
//! track click, or thumb drag.

use zelo_core::{Point, Rect};

/// Minimum rendered thumb length in logical pixels so long ranges stay grabbable.
const MIN_THUMB_HEIGHT: f32 = 20.0;
/// Padding inside the scrollbar track at the top and bottom edges.
const TRACK_INSET: f32 = 4.0;

/// Geometry of a scrollbar thumb inside its track, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollThumbMetrics {
    pub track_top: f32,
    pub track_height: f32,
    pub thumb_top: f32,
    pub thumb_height: f32,
}

impl ScrollThumbMetrics {
    /// True when `y` falls on the draggable thumb.
    #[must_use]
    pub fn contains_y(&self, y: f32) -> bool {
        y >= self.thumb_top && y <= self.thumb_top + self.thumb_height
    }
}

/// Scroll position and thumb-drag state of a clipped viewport riding over taller content.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScrollState {
    offset: f32,
    content_height: f32,
    viewport_height: f32,
    dragging: bool,
    drag_anchor_y: f32,
    drag_anchor_offset: f32,
}

impl ScrollState {
    /// Empty scroll state for content of `content_height` logical pixels.
    #[must_use]
    pub fn new(content_height: f32) -> Self {
        let mut state = Self {
            offset: 0.0,
            content_height: 0.0,
            viewport_height: 0.0,
            dragging: false,
            drag_anchor_y: 0.0,
            drag_anchor_offset: 0.0,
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

    #[must_use]
    pub const fn is_dragging(&self) -> bool {
        self.dragging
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

    /// Computes thumb size and vertical placement inside `track_bounds`.
    #[must_use]
    pub fn thumb_metrics(&self, track_bounds: Rect) -> ScrollThumbMetrics {
        let track_top = track_bounds.y + TRACK_INSET;
        let track_height = (track_bounds.height - TRACK_INSET * 2.0).max(1.0);
        let visible = if self.content_height > 0.0 {
            (self.viewport_height / self.content_height).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let thumb_height =
            (track_height * visible).clamp(MIN_THUMB_HEIGHT.min(track_height), track_height);
        let travel = (track_height - thumb_height).max(0.0);
        let thumb_top = track_top + travel * self.progress();
        ScrollThumbMetrics {
            track_top,
            track_height,
            thumb_top,
            thumb_height,
        }
    }

    /// Begins a scrollbar drag on `point` inside `track_bounds`.
    ///
    /// Pressing on the thumb grabs it in place; pressing elsewhere on the track
    /// centers the thumb under the pointer and starts dragging from there.
    pub fn pointer_down(&mut self, track_bounds: Rect, point: Point) -> bool {
        if !self.is_scrollable() || !track_bounds.contains(point) {
            return false;
        }
        let metrics = self.thumb_metrics(track_bounds);
        let mut moved = false;
        if !metrics.contains_y(point.y) {
            let travel = (metrics.track_height - metrics.thumb_height).max(1.0);
            let target_top =
                (point.y - metrics.thumb_height * 0.5 - metrics.track_top).clamp(0.0, travel);
            moved = self.scroll_to((target_top / travel) * self.max_scroll());
        }
        self.dragging = true;
        self.drag_anchor_y = point.y;
        self.drag_anchor_offset = self.offset;
        moved || self.dragging
    }

    /// Updates the scroll offset while dragging the scrollbar thumb.
    pub fn pointer_move(&mut self, track_bounds: Rect, point: Point) -> bool {
        if !self.dragging || !self.is_scrollable() {
            return false;
        }
        let metrics = self.thumb_metrics(track_bounds);
        let travel = (metrics.track_height - metrics.thumb_height).max(1.0);
        let delta_y = point.y - self.drag_anchor_y;
        let delta_offset = (delta_y / travel) * self.max_scroll();
        self.scroll_to(self.drag_anchor_offset + delta_offset)
    }

    /// Ends an active scrollbar thumb drag.
    pub fn pointer_up(&mut self) -> bool {
        let was = self.dragging;
        self.dragging = false;
        was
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

    /// Scrolls just enough to make the band `[top, bottom)` fully visible.
    ///
    /// Returns `true` when the offset changed. A band already inside the
    /// viewport is left alone, so repeated Tab presses do not jitter scrolling.
    pub fn scroll_into_view(&mut self, top: f32, bottom: f32) -> bool {
        if !bottom.is_finite() || !top.is_finite() || bottom <= top {
            return false;
        }
        let viewport_bottom = self.offset + self.viewport_height;
        let target = if top < self.offset {
            top
        } else if bottom > viewport_bottom {
            bottom - self.viewport_height
        } else {
            return false;
        };
        self.scroll_to(target)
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
        assert!(!state.scroll_by(0.0));
        assert!(!state.scroll_to(f32::NAN));
        assert_eq!(state.offset(), 120.0);

        assert!(state.scroll_by(10_000.0));
        assert_eq!(state.offset(), state.max_scroll());
        assert_eq!(state.progress(), 1.0);

        assert!(state.scroll_by(-10_000.0));
        assert_eq!(state.offset(), 0.0);
        assert!(state.scroll_to_end());
        assert!(state.scroll_to_start());
        assert!(!state.scroll_to_start());
    }

    #[test]
    fn short_content_never_scrolls_and_grows_keep_the_offset_legal() {
        let mut state = ScrollState::new(120.0).with_viewport(300.0);
        assert!(!state.is_scrollable());
        assert!(!state.scroll_by(80.0));

        state.set_content_height(900.0);
        assert_eq!(state.max_scroll(), 600.0);
        state.scroll_to(550.0);
        state.set_viewport_height(500.0);
        assert_eq!(state.offset(), 400.0);
        state.set_content_height(f32::INFINITY);
        assert_eq!(state.content_height(), 900.0);
    }

    #[test]
    fn scroll_into_view_moves_only_when_a_band_is_outside() {
        let mut state = ScrollState::new(1000.0).with_viewport(200.0);

        // A fully visible band is left where it is.
        assert!(!state.scroll_into_view(50.0, 150.0));
        assert_eq!(state.offset(), 0.0);

        // A band below the fold scrolls by the minimum amount.
        assert!(state.scroll_into_view(240.0, 280.0));
        assert_eq!(state.offset(), 80.0);
        assert!(!state.scroll_into_view(100.0, 200.0));

        // A band above the current viewport scrolls back up.
        assert!(state.scroll_into_view(10.0, 40.0));
        assert_eq!(state.offset(), 10.0);
        assert!(!state.scroll_into_view(10.0, 40.0));
    }

    #[test]
    fn dragging_the_thumb_and_clicking_the_track_update_offset() {
        let mut state = ScrollState::new(1000.0).with_viewport(200.0);
        let track = Rect::new(280.0, 0.0, 12.0, 200.0);
        let metrics = state.thumb_metrics(track);
        assert!(metrics.thumb_height >= MIN_THUMB_HEIGHT);

        // Grab thumb near top and drag halfway down the travel.
        let grab = Point::new(286.0, metrics.thumb_top + 4.0);
        assert!(state.pointer_down(track, grab));
        assert!(state.is_dragging());
        let travel = metrics.track_height - metrics.thumb_height;
        assert!(state.pointer_move(track, Point::new(286.0, grab.y + travel * 0.5)));
        assert!((state.offset() - 400.0).abs() < 2.0);
        assert!(state.pointer_up());
        assert!(!state.is_dragging());

        // Clicking near the bottom of the track jumps to the end.
        assert!(state.pointer_down(track, Point::new(286.0, 195.0)));
        assert_eq!(state.offset(), state.max_scroll());
    }
}
