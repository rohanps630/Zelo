//! Declarative (`*_auto`) variants of the widgets in `super::data` and
//! the tree module: hover/press/focus paint through interaction styles
//! resolved at emission. Palettes match the styled counterparts
//! exactly (parity tests in `tests/auto_variants.rs`).

use zelo_core::{AlignItems, Color, FlexDirection, FontWeight, IconKind, Overflow, SemanticRole};

use super::containers::scroll_view_stateful_padded;
use super::data::{HANDLE_HIT_THICKNESS, SplitOrientation, SplitState, TableColumn, TableState};
use super::tree::{DISCLOSURE_SIZE, TREE_DISCLOSURE_COL, TREE_INDENT, TreeNode, TreeState};
use crate::{El, ScrollState, Theme, divider};

/// State-free resizable two-pane container: the handle paints
/// hover/press/focus declaratively (dragging still reads app state, as
/// the ratio does). Matches [`super::data::split_pane`].
#[must_use]
#[track_caller]
pub fn split_pane_auto(
    theme: &Theme,
    orientation: SplitOrientation,
    label: &str,
    state: &SplitState,
    first: El,
    second: El,
) -> El {
    let ratio = state.ratio();
    // Phase 4 (C4): 1px line centred in the 12px hit strip; the line
    // carries the state colours declaratively, the strip carries the
    // inset focus border (an outer ring would be painted over by the
    // following pane).
    let rest = if state.is_dragging() {
        theme.accent
    } else {
        theme.border_strong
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
            .bg(rest)
            .hover_bg(theme.text_secondary)
            .active_bg(theme.accent)
            .focus_bg(theme.focus_ring)
            .pointer_events(false),
        SplitOrientation::Vertical => El::new()
            .h(theme.border_hairline)
            .flex_grow(1.0)
            .flex_basis(0.0)
            .min_w(0.0)
            .bg(rest)
            .hover_bg(theme.text_secondary)
            .active_bg(theme.accent)
            .focus_bg(theme.focus_ring)
            .pointer_events(false),
    };
    let mut handle = El::new()
        .role(SemanticRole::Slider)
        .focusable(true)
        .label(label)
        .numeric(f64::from(ratio), 0.0, 1.0)
        .flex_shrink(0.0)
        .align(AlignItems::Center)
        .focus_border_width(theme.border_thick)
        .focus_border_color(theme.focus_ring)
        .child(line);
    handle = match orientation {
        SplitOrientation::Horizontal => handle.w(HANDLE_HIT_THICKNESS),
        SplitOrientation::Vertical => handle.direction(FlexDirection::Row).h(HANDLE_HIT_THICKNESS),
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

/// State-free interactive scrollbar: the thumb paints hover/press
/// declaratively (dragging reads app state). The thumb keeps its
/// resting width — declarative styles cannot animate size, so hover
/// brightens without widening. Matches
/// [`super::data::scrollbar_interactive`]'s palette.
#[must_use]
#[track_caller]
pub fn scrollbar_interactive_auto(
    theme: &Theme,
    height: f32,
    state: &ScrollState,
    label: &str,
) -> El {
    let track = zelo_core::Rect::new(0.0, 0.0, 12.0, height);
    let metrics = state.thumb_metrics(track);
    let rest = if state.is_dragging() {
        theme.accent
    } else {
        theme.border_strong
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
                .w(4.0)
                .h(metrics.thumb_height)
                .bg(rest)
                .hover_bg(theme.text_muted)
                .active_bg(theme.accent)
                .radius(theme.radius_full),
        ])
}

/// State-free sortable table: body rows paint hover/press/focus
/// declaratively. Matches [`super::data::table`]'s palette exactly.
#[must_use]
#[track_caller]
pub fn table_auto(
    theme: &Theme,
    columns: &[TableColumn<'_>],
    rows: &[Vec<String>],
    state: &mut TableState,
    body_height: f32,
) -> El {
    let header_cells: Vec<El> = columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            let indicator = match state.sort {
                Some((col, super::data::SortOrder::Ascending)) if col == index => " ▲",
                Some((col, super::data::SortOrder::Descending)) if col == index => " ▼",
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
                    Some((col, super::data::SortOrder::Ascending)) if col == index => {
                        cell.description("Sorted ascending")
                    }
                    Some((col, super::data::SortOrder::Descending)) if col == index => {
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
            let (bg, hover_bg, active_bg) = if selected {
                (
                    theme.accent_subtle,
                    theme.accent_subtle,
                    theme.accent_subtle,
                )
            } else {
                let rest = if row_index % 2 == 0 {
                    theme.surface
                } else {
                    theme.input_bg
                };
                (rest, theme.surface_hover, theme.surface_active)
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

            crate::row()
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
                .hover_bg(hover_bg)
                .active_bg(active_bg)
                .focus_border_width(theme.border_thick)
                .focus_border_color(theme.focus_ring)
                .children(cell_els)
        })
        .collect();

    // Container pads header+body by `scroll_pad` (Phase 4, C5); the
    // body scroll view itself takes no inset (see `table`).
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

/// State-free indented tree: rows paint hover/press/focus
/// declaratively. `enabled` applies to every row (the styled
/// [`super::tree::tree`] resolves it per row through its closure).
#[must_use]
#[track_caller]
pub fn tree_auto(theme: &Theme, roots: &[TreeNode], state: &TreeState, enabled: bool) -> El {
    let mut rows = Vec::new();
    let mut stack: Vec<(Vec<usize>, &TreeNode, usize)> = roots
        .iter()
        .enumerate()
        .rev()
        .map(|(index, node)| (vec![index], node, 0))
        .collect();
    while let Some((path, node, depth)) = stack.pop() {
        rows.push(tree_row_auto(theme, node, &path, depth, state, enabled));
        if state.is_expanded(&path) {
            for (index, child) in node.children.iter().enumerate().rev() {
                let mut child_path = path.clone();
                child_path.push(index);
                stack.push((child_path, child, depth + 1));
            }
        }
    }
    crate::col()
        .role(SemanticRole::Container)
        .label("Tree")
        .gap(0.0)
        .children(rows)
}

fn tree_row_auto(
    theme: &Theme,
    node: &TreeNode,
    path: &[usize],
    depth: usize,
    state: &TreeState,
    enabled: bool,
) -> El {
    let expanded = state.is_expanded(path);
    let disclosure = if node.is_leaf() {
        // Reserved column (C8): same width as the chevron, painted empty.
        El::new()
            .w(TREE_DISCLOSURE_COL)
            .h(DISCLOSURE_SIZE)
            .flex_shrink(0.0)
    } else {
        El::new()
            .w(TREE_DISCLOSURE_COL)
            .h(DISCLOSURE_SIZE)
            .flex_shrink(0.0)
            .fg(theme.text_muted)
            .icon(if expanded {
                IconKind::ChevronDown
            } else {
                IconKind::ChevronRight
            })
    };
    let mut row = crate::row()
        .role(SemanticRole::TreeItem)
        .level(depth as u32)
        .label(node.label.clone())
        .focusable(enabled)
        .disabled(!enabled)
        .align(AlignItems::Center)
        .gap(theme.space_xs)
        .h(theme.row_h)
        .px(TREE_INDENT * depth as f32 + theme.space_xs, 0.0)
        .bg(Color::TRANSPARENT)
        .hover_bg(theme.surface_hover)
        .active_bg(theme.surface_active)
        .focus_border_width(theme.border_thick)
        .focus_border_color(theme.focus_ring)
        .radius(theme.radius_sm)
        .children([
            disclosure,
            crate::text(node.label.clone())
                .font_size(theme.font_md)
                .fg(if enabled {
                    theme.text
                } else {
                    theme.text_muted
                })
                .flex_grow(1.0)
                .text_wrap(false),
        ]);
    if !node.is_leaf() {
        row = row.expanded(expanded);
    }
    row
}
