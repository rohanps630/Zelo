//! Stateful widgets page: the Batch-4 widget family (collapsible, accordion,
//! number input, range slider, combobox, tree, color picker) with live state,
//! exercised by the `zelo check` sweep like every other page.

use zelo_kit::{
    El, Theme, TreeNode, accordion, card, col, collapsible, color_picker, combobox_styled,
    number_input_styled, range_slider, text, tree,
};

use super::super::metrics::Metrics;
use super::super::page::PageId;
use super::super::stage;
use super::super::{Catalog, labels};
use crate::app::Cx;

/// Section titles of the accordion showcase (header labels are `Section {title}`).
pub(super) const ACCORDION_TITLES: [&str; 2] = ["Shipping", "Returns"];

/// Static tree for the showcase; shared with activation handling by label.
pub(in crate::catalog) fn stateful_tree_roots() -> Vec<TreeNode> {
    vec![
        TreeNode::with_children(
            "src",
            vec![
                TreeNode::new("main.rs"),
                TreeNode::with_children(
                    "widgets",
                    vec![TreeNode::new("button.rs"), TreeNode::new("text.rs")],
                ),
            ],
        ),
        TreeNode::new("Cargo.toml"),
    ]
}

/// Finds the index path of the node carrying `label`, depth-first.
pub(in crate::catalog) fn find_tree_path(roots: &[TreeNode], label: &str) -> Option<Vec<usize>> {
    fn walk(nodes: &[TreeNode], label: &str, path: &mut Vec<usize>) -> bool {
        for (index, node) in nodes.iter().enumerate() {
            path.push(index);
            if node.label == label || walk(&node.children, label, path) {
                return true;
            }
            path.pop();
        }
        false
    }
    let mut path = Vec::new();
    walk(roots, label, &mut path).then_some(path)
}

pub(super) fn build(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    let width = (m.content_w - theme.space_lg * 2.0).max(80.0);
    let body = col()
        .gap(theme.space_md)
        .child(stage::label(theme, "Collapsible"))
        .child(collapsible(
            theme,
            "More details",
            text("Collapsed bodies unmount entirely, so hidden content costs no nodes.")
                .font_size(theme.font_md)
                .fg(theme.text_secondary),
            catalog.stateful_collapsible,
            cx.state_of("Section More details"),
        ))
        .child(stage::label(theme, "Accordion"))
        .child(accordion(
            theme,
            vec![
                (
                    ACCORDION_TITLES[0].to_owned(),
                    text("Orders ship within two business days.")
                        .font_size(theme.font_md)
                        .fg(theme.text_secondary),
                ),
                (
                    ACCORDION_TITLES[1].to_owned(),
                    text("Returns are accepted within thirty days.")
                        .font_size(theme.font_md)
                        .fg(theme.text_secondary),
                ),
            ],
            &catalog.stateful_accordion,
            |index| {
                cx.state_of(&format!(
                    "Section {}",
                    ACCORDION_TITLES.get(index).copied().unwrap_or("")
                ))
            },
        ))
        .child(stage::label(theme, "Number input"))
        .child(number_input_styled(
            theme,
            labels::STATEFUL_NUMBER,
            &catalog.stateful_number,
            &catalog.stateful_number_edit,
            cx.state_of(labels::STATEFUL_NUMBER),
            cx.state_of(&format!("{} decrease", labels::STATEFUL_NUMBER)),
            cx.state_of(&format!("{} increase", labels::STATEFUL_NUMBER)),
        ))
        .child(stage::label(theme, "Range slider"))
        .child(range_slider(
            theme,
            labels::STATEFUL_RANGE,
            &catalog.stateful_range,
            width,
            cx.state_of(labels::STATEFUL_RANGE),
        ))
        .child(stage::label(theme, "Combobox"))
        .child(combobox_styled(
            theme,
            labels::STATEFUL_COMBO_PLACEHOLDER,
            &labels::STATEFUL_COMBO_OPTIONS,
            220.0,
            &catalog.stateful_combobox,
            cx.state_of(labels::STATEFUL_COMBO_PLACEHOLDER),
            |option| cx.state_of(option),
        ))
        .child(stage::label(theme, "Tree"))
        .child(tree(
            theme,
            &stateful_tree_roots(),
            &catalog.stateful_tree,
            |label| cx.state_of(label),
        ))
        .child(stage::label(theme, "Color picker"))
        .child(color_picker(
            theme,
            labels::STATEFUL_COLOR,
            &catalog.stateful_color,
            width,
            cx.state_of(labels::STATEFUL_COLOR),
        ));
    stage::page(
        theme,
        PageId::Stateful,
        [card(theme, "Stateful widgets", body)],
    )
}
