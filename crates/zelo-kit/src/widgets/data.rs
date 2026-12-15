//! Desktop data and layout widgets: resizable `SplitPane` and sortable `Table`.

use zelo_core::{
    AlignItems, FlexDirection, FontWeight, Overflow, Point, Rect, SemanticRole, TextAlign,
};

use super::containers::scroll_view_stateful_padded;
use crate::{El, InteractionState, ScrollState, Theme, divider};

/// Hit thickness of a draggable split-pane handle in logical pixels
/// (Phase 4, C4): the painted divider is a 1px hairline
/// (`theme.border_hairline`) centred in this strip; the strip is the
/// slider's hit and focus target, so dragging and keyboard stepping
/// keep a generous target while the visual stays a hairline.
pub(super) const HANDLE_HIT_THICKNESS: f32 = 12.0;
// Table heights come from the shared metric scale (Phase 4, H11):
// `theme.header_h` for the header row, `theme.row_h` for body rows.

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
#[track_caller]
pub fn split_pane(
    theme: &Theme,
    orientation: SplitOrientation,
    label: &str,
    state: &SplitState,
    first: El,
    second: El,
    handle_state: InteractionState,
) -> El {
    split_pane_core(
        theme,
        orientation,
        label,
        state,
        first,
        second,
        super::PaintMode::Baked(handle_state),
    )
}

