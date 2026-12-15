//! Viewport-only virtualized list that recycles `NodeId`s for 100k+ row data.

use std::ops::Range;

use zelo_core::{Arena, Edges, JustifyContent, NodeId, Overflow, PhaseError, SemanticRole, Size};

use crate::{El, ScrollState, Theme, scrollbar_interactive_auto};

/// Scroll state for a virtualized list of fixed-height rows.
///
/// Only the rows inside the viewport (plus overscan) are mounted, so a list of
/// 100,000 rows keeps the arena at a few dozen nodes and layout stays flat.
#[derive(Debug, Clone, PartialEq)]
pub struct VirtualList {
    item_count: usize,
    item_height: f32,
    viewport_height: f32,
    offset: f32,
    overscan: usize,
}

impl VirtualList {
    /// Creates a list of `item_count` rows with `item_height` logical pixels each.
    #[must_use]
    pub fn new(item_count: usize, item_height: f32) -> Self {
        Self {
            item_count,
            item_height: item_height.max(1.0),
            viewport_height: 0.0,
            offset: 0.0,
            overscan: 2,
        }
    }

    /// Number of rows rendered above and below the viewport to hide scroll seams.
    #[must_use]
    pub fn overscan(&self) -> usize {
        self.overscan
    }

    #[must_use]
    pub fn with_overscan(mut self, overscan: usize) -> Self {
        self.overscan = overscan;
        self
    }

    #[must_use]
    pub fn item_count(&self) -> usize {
        self.item_count
    }

    #[must_use]
    pub fn item_height(&self) -> f32 {
        self.item_height
    }

    /// Total logical height of every row.
    #[must_use]
    pub fn total_height(&self) -> f32 {
        self.item_height * self.item_count as f32
    }

    /// Largest legal scroll offset, clamped when the content is shorter than the viewport.
    #[must_use]
    pub fn max_scroll(&self) -> f32 {
        (self.total_height() - self.viewport_height).max(0.0)
    }

    /// True when the rows overflow the viewport (a scrollbar is owed).
    #[must_use]
    pub fn is_scrollable(&self) -> bool {
        self.max_scroll() > 0.0
    }

    /// Position of the viewport inside the scroll range, in `0..=1`
    /// (Phase 4, C6): the thumb fraction for `scrollbar_interactive_auto`.
    #[must_use]
    pub fn progress(&self) -> f32 {
        let max = self.max_scroll();
        if max <= 0.0 {
            0.0
        } else {
            (self.offset / max).clamp(0.0, 1.0)
        }
    }

    /// A [`ScrollState`] snapshot synced to this list (Phase 4, C6), for
    /// callers that mount the interactive scrollbar themselves (the
    /// catalog's list page does, keeping one state in step): drags and
    /// steps on the snapshot read back through `offset()` here. The
    /// snapshot is rebuilt per call — it owns no drag state between
    /// frames, so a caller driving a thumb drag keeps its own
    /// `ScrollState` and syncs offsets both ways (see the catalog).
    #[must_use]
    pub fn scroll_state(&self) -> ScrollState {
        let mut state = ScrollState::new(self.total_height()).with_viewport(self.viewport_height);
        let _ = state.scroll_to(self.offset);
        state
    }

    #[must_use]
    pub fn offset(&self) -> f32 {
        self.offset
    }

    #[must_use]
    pub fn viewport_height(&self) -> f32 {
        self.viewport_height
    }

    /// Updates the viewport height (call on resize) and re-clamps the offset.
    pub fn set_viewport_height(&mut self, height: f32) {
        self.viewport_height = height.max(0.0);
        self.clamp();
    }

    /// Updates the row count (call when data changes) and re-clamps the offset.
    pub fn set_item_count(&mut self, count: usize) {
        self.item_count = count;
        self.clamp();
    }

    /// Advances the offset by `delta` logical pixels, clamped to the content.
    pub fn scroll_by(&mut self, delta: f32) {
        if delta.is_finite() {
            self.offset += delta;
            self.clamp();
        }
    }

    /// Wheel/trackpad scrolling: positive line deltas move the content up.
    pub fn wheel(&mut self, lines: f32) {
        self.scroll_by(lines * self.item_height);
    }

    /// Scrolls by whole viewport pages.
    pub fn scroll_pages(&mut self, pages: f32) {
        self.scroll_by(pages * self.viewport_height);
    }

    /// Scrolls directly to an offset, clamped to the content; non-finite values are ignored.
    pub fn scroll_to_offset(&mut self, offset: f32) {
        if offset.is_finite() {
            self.offset = offset;
        }
        self.clamp();
    }

    /// Pins row `index` to the top of the viewport (anchor-pinned jump).
    pub fn scroll_to_index(&mut self, index: usize) {
        self.offset = self.item_height * index as f32;
        self.clamp();
    }

