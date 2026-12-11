//! Desktop data and layout widgets: resizable `SplitPane` and sortable `Table`.

use zelo_core::{
    AlignItems, FlexDirection, FontWeight, Overflow, Point, Rect, SemanticRole, TextAlign,
};

use crate::{El, InteractionState, ScrollState, Theme, divider, scroll_view_stateful};

/// Thickness of a draggable split-pane divider handle in logical pixels.
pub(super) const HANDLE_THICKNESS: f32 = 6.0;
/// Height of a table header row.
pub(super) const TABLE_HEADER_HEIGHT: f32 = 32.0;
/// Height of a table body row.
pub(super) const TABLE_ROW_HEIGHT: f32 = 28.0;

/// Split axis of a [`split_pane`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SplitOrientation {
    /// Left and right panes separated by a vertical divider.
    #[default]
    Horizontal,
    /// Top and bottom panes separated by a horizontal divider.
    Vertical,
}

/// Interactive split ratio and drag state for [`split_pane`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitState {
    ratio: f32,
    min_ratio: f32,
    max_ratio: f32,
    dragging: bool,
}

impl Default for SplitState {
    fn default() -> Self {
        Self::new(0.5)
    }
}

impl SplitState {
    #[must_use]
    pub fn new(ratio: f32) -> Self {
        Self {
            ratio: ratio.clamp(0.15, 0.85),
            min_ratio: 0.15,
            max_ratio: 0.85,
            dragging: false,
        }
    }

    #[must_use]
    pub fn with_bounds(mut self, min_ratio: f32, max_ratio: f32) -> Self {
        let min = min_ratio.clamp(0.05, 0.9);
        let max = max_ratio.clamp(min, 0.95);
        self.min_ratio = min;
        self.max_ratio = max;
        self.ratio = self.ratio.clamp(min, max);
        self
    }

    #[must_use]
    pub const fn ratio(&self) -> f32 {
        self.ratio
    }

    #[must_use]
    pub const fn is_dragging(&self) -> bool {
        self.dragging
    }

    pub fn set_ratio(&mut self, ratio: f32) -> bool {
        if !ratio.is_finite() {
            return false;
        }
        let next = ratio.clamp(self.min_ratio, self.max_ratio);
        if (next - self.ratio).abs() <= f32::EPSILON {
            return false;
        }
        self.ratio = next;
        true
    }

    /// Starts dragging when the pointer presses the split handle.
    pub fn pointer_down(&mut self) {
        self.dragging = true;
    }

    /// Updates the split ratio from `point` inside the split container's `bounds`.
    pub fn pointer_move(
        &mut self,
        orientation: SplitOrientation,
        bounds: Rect,
        point: Point,
    ) -> bool {
        if !self.dragging || bounds.is_empty() {
            return false;
        }
        let ratio = match orientation {
            SplitOrientation::Horizontal => (point.x - bounds.x) / bounds.width.max(1.0),
            SplitOrientation::Vertical => (point.y - bounds.y) / bounds.height.max(1.0),
        };
        self.set_ratio(ratio)
    }

    pub fn pointer_up(&mut self) -> bool {
        let was = self.dragging;
        self.dragging = false;
        was
    }
}

