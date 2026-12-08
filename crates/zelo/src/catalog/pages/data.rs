//! Data pages: a sortable Table and the 100,000-row VirtualList.

use zelo_core::{AlignItems, Overflow, TextAlign};
use zelo_kit::{El, TableColumn, Theme, card, col, row, table, text};

use super::super::metrics::Metrics;
use super::super::page::PageId;
use super::super::stage;
use super::super::{Catalog, LIST_ROW_H, LIST_VIEW_H, labels};
use crate::app::Cx;

/// Height of the table's scrolling body.
const TABLE_BODY_H: f32 = 176.0;

pub(super) fn build(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    match catalog.page() {
        PageId::Table => table_page(catalog, theme, cx, m),
        PageId::VirtualList => list_page(catalog, theme, cx, m),
        other => stage::header(theme, other),
    }
}

/// Sortable columns, row selection, and a scrolling, striped body.
fn table_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    let inner = (m.content_w - theme.space_lg * 2.0).max(120.0);
    let columns = [
        TableColumn::new(labels::COLUMNS[0], inner * 0.44).sortable(),
        TableColumn::new(labels::COLUMNS[1], inner * 0.24)
            .align(TextAlign::End)
            .sortable(),
        TableColumn::new(labels::COLUMNS[2], inner * 0.32).sortable(),
    ];
    let rows = catalog.sorted_rows();
    let grid = table(
        theme,
        &columns,
        &rows,
        &mut catalog.table,
        TABLE_BODY_H,
        |index| cx.state_of(&format!("{}{index}", labels::TABLE_ROW_PREFIX)),
    )
    .label(labels::TABLE);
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
    let body = col()
        .gap(theme.space_md)
        .child(grid)
        .child(stage::prop(theme, "Sort", &sort))
        .child(stage::prop(theme, "Selected", &selected))
        .child(stage::caption(
            theme,
            "Click a column title to sort, click a row to select it, or focus the rows and walk \
             them with the arrow keys.",
        ));
    stage::page(theme, PageId::Table, [card(theme, "Data table", body)])
}

/// One hundred thousand rows, of which only the viewport is ever mounted.
fn list_page(catalog: &mut Catalog, theme: &Theme, _cx: &Cx<'_>, m: &Metrics) -> El {
    let inner = (m.content_w - theme.space_lg * 2.0).max(120.0);
    catalog.list.set_viewport_height(LIST_VIEW_H);
    let range = catalog.list.visible_range();
    let lead = catalog.list.lead_offset();
    let rows: Vec<El> = range
        .map(|index| {
            row()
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

    let viewport = col()
        .label(labels::VIRTUAL_LIST)
        .w(inner)
        .h(LIST_VIEW_H)
        .overflow(Overflow::Hidden)
        .bg(theme.input_bg)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        // Only the mounted rows ride the offset: `VirtualList` owns the range and
        // the clamping, so nothing has to stand in for the rows below.
        .child(col().gap(0.0).scroll_offset(lead).children(rows));
    let body = col()
        .gap(theme.space_md)
        .child(viewport)
        .child(stage::prop(
            theme,
            "Rows",
            &format!(
                "{} of {}",
                catalog.list.mounted_count(),
                catalog.list.item_count()
            ),
        ))
        .child(stage::prop(
            theme,
            "Offset",
            &format!("{:.0}px", catalog.list.offset()),
        ))
        .child(stage::caption(
            theme,
            "Wheel over the list to scroll it. Only the rows inside the viewport are mounted, so \
             the arena stays the same size at row 0 and row 99,999.",
        ));
    stage::page(
        theme,
        PageId::VirtualList,
        [card(theme, "VirtualList", body)],
    )
}
