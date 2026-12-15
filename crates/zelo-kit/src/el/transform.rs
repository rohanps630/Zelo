//! Transform-only paint builders: offset and opacity move pixels, never layout.

use zelo_core::{Direction, FlexDirection, Point};

use crate::El;

impl El {
    /// Paint-only translation on top of the laid-out bounds.
    ///
    /// Changing the offset dirties `TRANSFORM` alone: no layout pass runs and
    /// no sibling moves, which is what makes drag/slide animations cheap.
    #[must_use]
    pub fn offset(mut self, offset: Point) -> Self {
        self.node.offset = offset;
        self
    }

    /// Paint-only opacity multiplier, clamped to `0.0..=1.0`.
    #[must_use]
    pub fn opacity(mut self, opacity: f32) -> Self {
        self.node.opacity = super::finite_or_zero(opacity).clamp(0.0, 1.0);
        self
    }
    #[must_use]
    pub fn direction(mut self, direction: FlexDirection) -> Self {
        self.node.layout.direction = direction;
        self
    }
    /// Sets text direction for flow mirroring (ADR 0008): `Rtl` reverses
    /// row/grid main-axis flow; padding stays physical.
    #[must_use]
    pub fn text_direction(mut self, direction: Direction) -> Self {
        self.node.layout.text_direction = direction;
        self
    }
}