/// Resizable two-pane container with a draggable divider handle.
///
/// `label` names the handle for assistive technology and for the app's
/// `state_of(..)`, so nested splits keep distinct handles.
#[must_use]
pub fn split_pane(
    theme: &Theme,
    orientation: SplitOrientation,
    label: &str,
    state: &SplitState,
    first: El,
    second: El,
    handle_state: InteractionState,
) -> El {
    let ratio = state.ratio();
    let active = state.is_dragging() || handle_state.is_pressed();
    let handle_color = if active {
        theme.accent
    } else if handle_state.is_focused() {
        theme.focus_ring
    } else if handle_state.is_hovered() {
        theme.border_strong
    } else {
        theme.border
    };

    let pane_a = crate::col()
        .flex_grow(ratio)
        .flex_basis(0.0)
        .min_w(0.0)
        .min_h(0.0)
        .overflow(Overflow::Hidden)
        .child(first);
    let pane_b = crate::col()
        .flex_grow((1.0 - ratio).max(0.01))
        .flex_basis(0.0)
        .min_w(0.0)
        .min_h(0.0)
        .overflow(Overflow::Hidden)
        .child(second);

    let handle = match orientation {
        SplitOrientation::Horizontal => El::new()
            .role(SemanticRole::Slider)
            .focusable(true)
            .label(label)
            .numeric(f64::from(ratio), 0.0, 1.0)
            .w(HANDLE_THICKNESS)
            .flex_shrink(0.0)
            .bg(handle_color),
        SplitOrientation::Vertical => El::new()
            .role(SemanticRole::Slider)
            .focusable(true)
            .label(label)
            .numeric(f64::from(ratio), 0.0, 1.0)
            .h(HANDLE_THICKNESS)
            .flex_shrink(0.0)
            .bg(handle_color),
    };

    let direction = match orientation {
        SplitOrientation::Horizontal => FlexDirection::Row,
        SplitOrientation::Vertical => FlexDirection::Column,
    };

    El::new()
        .direction(direction)
        .align(AlignItems::Stretch)
        .overflow(Overflow::Hidden)
        .children([pane_a, handle, pane_b])
}

/// Sort direction for a [`TableColumn`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortOrder {
    Ascending,
    Descending,
}

/// Column definition for [`table`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TableColumn<'a> {
    pub title: &'a str,
    pub width: f32,
    pub align: TextAlign,
    pub sortable: bool,
}

impl<'a> TableColumn<'a> {
    #[must_use]
    pub const fn new(title: &'a str, width: f32) -> Self {
        Self {
            title,
            width,
            align: TextAlign::Start,
            sortable: false,
        }
    }

    #[must_use]
    pub const fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    #[must_use]
    pub const fn sortable(mut self) -> Self {
        self.sortable = true;
        self
    }
}

/// Selection, active sort column, and scroll position for [`table`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TableState {
    pub selected: Option<usize>,
    pub sort: Option<(usize, SortOrder)>,
    pub scroll: ScrollState,
}

impl TableState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Toggles sorting on `column`: None -> Ascending -> Descending -> Ascending.
    pub fn toggle_sort(&mut self, column: usize) {
        self.sort = match self.sort {
            Some((col, SortOrder::Ascending)) if col == column => {
                Some((column, SortOrder::Descending))
            }
            _ => Some((column, SortOrder::Ascending)),
        };
    }

    pub fn select(&mut self, row: Option<usize>) {
        self.selected = row;
    }

    pub fn select_next(&mut self, row_count: usize) -> bool {
        if row_count == 0 {
            return false;
        }
        let next = self
            .selected
            .map_or(0, |index| (index + 1).min(row_count.saturating_sub(1)));
        let changed = self.selected != Some(next);
        self.selected = Some(next);
        changed
    }

    pub fn select_prev(&mut self, row_count: usize) -> bool {
        if row_count == 0 {
            return false;
        }
        let prev = self.selected.map_or(0, |index| index.saturating_sub(1));
        let changed = self.selected != Some(prev);
        self.selected = Some(prev);
        changed
    }
}