/// Shared split-pane body (ADR 0011).
#[track_caller]
pub(crate) fn split_pane_core(
    theme: &Theme,
    orientation: SplitOrientation,
    label: &str,
    state: &SplitState,
    first: El,
    second: El,
    mode: super::PaintMode,
) -> El {
    let ratio = state.ratio();
    // Phase 4 (C4): the visible divider is a 1px hairline in a strong
    // tone (the old `border` tone vanished at 1px); hover/focus/drag
    // deepen it. Focus also draws the inset ring on the hit strip —
    // an outer ring would be painted over by the following pane.
    let (line_color, hover_line, active_line, focus_line) = match mode.baked() {
        Some(handle_state) => {
            let active = state.is_dragging() || handle_state.is_pressed();
            let fill = if active {
                theme.accent
            } else if handle_state.is_focused() {
                theme.focus_ring
            } else if handle_state.is_hovered() {
                theme.text_secondary
            } else {
                theme.border_strong
            };
            (fill, fill, fill, fill)
        }
        None => {
            let rest = if state.is_dragging() {
                theme.accent
            } else {
                theme.border_strong
            };
            (rest, theme.text_secondary, theme.accent, theme.focus_ring)
        }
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
    let line = match orientation {
        SplitOrientation::Horizontal => El::new()
            .w(theme.border_hairline)
            .flex_grow(1.0)
            .flex_basis(0.0)
            .min_h(0.0)
            .bg(line_color)
            .hover_bg(hover_line)
            .active_bg(active_line)
            .focus_bg(focus_line)
            .pointer_events(false),
        SplitOrientation::Vertical => El::new()
            .h(theme.border_hairline)
            .flex_grow(1.0)
            .flex_basis(0.0)
            .min_w(0.0)
            .bg(line_color)
            .hover_bg(hover_line)
            .active_bg(active_line)
            .focus_bg(focus_line)
            .pointer_events(false),
    };
    let mut handle = match orientation {
        SplitOrientation::Horizontal => El::new()
            .role(SemanticRole::Slider)
            .focusable(true)
            .label(label)
            .numeric(f64::from(ratio), 0.0, 1.0)
            .w(HANDLE_HIT_THICKNESS)
            .flex_shrink(0.0)
            .align(AlignItems::Center)
            .child(line),
        SplitOrientation::Vertical => El::new()
            .role(SemanticRole::Slider)
            .focusable(true)
            .label(label)
            .numeric(f64::from(ratio), 0.0, 1.0)
            .direction(FlexDirection::Row)
            .h(HANDLE_HIT_THICKNESS)
            .flex_shrink(0.0)
            .align(AlignItems::Center)
            .child(line),
    };
    match mode.baked() {
        Some(state) if state.is_focused() => {
            handle = handle.border(theme.border_thick, theme.focus_ring);
        }
        Some(_) => {}
        None => {
            handle = handle
                .focus_border_width(theme.border_thick)
                .focus_border_color(theme.focus_ring);
        }
    }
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
/// The laid-out width is the column widths plus `theme.scroll_pad` on
/// each side (Phase 4, C5): header and body inset together.
#[must_use]
#[track_caller]
pub fn table(
    theme: &Theme,
    columns: &[TableColumn<'_>],
    rows: &[Vec<String>],
    state: &mut TableState,
    body_height: f32,
    row_state: impl Fn(usize) -> InteractionState,
) -> El {
    table_core(
        theme,
        columns,
        rows,
        state,
        body_height,
        TablePaint::Baked(&row_state),
    )
}

/// Per-row paint source for tables (ADR 0011).
pub(super) enum TablePaint<'a> {
    Baked(&'a dyn Fn(usize) -> InteractionState),
    Auto,
}

/// Shared table body (ADR 0011).
#[track_caller]
pub(crate) fn table_core(
    theme: &Theme,
    columns: &[TableColumn<'_>],
    rows: &[Vec<String>],
    state: &mut TableState,
    body_height: f32,
    mode: TablePaint<'_>,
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
                .h(theme.header_h)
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
        .h(theme.header_h)
        .align(AlignItems::Center)
        .bg(theme.surface)
        .children(header_cells);

    let content_height = rows.len() as f32 * theme.row_h;
    state.scroll.set_viewport_height(body_height);
    state.scroll.set_content_height(content_height);

    let row_els: Vec<El> = rows
        .iter()
        .enumerate()
        .map(|(row_index, cells)| {
            let selected = state.selected == Some(row_index);
            let (bg, hover_bg, active_bg, focused) = match &mode {
                TablePaint::Baked(resolve) => {
                    let interaction = resolve(row_index);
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
                    (bg, bg, bg, interaction.is_focused())
                }
                TablePaint::Auto => {
                    if selected {
                        (
                            theme.accent_subtle,
                            theme.accent_subtle,
                            theme.accent_subtle,
                            false,
                        )
                    } else {
                        let rest = if row_index % 2 == 0 {
                            theme.surface
                        } else {
                            theme.input_bg
                        };
                        (rest, theme.surface_hover, theme.surface_active, false)
                    }
                }
            };
            let cell_els: Vec<El> = columns
                .iter()
                .enumerate()
                .map(|(col_index, column)| {
                    let value = cells.get(col_index).map_or("", String::as_str);
                    crate::text(value)
                        .role(SemanticRole::Cell)
                        .w(column.width)
                        .h(theme.row_h)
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
                .h(theme.row_h)
                .align(AlignItems::Center)
                .bg(bg)
                .children(cell_els);
            match &mode {
                TablePaint::Baked(_) if focused => {
                    row_el = row_el.border(theme.border_thick, theme.focus_ring);
                }
                TablePaint::Baked(_) => {}
                TablePaint::Auto => {
                    row_el = row_el
                        .hover_bg(hover_bg)
                        .active_bg(active_bg)
                        .focus_border_width(theme.border_thick)
                        .focus_border_color(theme.focus_ring);
                }
            }
            row_el
        })
        .collect();

    // The table container pads header and body by `scroll_pad` itself
    // (Phase 4, C5), so the body scroll view takes no inset of its own
    // and the columns stay aligned with the header.
    let body = scroll_view_stateful_padded(
        theme,
        body_height,
        &state.scroll,
        crate::col().gap(0.0).children(row_els),
        0.0,
    );

    crate::col()
        .role(SemanticRole::Table)
        .p(theme.scroll_pad)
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
#[track_caller]
pub fn scrollbar_interactive(
    theme: &Theme,
    height: f32,
    state: &ScrollState,
    interaction: InteractionState,
    label: &str,
) -> El {
    scrollbar_core(
        theme,
        height,
        state,
        label,
        super::PaintMode::Baked(interaction),
    )
}

/// Shared scrollbar body (ADR 0011).
#[track_caller]
pub(crate) fn scrollbar_core(
    theme: &Theme,
    height: f32,
    state: &ScrollState,
    label: &str,
    mode: super::PaintMode,
) -> El {
    let track_rect = Rect::new(0.0, 0.0, 12.0, height);
    let metrics = state.thumb_metrics(track_rect);
    let (thumb_color, thumb_width) = match mode.baked() {
        Some(interaction) => {
            let active = state.is_dragging() || interaction.is_pressed();
            let color = if active {
                theme.accent
            } else if interaction.is_hovered() {
                theme.text_muted
            } else {
                theme.border_strong
            };
            let width = if active || interaction.is_hovered() {
                6.0
            } else {
                4.0
            };
            (color, width)
        }
        None => {
            let rest = if state.is_dragging() {
                theme.accent
            } else {
                theme.border_strong
            };
            (rest, 4.0)
        }
    };
    let top = (metrics.thumb_top - metrics.track_top).max(0.0);
    let thumb = El::new()
        .w(thumb_width)
        .h(metrics.thumb_height)
        .bg(thumb_color)
        .radius(theme.radius_full);
    let thumb = match mode.baked() {
        Some(_) => thumb,
        None => thumb.hover_bg(theme.text_muted).active_bg(theme.accent),
    };
    crate::col()
        .role(SemanticRole::Slider)
        .label(label)
        .numeric(f64::from(state.progress()), 0.0, 1.0)
        .w(12.0)
        .h(height)
        .align(AlignItems::End)
        .p(4.0)
        .children([El::new().w(theme.border_hairline).h(top), thumb])
}

#[cfg(test)]
#[path = "data/tests.rs"]
mod tests;
