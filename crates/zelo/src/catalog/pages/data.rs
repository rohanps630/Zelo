//! Data pages: a sortable Table, the 100,000-row VirtualList, and Tree.

use zelo_core::{AlignItems, Edges, Overflow, TextAlign};
use zelo_kit::{
    El, TableColumn, Theme, TreeNode, button_auto, col, row, scrollbar_interactive_auto,
    table_auto, text, tree_auto,
};

use super::super::metrics::Metrics;
use super::super::page::PageId;
use super::super::stage;
use super::super::template::{self, PageSpec};
use super::super::{Catalog, LIST_ROW_H, LIST_VIEW_H, labels};
use crate::app::Cx;

/// Height of the table's scrolling body.
const TABLE_BODY_H: f32 = 176.0;

/// Static tree for the showcase; shared with activation handling by label.
pub(in crate::catalog) fn tree_roots() -> Vec<TreeNode> {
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
    match catalog.page() {
        PageId::Table => table_page(catalog, theme, cx, m),
        PageId::VirtualList => list_page(catalog, theme, cx, m),
        PageId::Tree => tree_page(catalog, theme, cx),
        other => stage::header(theme, other),
    }
}

/// Sortable columns, row selection, and a scrolling body with hairline rows.
fn table_page(catalog: &mut Catalog, theme: &Theme, _cx: &Cx<'_>, m: &Metrics) -> El {
    // The table pads itself by `scroll_pad` on each side now (C5).
    let inner = (m.content_w - theme.space_lg * 2.0 - theme.scroll_pad * 2.0).max(120.0);
    let columns = [
        TableColumn::new(labels::COLUMNS[0], inner * 0.44).sortable(),
        TableColumn::new(labels::COLUMNS[1], inner * 0.24)
            .align(TextAlign::End)
            .sortable(),
        TableColumn::new(labels::COLUMNS[2], inner * 0.32).sortable(),
    ];
    let rows = catalog.sorted_rows();
    let grid =
        table_auto(theme, &columns, &rows, &mut catalog.table, TABLE_BODY_H).label(labels::TABLE);
    let sort = catalog
        .table
        .sort
        .map(|(column, order)| {
            format!(
                "{} {}",
                labels::COLUMNS[column.min(labels::COLUMNS.len() - 1)],
                match order {
                    zelo_kit::SortOrder::Ascending => "ascending",
                    zelo_kit::SortOrder::Descending => "descending",
                }
            )
        })
        .unwrap_or_else(|| "none".to_owned());
    let selected = catalog
        .table
        .selected
        .map(|index| format!("{}{index}", labels::TABLE_ROW_PREFIX))
        .unwrap_or_else(|| "none".to_owned());
    let preview = col()
        .gap(theme.space_md)
        .child(grid)
        .child(stage::prop(theme, "Sort", &sort))
        .child(stage::prop(theme, "Selected", &selected))
        .child(stage::caption(
            theme,
            "Click a column title to sort, click a row to select it, or focus the rows and walk \
             them with the arrow keys.",
        ));
    let chips: Vec<El> = labels::COLUMNS
        .iter()
        .map(|column| {
            button_auto(
                theme,
                format!("Sort: {column}"),
                zelo_kit::ButtonVariant::Secondary,
                true,
            )
        })
        .collect();
    let playground = stage::chip_row(chips);
    template::page(
        theme,
        PageId::Table,
        PageSpec::new(
            preview,
            labels::TABLE.to_owned(),
            playground,
            "table_auto(theme, &columns, &rows, &mut state, height)".to_owned(),
            &[
                "Arrows — walk row selection",
                "Enter on a column header — toggle its sort",
            ],
        ),
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// Groups a count in threes so the live readout matches the 99,999 caption.
fn comma_count(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// One hundred thousand rows, of which only the viewport is ever mounted.
fn list_page(catalog: &mut Catalog, theme: &Theme, _cx: &Cx<'_>, m: &Metrics) -> El {
    let inner = (m.content_w - theme.space_lg * 2.0).max(120.0);
    // Phase 4 (C5+C6): the frame insets by `scroll_pad` on the top and
    // sides, and by `scroll_pad + radius` at the bottom, so the last
    // (partial) row clips square inside the rounded border instead of
    // being sliced by the corner arc. The list viewport is what remains.
    let pad = theme.scroll_pad;
    let bottom = pad + theme.radius_md;
    let view_h = (LIST_VIEW_H - pad - bottom).max(1.0);
    catalog.list.set_viewport_height(view_h);
    // Keep the scrollbar's state synced to the list (wheel, keys and
    // the playground chips all move the list; the thumb follows here,
    // and thumb drags fold back in the event reducer).
    catalog
        .list_scroll
        .set_content_height(catalog.list.total_height());
    catalog.list_scroll.set_viewport_height(view_h);
    let _ = catalog.list_scroll.scroll_to(catalog.list.offset());
    let range = catalog.list.visible_range();
    let lead = catalog.list.lead_offset();
    let rows: Vec<El> = range
        .map(|index| {
            row()
                .key(index)
                .h(LIST_ROW_H)
                .px(theme.space_sm, 0.0)
                .gap(theme.space_sm)
                .align(AlignItems::Center)
                .overflow(Overflow::Hidden)
                .child(
                    text(format!("{index:>6}"))
                        .font_size(theme.font_xs)
                        .fg(theme.text_muted)
                        .w(52.0)
                        .text_wrap(false),
                )
                .child(
                    text(format!("{}{index}", labels::LIST_ROW_PREFIX))
                        .font_size(theme.font_sm)
                        .fg(theme.text)
                        .text_wrap(false)
                        .flex_grow(1.0)
                        .flex_shrink(1.0)
                        .min_w(0.0),
                )
        })
        .collect();

    let mut inner_row = row().gap(0.0).child(
        col()
            .h(view_h)
            .flex_grow(1.0)
            .min_w(0.0)
            .overflow(Overflow::Hidden)
            // Only the mounted rows ride the offset: `VirtualList` owns the range and
            // the clamping, so nothing has to stand in for the rows below.
            .child(col().gap(0.0).scroll_offset(lead).children(rows)),
    );
    if catalog.list.is_scrollable() {
        inner_row = inner_row.child(scrollbar_interactive_auto(
            theme,
            view_h,
            &catalog.list_scroll,
            labels::LIST_SCROLLBAR,
        ));
    }
    let viewport = col()
        .label(labels::VIRTUAL_LIST)
        .w(inner)
        .h(LIST_VIEW_H)
        .padding(Edges {
            left: pad,
            right: pad,
            top: pad,
            bottom,
        })
        .overflow(Overflow::Hidden)
        .bg(theme.input_bg)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .child(inner_row);
    let preview = col()
        .gap(theme.space_md)
        .child(viewport)
        .child(stage::prop(
            theme,
            "Rows",
            &format!(
                "{} of {}",
                comma_count(catalog.list.mounted_count()),
                comma_count(catalog.list.item_count())
            ),
        ))
        .child(stage::prop(
            theme,
            "Offset",
            &format!("{:.0}px", catalog.list.offset()),
        ))
        .child(stage::caption(
            theme,
            "Wheel over the list or drag the scrollbar to scroll it. Only the rows inside the \
             viewport are mounted, so the arena stays the same size at row 0 and row 99,999.",
        ));
    let playground = stage::chip_row(vec![
        button_auto(
            theme,
            "Scroll top",
            zelo_kit::ButtonVariant::Secondary,
            true,
        ),
        button_auto(
            theme,
            "Scroll middle",
            zelo_kit::ButtonVariant::Secondary,
            true,
        ),
        button_auto(
            theme,
            "Scroll end",
            zelo_kit::ButtonVariant::Secondary,
            true,
        ),
    ]);
    template::page(
        theme,
        PageId::VirtualList,
        PageSpec::new(
            preview,
            labels::VIRTUAL_LIST.to_owned(),
            playground,
            "VirtualList::new(100_000, row_h) // only viewport rows mount".to_owned(),
            &[
                "Wheel — scroll the viewport",
                "Drag the scrollbar thumb — scrub the rows",
                "Playground chips — jump to top / middle / end",
            ],
        ),
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// Expandable branches; playground buttons expand/collapse every branch.
fn tree_page(catalog: &mut Catalog, theme: &Theme, _cx: &Cx<'_>) -> El {
    let preview = col()
        .gap(theme.space_md)
        .child(tree_auto(
            theme,
            &tree_roots(),
            &catalog.stateful_tree,
            true,
        ))
        .child(stage::caption(
            theme,
            "Click a branch chevron (or press Enter on it) to expand; collapsed subtrees unmount.",
        ));
    let playground = stage::chip_row(vec![
        button_auto(
            theme,
            "Expand all",
            zelo_kit::ButtonVariant::Secondary,
            true,
        ),
        button_auto(
            theme,
            "Collapse all",
            zelo_kit::ButtonVariant::Secondary,
            true,
        ),
    ]);
    template::page(
        theme,
        PageId::Tree,
        PageSpec::new(
            preview,
            "src".to_owned(),
            playground,
            "tree_auto(theme, &roots, &state, true)".to_owned(),
            &["Enter / Space on a branch — expand or collapse it"],
        ),
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}