/// Scrollable, sortable multi-column data table built on [`Theme`] tokens.
#[must_use]
pub fn table(
    theme: &Theme,
    columns: &[TableColumn<'_>],
    rows: &[Vec<String>],
    state: &mut TableState,
    body_height: f32,
    row_state: impl Fn(usize) -> InteractionState,
) -> El {
    let header_cells: Vec<El> = columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            let indicator = match state.sort {
                Some((col, SortOrder::Ascending)) if col == index => " ▲",
                Some((col, SortOrder::Descending)) if col == index => " ▼",
                _ => "",
            };
            let title = format!("{}{indicator}", column.title);
            let mut cell = crate::text(title)
                .w(column.width)
                .h(TABLE_HEADER_HEIGHT)
                .px(theme.space_sm, 0.0)
                .font_size(theme.font_xs)
                .font_weight(FontWeight::SemiBold)
                .fg(theme.text_secondary)
                .text_align(column.align)
                .center_vertical(true)
                .text_wrap(false);
            if column.sortable {
                cell = cell
                    .role(SemanticRole::Button)
                    .focusable(true)
                    .label(column.title);
                // The painted arrow is visual-only; announce the active
                // sort on the header itself (Phase 7a contract gap).
                cell = match state.sort {
                    Some((col, SortOrder::Ascending)) if col == index => {
                        cell.description("Sorted ascending")
                    }
                    Some((col, SortOrder::Descending)) if col == index => {
                        cell.description("Sorted descending")
                    }
                    _ => cell,
                };
            } else {
                cell = cell.role(SemanticRole::ColumnHeader);
            }
            cell
        })
        .collect();

    let header = crate::row()
        .h(TABLE_HEADER_HEIGHT)
        .align(AlignItems::Center)
        .bg(theme.surface)
        .children(header_cells);

    let content_height = rows.len() as f32 * TABLE_ROW_HEIGHT;
    state.scroll.set_viewport_height(body_height);
    state.scroll.set_content_height(content_height);

    let row_els: Vec<El> = rows
        .iter()
        .enumerate()
        .map(|(row_index, cells)| {
            let selected = state.selected == Some(row_index);
            let interaction = row_state(row_index);
            let bg = if selected {
                theme.accent_subtle
            } else if interaction.is_pressed() {
                theme.surface_active
            } else if interaction.is_hovered() {
                theme.surface_hover
            } else if row_index % 2 == 0 {
                theme.surface
            } else {
                theme.input_bg
            };
            let cell_els: Vec<El> = columns
                .iter()
                .enumerate()
                .map(|(col_index, column)| {
                    let value = cells.get(col_index).map_or("", String::as_str);
                    crate::text(value)
                        .role(SemanticRole::Cell)
                        .w(column.width)
                        .h(TABLE_ROW_HEIGHT)
                        .px(theme.space_sm, 0.0)
                        .font_size(theme.font_sm)
                        .fg(theme.text)
                        .text_align(column.align)
                        .center_vertical(true)
                        .text_wrap(false)
                })
                .collect();

            let mut row_el = crate::row()
                .role(SemanticRole::TableRow)
                .focusable(true)
                .checked(selected)
                .label(
                    cells
                        .first()
                        .filter(|first| !first.is_empty())
                        .cloned()
                        .unwrap_or_else(|| format!("Table row {row_index}")),
                )
                .h(TABLE_ROW_HEIGHT)
                .align(AlignItems::Center)
                .bg(bg)
                .children(cell_els);
            if interaction.is_focused() {
                row_el = row_el.border(theme.border_thick, theme.focus_ring);
            }
            row_el
        })
        .collect();

    let body = scroll_view_stateful(
        theme,
        body_height,
        &state.scroll,
        crate::col().gap(0.0).children(row_els),
    );

    crate::col()
        .role(SemanticRole::Table)
        .gap(0.0)
        .bg(theme.surface)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .overflow(Overflow::Hidden)
        .children([header, divider(theme), body])
}

