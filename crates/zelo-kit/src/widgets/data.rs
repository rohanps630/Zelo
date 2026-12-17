//! Desktop data and layout widgets: resizable `SplitPane` and sortable `Table`.

use zelo_core::{AlignItems, Color, FontWeight, Overflow, Rect, SemanticRole, TextAlign};

use super::containers::scroll_view_stateful_padded;
use crate::{El, InteractionState, ScrollState, Theme, divider};

pub(crate) use super::panes::split_pane_core;
pub use super::panes::{SplitOrientation, SplitState, split_pane};

/// Applies a column's width policy to a header or body cell: flex columns
/// grow into spare width with `width` as their minimum.
fn column_width(cell: El, column: &TableColumn<'_>) -> El {
    if column.flex {
        cell.flex_grow(1.0).min_w(column.width)
    } else {
        cell.w(column.width)
    }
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
    /// Grow into spare width on wide windows, with `width` as the floor.
    pub flex: bool,
}

impl<'a> TableColumn<'a> {
    #[must_use]
    pub const fn new(title: &'a str, width: f32) -> Self {
        Self {
            title,
            width,
            align: TextAlign::Start,
            sortable: false,
            flex: false,
        }
    }

    /// Let this column absorb spare width instead of leaving a dead gutter.
    #[must_use]
    pub const fn flex(mut self) -> Self {
        self.flex = true;
        self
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
pub(crate) enum TablePaint<'a> {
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
            let mut cell = column_width(crate::text(title), column)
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
                    // Uniform surface rows: separation comes from a 1px
                    // bottom hairline, not alternating input-well striping.
                    let bg = if selected {
                        theme.accent_subtle
                    } else if interaction.is_pressed() {
                        theme.surface_active
                    } else if interaction.is_hovered() {
                        theme.surface_hover
                    } else {
                        theme.surface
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
                        (
                            theme.surface,
                            theme.surface_hover,
                            theme.surface_active,
                            false,
                        )
                    }
                }
            };
            let cell_els: Vec<El> = columns
                .iter()
                .enumerate()
                .map(|(col_index, column)| {
                    let value = cells.get(col_index).map_or("", String::as_str);
                    column_width(crate::text(value), column)
                        .role(SemanticRole::Cell)
                        .h(theme.row_h)
                        .px(theme.space_sm, 0.0)
                        .font_size(theme.font_sm)
                        .fg(theme.text)
                        .text_align(column.align)
                        .tabular_nums(column.align == TextAlign::End)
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
                .border_bottom(theme.border_hairline, theme.border)
                .children(cell_els);
            let focus_fill = if selected {
                theme.accent_subtle
            } else {
                theme.surface_hover
            };
            match &mode {
                TablePaint::Baked(_) if focused => {
                    row_el = row_el
                        .focus_bg(focus_fill)
                        .border(theme.border_hairline, theme.focus_ring);
                }
                TablePaint::Baked(_) => {}
                TablePaint::Auto => {
                    row_el = row_el
                        .hover_bg(hover_bg)
                        .active_bg(active_bg)
                        .focus_bg(focus_fill)
                        .focus_border_width(theme.border_hairline)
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
    // Translucent at rest (a solid bar glares on dark surfaces);
    // hover strengthens, drag goes full accent.
    let rest = {
        let c = theme.border_strong;
        Color::rgba(c.r, c.g, c.b, 110)
    };
    let hovered = {
        let c = theme.text_muted;
        Color::rgba(c.r, c.g, c.b, 205)
    };
    let (thumb_color, thumb_width) = match mode.baked() {
        Some(interaction) => {
            let active = state.is_dragging() || interaction.is_pressed();
            let color = if active {
                theme.accent
            } else if interaction.is_hovered() {
                hovered
            } else {
                rest
            };
            let width = if active || interaction.is_hovered() {
                6.0
            } else {
                4.0
            };
            (color, width)
        }
        None => {
            let color = if state.is_dragging() {
                theme.accent
            } else {
                rest
            };
            (color, 4.0)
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
        None => thumb.hover_bg(hovered).active_bg(theme.accent),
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
