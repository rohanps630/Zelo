//! Disclosure tree widget: indented rows over an app-owned forest.

use zelo_core::{AlignItems, Color, IconKind, SemanticRole};

use crate::{El, InteractionState, Theme};

/// Indent per tree depth level.
pub(super) const TREE_INDENT: f32 = 18.0;
/// Diameter of a tree disclosure icon.
pub(super) const DISCLOSURE_SIZE: f32 = 14.0;
/// Width of the disclosure column reserved on every row (Phase 4, C8):
/// branch rows paint their chevron here and leaf rows reserve the same
/// column empty, so a root leaf's label aligns with a root branch's
/// label instead of reading as its child. Row height is `theme.row_h`.
pub(super) const TREE_DISCLOSURE_COL: f32 = DISCLOSURE_SIZE;

/// One node of a [`tree`] forest.
#[derive(Debug, Clone, PartialEq)]
pub struct TreeNode {
    pub label: String,
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            children: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_children(label: impl Into<String>, children: Vec<TreeNode>) -> Self {
        Self {
            label: label.into(),
            children,
        }
    }

    #[must_use]
    pub fn is_leaf(&self) -> bool {
        self.children.is_empty()
    }
}

/// Expanded/collapsed paths of a [`tree`] (a path indexes siblings by depth).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TreeState {
    expanded: Vec<Vec<usize>>,
}

impl TreeState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn is_expanded(&self, path: &[usize]) -> bool {
        self.expanded
            .iter()
            .any(|candidate| candidate.as_slice() == path)
    }

    /// Flips one node's expansion, returning the new state.
    pub fn toggle(&mut self, path: &[usize]) -> bool {
        if let Some(position) = self
            .expanded
            .iter()
            .position(|candidate| candidate.as_slice() == path)
        {
            self.expanded.swap_remove(position);
            false
        } else {
            self.expanded.push(path.to_vec());
            true
        }
    }

    pub fn expand(&mut self, path: &[usize]) {
        if !self.is_expanded(path) {
            self.expanded.push(path.to_vec());
        }
    }
}

/// Indented, disclosure-aware tree rows for the visible nodes of `roots`.
#[must_use]
#[track_caller]
pub fn tree(
    theme: &Theme,
    roots: &[TreeNode],
    state: &TreeState,
    interaction: impl Fn(&str) -> InteractionState,
) -> El {
    let mut rows = Vec::new();
    let mut stack: Vec<(Vec<usize>, &TreeNode, usize)> = roots
        .iter()
        .enumerate()
        .rev()
        .map(|(index, node)| (vec![index], node, 0))
        .collect();
    while let Some((path, node, depth)) = stack.pop() {
        rows.push(tree_row(
            theme,
            node,
            &path,
            depth,
            state,
            interaction(&node.label),
        ));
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
fn tree_row(
    theme: &Theme,
    node: &TreeNode,
    path: &[usize],
    depth: usize,
    state: &TreeState,
    interaction: InteractionState,
) -> El {
    tree_row_core(
        theme,
        node,
        path,
        depth,
        state,
        super::PaintMode::Baked(interaction),
    )
}

/// Shared tree-row body (ADR 0011).
#[track_caller]
pub(crate) fn tree_row_core(
    theme: &Theme,
    node: &TreeNode,
    path: &[usize],
    depth: usize,
    state: &TreeState,
    mode: super::PaintMode,
) -> El {
    let expanded = state.is_expanded(path);
    let enabled = mode.enabled();
    let fill = match mode.baked() {
        Some(interaction) if interaction.is_pressed() && interaction.is_enabled() => {
            theme.surface_active
        }
        Some(interaction) if interaction.is_hovered() => theme.surface_hover,
        Some(_) => Color::TRANSPARENT,
        None => Color::TRANSPARENT,
    };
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
        .bg(fill)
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
    match mode.baked() {
        // Visible keyboard focus: rows are Tab stops, so the ring must paint.
        Some(interaction) if interaction.is_focused() => {
            row = row
                .focus_bg(theme.surface_hover)
                .border(theme.border_hairline, theme.focus_ring);
        }
        Some(_) => {}
        None => {
            row = row
                .hover_bg(theme.surface_hover)
                .active_bg(theme.surface_active)
                .focus_bg(theme.surface_hover)
                .focus_border_width(theme.border_hairline)
                .focus_border_color(theme.focus_ring);
        }
    }
    // Only branch rows announce an expanded state; leaves leave it unset.
    if !node.is_leaf() {
        row = row.expanded(expanded);
    }
    row
}