    /// Scrolls the minimum amount needed to make row `index` visible.
    ///
    /// Unlike [`VirtualList::scroll_to_index`], a row already on screen keeps
    /// the current offset, so keyboard traversal does not jump between rows.
    pub fn scroll_into_view(&mut self, index: usize) -> bool {
        if index >= self.item_count {
            return false;
        }
        let top = self.item_height * index as f32;
        let bottom = top + self.item_height;
        let viewport_bottom = self.offset + self.viewport_height;
        let target = if top < self.offset {
            top
        } else if bottom > viewport_bottom {
            bottom - self.viewport_height
        } else {
            return false;
        };
        let before = self.offset;
        self.scroll_to_offset(target);
        self.offset != before
    }

    fn clamp(&mut self) {
        self.offset = self.offset.clamp(0.0, self.max_scroll());
        if !self.offset.is_finite() {
            self.offset = 0.0;
        }
    }

    /// Range of row indices mounted this frame (viewport plus overscan).
    ///
    /// The last row is measured from the viewport's *bottom* edge, so a
    /// fractional offset still mounts the partially visible row instead of
    /// leaving one row of content unpainted at the bottom of the list.
    #[must_use]
    pub fn visible_range(&self) -> Range<usize> {
        if self.item_count == 0 || self.item_height <= 0.0 {
            return 0..0;
        }
        let first = (self.offset / self.item_height).floor().max(0.0) as usize;
        let bottom_edge = self.offset + self.viewport_height;
        let last = (bottom_edge / self.item_height).ceil().max(0.0) as usize;
        let start = first.saturating_sub(self.overscan);
        let end = last.saturating_add(self.overscan).min(self.item_count);
        start..end.max(start)
    }

    /// Number of rows mounted this frame.
    #[must_use]
    pub fn mounted_count(&self) -> usize {
        self.visible_range().len()
    }

    /// Logical offset of the first mounted row inside the scroll container.
    #[must_use]
    pub fn lead_offset(&self) -> f32 {
        self.visible_range().start as f32 * self.item_height - self.offset
    }

    /// Logical height of the spacer standing in for the rows below the mounted range.
    #[must_use]
    pub fn trailing_height(&self) -> f32 {
        let end = self.visible_range().end;
        (self.item_count - end) as f32 * self.item_height
    }

    /// Mounts a clipping scroll container holding only the mounted rows.
    ///
    /// The container is the scroll viewport; a lead spacer pins the first mounted
    /// row to its exact scroll position, and a trailing spacer preserves the full
    /// scrollable height so offsets stay stable while rows recycle.
    ///
    /// This bare mount owns no chrome: callers that want the scrollbar
    /// mount it themselves from [`Self::scroll_state`], or use
    /// [`Self::mount_into_themed`] (Phase 4, C6).
    #[track_caller]
    pub fn mount_into(
        &self,
        arena: &mut Arena,
        parent: NodeId,
        row: impl FnMut(usize) -> El,
    ) -> Result<usize, PhaseError> {
        self.mount_rows(arena, parent, None, row)
    }

    /// [`Self::mount_into`] plus the interactive scrollbar (Phase 4, C6):
    /// when the rows overflow, the existing `scrollbar_interactive_auto`
    /// thumb overlays the container's right edge, sized and positioned
    /// from a [`ScrollState`] snapshot synced to this list, labelled
    /// `scrollbar_label` (a `Slider` with the scroll progress as its
    /// value). Short and empty lists mount no bar. Dragging the thumb
    /// is the caller's event wiring: read `state_of(scrollbar_label)`,
    /// drive a kept `ScrollState`, and fold `offset()` back with
    /// [`Self::scroll_to_offset`].
    #[track_caller]
    pub fn mount_into_themed(
        &self,
        arena: &mut Arena,
        parent: NodeId,
        theme: &Theme,
        scrollbar_label: &str,
        row: impl FnMut(usize) -> El,
    ) -> Result<usize, PhaseError> {
        self.mount_rows(arena, parent, Some((theme, scrollbar_label)), row)
    }

