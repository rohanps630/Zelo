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
    super::data::split_pane_core(
        theme,
        orientation,
        label,
        state,
        first,
        second,
        super::PaintMode::Auto(true),
    )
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
    super::data::scrollbar_core(theme, height, state, label, super::PaintMode::Auto(true))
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
    super::data::table_core(
        theme,
        columns,
        rows,
        state,
        body_height,
        super::data::TablePaint::Auto,
    )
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

#[track_caller]
fn tree_row_auto(
    theme: &Theme,
    node: &TreeNode,
    path: &[usize],
    depth: usize,
    state: &TreeState,
    enabled: bool,
) -> El {
    super::tree::tree_row_core(
        theme,
        node,
        path,
        depth,
        state,
        super::PaintMode::Auto(enabled),
    )
}