/// Interactive right-edge scrollbar track + thumb that highlights on hover/drag
/// and pairs with [`ScrollState::pointer_down`] / [`ScrollState::pointer_move`].
#[must_use]
pub fn scrollbar_interactive(
    theme: &Theme,
    height: f32,
    state: &ScrollState,
    interaction: InteractionState,
    label: &str,
) -> El {
    let track_rect = Rect::new(0.0, 0.0, 12.0, height);
    let metrics = state.thumb_metrics(track_rect);
    let active = state.is_dragging() || interaction.is_pressed();
    let thumb_color = if active {
        theme.accent
    } else if interaction.is_hovered() {
        theme.text_muted
    } else {
        theme.border_strong
    };
    let thumb_width = if active || interaction.is_hovered() {
        6.0
    } else {
        4.0
    };
    let top = (metrics.thumb_top - metrics.track_top).max(0.0);

    crate::col()
        .role(SemanticRole::Slider)
        .label(label)
        .numeric(f64::from(state.progress()), 0.0, 1.0)
        .w(12.0)
        .h(height)
        .align(AlignItems::End)
        .p(4.0)
        .children([
            El::new().w(theme.border_hairline).h(top),
            El::new()
                .w(thumb_width)
                .h(metrics.thumb_height)
                .bg(thumb_color)
                .radius(theme.radius_full),
        ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use zelo_core::{Arena, FramePhase, Size, compute_layout};

    #[test]
    fn split_state_drags_clamps_and_lays_out_both_panes() -> Result<(), zelo_core::PhaseError> {
        let mut split = SplitState::new(0.4).with_bounds(0.2, 0.8);
        let bounds = Rect::new(0.0, 0.0, 500.0, 300.0);
        split.pointer_down();
        assert!(split.pointer_move(
            SplitOrientation::Horizontal,
            bounds,
            Point::new(350.0, 100.0)
        ));
        assert!((split.ratio() - 0.7).abs() < 0.001);
        // Clamping past max_ratio holds at 0.8.
        assert!(split.pointer_move(
            SplitOrientation::Horizontal,
            bounds,
            Point::new(490.0, 100.0)
        ));
        assert!((split.ratio() - 0.8).abs() < 0.001);
        assert!(split.pointer_up());

        let theme = Theme::dark();
        let mut arena = Arena::new();
        let root = split_pane(
            &theme,
            SplitOrientation::Horizontal,
            "Split handle",
            &split,
            crate::text("Left"),
            crate::text("Right"),
            InteractionState::IDLE,
        )
        .w(500.0)
        .h(300.0)
        .mount(&mut arena)?;
        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(500.0, 300.0))?;
        let children = arena
            .get(root)
            .map(|n| n.children.clone())
            .unwrap_or_default();
        assert_eq!(children.len(), 3);
        let left_w = arena.get(children[0]).map_or(0.0, |n| n.bounds.width);
        let right_w = arena.get(children[2]).map_or(0.0, |n| n.bounds.width);
        assert!(
            left_w > right_w * 3.0,
            "0.8 split allocates ~4x to left pane"
        );
        Ok(())
    }

    #[test]
    fn table_state_toggles_sort_navigates_selection_and_mounts() -> Result<(), zelo_core::PhaseError>
    {
        let mut state = TableState::new();
        state.toggle_sort(1);
        assert_eq!(state.sort, Some((1, SortOrder::Ascending)));
        state.toggle_sort(1);
        assert_eq!(state.sort, Some((1, SortOrder::Descending)));
        assert!(state.select_next(3));
        assert_eq!(state.selected, Some(0));
        assert!(state.select_next(3));
        assert_eq!(state.selected, Some(1));
        assert!(state.select_prev(3));
        assert_eq!(state.selected, Some(0));

        let theme = Theme::dark();
        let columns = [
            TableColumn::new("Name", 160.0).sortable(),
            TableColumn::new("Size", 80.0).align(TextAlign::End),
        ];
        let rows = vec![
            vec!["alpha.rs".to_owned(), "12 KB".to_owned()],
            vec!["beta.rs".to_owned(), "4 KB".to_owned()],
        ];
        let mut arena = Arena::new();
        let root = table(&theme, &columns, &rows, &mut state, 120.0, |_| {
            InteractionState::IDLE
        })
        .w(260.0)
        .mount(&mut arena)?;
        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(260.0, 200.0))?;
        assert!(arena.get(root).is_some_and(|n| n.bounds.height > 120.0));
        Ok(())
    }
}