    fn mount_rows(
        &self,
        arena: &mut Arena,
        parent: NodeId,
        scrollbar: Option<(&Theme, &str)>,
        mut row: impl FnMut(usize) -> El,
    ) -> Result<usize, PhaseError> {
        let range = self.visible_range();
        let container_height = self.viewport_height.max(self.item_height);
        let container = El::col()
            .role(SemanticRole::List)
            .h(container_height)
            .overflow(Overflow::Hidden)
            .p(0.0)
            .mount(arena)?;
        arena.append_child(parent, container)?;

        let lead = self.lead_offset();
        let rows_container = El::col().scroll_offset(lead).p(0.0).mount(arena)?;
        arena.append_child(container, rows_container)?;

        let mut mounted = 0usize;
        for index in range.clone() {
            // Rows are keyed by index (T29b): identity follows the data
            // row across scroll positions, never the mount slot. The
            // caller's row padding is honoured (no forced p(0)).
            let element = row(index)
                .key(index)
                .role(SemanticRole::ListItem)
                .h(self.item_height);
            let id = element.mount(arena)?;
            arena.append_child(rows_container, id)?;
            mounted += 1;
        }
        // Trailing spacer preserves the full scrollable height.
        let trailing = self.trailing_height();
        if trailing > 0.0 {
            let spacer = El::new().h(trailing).mount(arena)?;
            arena.append_child(rows_container, spacer)?;
        }
        if let Some((theme, label)) = scrollbar
            && self.is_scrollable()
        {
            // Overlay row pinned to the container's right edge; the bar
            // itself is the shared interactive scrollbar (a Slider).
            let bar =
                scrollbar_interactive_auto(theme, container_height, &self.scroll_state(), label);
            let bar_row = El::row()
                .overlay()
                .justify(JustifyContent::End)
                .child(bar)
                .mount(arena)?;
            arena.append_child(container, bar_row)?;
        }
        Ok(mounted)
    }

    /// Convenience: the padding used by built-in row layouts.
    #[must_use]
    pub const fn row_padding() -> Edges {
        Edges::xy(12.0, 8.0)
    }

    /// Convenience: default row height for text rows.
    #[must_use]
    pub const fn default_row_height() -> f32 {
        28.0
    }

    /// Viewport size helper for tests and headless sessions.
    #[must_use]
    pub const fn viewport_size(width: f32) -> Size {
        Size::new(width, 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_clamps_and_never_escapes_content() {
        let mut list = VirtualList::new(100_000, 24.0).with_overscan(0);
        list.set_viewport_height(600.0);
        assert_eq!(list.total_height(), 2_400_000.0);
        assert_eq!(list.max_scroll(), 2_399_400.0);

        list.scroll_by(-100.0);
        assert_eq!(list.offset(), 0.0, "scrolling above the top clamps");

        list.scroll_by(10_000_000.0);
        assert_eq!(list.offset(), list.max_scroll());

        list.scroll_to_offset(f32::NAN);
        assert_eq!(list.offset(), list.max_scroll(), "NaN offsets are ignored");
    }

    #[test]
    fn the_visible_range_starts_and_ends_on_the_exact_rows() {
        let mut list = VirtualList::new(1_000, 20.0).with_overscan(0);
        list.set_viewport_height(100.0);
        assert_eq!(
            list.visible_range(),
            0..5,
            "five whole rows fill the viewport"
        );

        // A fractional offset exposes a sixth, partially visible row at the bottom.
        list.scroll_to_offset(10.0);
        assert_eq!(
            list.visible_range(),
            0..6,
            "the partially visible bottom row is mounted"
        );

        list.scroll_to_offset(list.max_scroll());
        let range = list.visible_range();
        assert_eq!(range, 995..1_000, "the last row is never dropped");
        assert_eq!(list.trailing_height(), 0.0);
    }

    #[test]
    fn only_the_viewport_rows_are_mounted() {
        let mut list = VirtualList::new(100_000, 20.0).with_overscan(2);
        list.set_viewport_height(400.0);
        list.scroll_to_index(50_000);

        let range = list.visible_range();
        assert_eq!(range.start, 50_000 - 2);
        assert!(range.len() <= 2 + 20 + 2, "range={range:?}");
        assert!(list.mounted_count() <= 32);
        assert_eq!(list.lead_offset(), -40.0);
        assert!(list.trailing_height() > 0.0);
    }

    #[test]
    fn scroll_into_view_keeps_visible_rows_and_moves_hidden_ones() {
        let mut list = VirtualList::new(1_000, 30.0);
        list.set_viewport_height(300.0);

        // Rows 2..8 fit the 300px viewport; nothing should move.
        assert!(!list.scroll_into_view(4));
        assert_eq!(list.offset(), 0.0);

        // Row 20 starts at 600px, below the fold: scroll by one row height.
        assert!(list.scroll_into_view(20));
        assert_eq!(list.offset(), 330.0);
        assert!(!list.scroll_into_view(20));

        // A row above the viewport scrolls back up.
        assert!(list.scroll_into_view(2));
        assert_eq!(list.offset(), 60.0);
        assert!(!list.scroll_into_view(1_000));
    }

    #[test]
    fn scrolling_keeps_rows_anchored_to_the_offset() {
        let mut list = VirtualList::new(1_000, 30.0).with_overscan(1);
        list.set_viewport_height(300.0);

        list.scroll_by(75.0);
        let range = list.visible_range();
        // First visible row is row 2 (offset 75 = 2 rows + 15px), overscan adds one.
        assert_eq!(range.start, 1);
        assert_eq!(list.lead_offset(), 30.0 - 75.0);

        list.wheel(-1.0);
        assert_eq!(list.offset(), 45.0);
        list.scroll_pages(1.0);
        assert_eq!(list.offset(), 345.0);
    }
}
