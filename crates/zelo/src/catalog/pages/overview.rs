//! Overview page: three composed sample screens built only from Zelo
//! components — a settings form with validation, a data table with
//! selection, and a split-pane file browser. Each links to the pages of
//! the components it uses, and each is fully keyboard-operable.

use zelo_core::{AlignItems, AlignSelf, FlexWrap, Overflow, TextAlign};
use zelo_kit::{
    ButtonVariant, El, SplitOrientation, TableColumn, Theme, badge, button_auto, col,
    field_column_width, field_with_width, progress, row, select_auto, split_pane_auto, tabs_auto,
    text, toggle_auto, tree_auto,
};

use super::super::metrics::Metrics;
use super::super::page::PageId;
use super::super::stage;
use super::super::template;
use super::super::{Catalog, labels};
use super::data::tree_roots;
use crate::app::Cx;

/// Widths of the sample table's columns, as fractions of the inner width.
const SAMPLE_COLS: [f32; 3] = [0.44, 0.24, 0.32];

pub(super) fn build(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    let intro = text(
        "Three small screens composed from catalog components — the same widgets, \
         wired together the way an application would. Everything below is live.",
    )
    .font_size(theme.font_sm)
    .fg(theme.text_secondary);

    let settings = settings_sample(catalog, theme, cx, m);
    let table = table_sample(catalog, theme, cx, m);
    let files = files_sample(catalog, theme, cx, m);

    let layout = if m.compact {
        "Compact column"
    } else {
        "Split pane"
    };
    // Live state laid out on the kit `grid` primitive: label/value cells.
    let meta_cell = |label: &str, value: String| {
        [
            text(label.to_owned())
                .font_size(theme.font_sm)
                .fg(theme.text_muted)
                .text_wrap(false),
            text(value).font_size(theme.font_sm).fg(theme.text),
        ]
    };
    let mut cells: Vec<El> = Vec::new();
    for pair in [
        meta_cell(
            "Theme",
            if catalog.is_dark() { "Dark" } else { "Light" }.to_owned(),
        ),
        meta_cell("Scale", format!("{:.1}x", cx.scale_factor)),
        meta_cell("Viewport", format!("{:.0} × {:.0}", m.width, m.height)),
        meta_cell("Pages", format!("{}", PageId::ALL.len())),
        meta_cell("Layout", layout.to_owned()),
        meta_cell(
            "Search",
            super::super::palette::shortcut_hint(catalog.mac_primary),
        ),
    ] {
        cells.extend(pair);
    }
    let metadata = template::panel_el(
        theme,
        "Live state",
        zelo_kit::grid(vec![
            zelo_core::GridTrack::Px(112.0),
            zelo_core::GridTrack::Fr(1.0),
        ])
        .gap(theme.space_xs)
        .children(cells),
    );
    stage::page(
        theme,
        PageId::Overview,
        [intro, settings, table, files, metadata],
    )
}

/// `Go to X` chips linking a sample to the pages it composes.
fn links(theme: &Theme, _cx: &Cx<'_>, pages: &[PageId]) -> El {
    let chips: Vec<El> = pages
        .iter()
        .map(|page| {
            let label = format!("{}{}", labels::OPEN_PREFIX, page.title());
            button_auto(theme, &label, ButtonVariant::Secondary, true)
        })
        .collect();
    stage::chip_row(chips)
}

/// Sample 1: a settings form with required/email validation and linked errors.
fn settings_sample(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    // One shared field column (Phase 4, C1): every field pins to it.
    let col_w = field_column_width(theme, m.content_w);
    let selected = catalog
        .selected_option
        .map(|index| labels::SELECT_OPTIONS[index]);
    let plan = select_auto(theme, labels::SELECT_PLACEHOLDER, selected, true)
        .expanded(catalog.select_open);
    let body = col()
        .gap(theme.space_md)
        .child(field_with_width(
            theme,
            "Full name",
            true,
            catalog.ov_name.view_auto(theme, true),
            Some("As it appears on invoices."),
            catalog.ov_name_err.as_deref(),
            col_w,
        ))
        .child(field_with_width(
            theme,
            "Email",
            true,
            catalog.ov_email.view_auto(theme, true),
            Some("We never share your address."),
            catalog.ov_email_err.as_deref(),
            col_w,
        ))
        .child(field_with_width(
            theme,
            "Plan",
            false,
            plan,
            Some("Pick a plan; the panel is the catalog select."),
            None,
            col_w,
        ))
        .child(row().align(AlignItems::Center).child(toggle_auto(
            theme,
            "Email notifications",
            catalog.ov_notify,
            true,
        )))
        .child(
            row()
                .gap(theme.space_sm)
                .align(AlignItems::Center)
                .children([
                    button_auto(theme, "Save settings", ButtonVariant::Primary, true),
                    button_auto(theme, "Discard", ButtonVariant::Ghost, true),
                ]),
        )
        .child(links(
            theme,
            cx,
            &[PageId::TextFields, PageId::Select, PageId::Toggles],
        ));
    template::panel_el(theme, "Sample · Settings form", body)
}

/// Sample 2: sortable table with selection, a detail pane, progress, badge.
fn table_sample(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    // The table pads itself by `scroll_pad` on each side now (C5), so
    // the columns give that width back and the table keeps its footprint.
    let inner = (m.content_w - theme.space_lg * 2.0 - theme.scroll_pad * 2.0).max(120.0);
    let columns = [
        TableColumn::new(labels::COLUMNS[0], inner * SAMPLE_COLS[0]).sortable(),
        TableColumn::new(labels::COLUMNS[1], inner * SAMPLE_COLS[1])
            .align(TextAlign::End)
            .sortable(),
        TableColumn::new(labels::COLUMNS[2], inner * SAMPLE_COLS[2]).sortable(),
    ];
    let rows = catalog.sorted_rows();
    let grid = zelo_kit::table_auto(theme, &columns, &rows, &mut catalog.table, 150.0)
        .label(labels::TABLE);
    let detail_text = catalog
        .table
        .selected
        .and_then(|index| rows.get(index))
        .map_or_else(
            || "Select a row to see its details here.".to_owned(),
            |cells| format!("{} · {} · {}", cells[0], cells[1], cells[2]),
        );
    let detail = col()
        .gap(theme.space_sm)
        // Fit-content in this stretch column (Phase 4, C3): pin the pill
        // to the start instead of letting the detail text stretch it.
        .child(badge(theme, "In progress", true).align_self(AlignSelf::Start))
        .child(
            text(detail_text)
                .font_size(theme.font_sm)
                .fg(theme.text_secondary),
        )
        .child(progress(theme, catalog.progress, 160.0));
    let body = col()
        .gap(theme.space_md)
        .child(
            row()
                .gap(theme.space_md)
                .align(AlignItems::Start)
                .wrap(FlexWrap::Wrap)
                .children([
                    grid,
                    col()
                        .label("Row detail")
                        .child(detail)
                        .overflow(Overflow::Hidden),
                ]),
        )
        .child(links(
            theme,
            cx,
            &[PageId::Table, PageId::Progress, PageId::Badge],
        ));
    template::panel_el(theme, "Sample · Data table", body)
}

/// Sample 3: split-pane file browser with tabs, tree, and a context menu.
fn files_sample(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    let strip = tabs_auto(theme, &labels::TABS, catalog.tab, true);
    let copy = match catalog.tab {
        0 => "Preview: the selected file would render here.",
        1 => "Tokens: spacing, radii, and colours from the active Theme.",
        _ => "Notes: right-click anywhere for the context menu.",
    };
    let right = col()
        .flex_grow(1.0)
        .gap(theme.space_md)
        .p(theme.space_sm)
        .child(
            row()
                .gap(theme.space_sm)
                .align(AlignItems::Center)
                .wrap(FlexWrap::Wrap)
                .children([
                    button_auto(theme, "New file", ButtonVariant::Primary, true),
                    button_auto(theme, "Refresh files", ButtonVariant::Secondary, true),
                ]),
        )
        .child(text(copy).font_size(theme.font_sm).fg(theme.text_secondary));
    let tree_el = col().flex_grow(1.0).child(tree_auto(
        theme,
        &tree_roots(),
        &catalog.stateful_tree,
        true,
    ));
    let split = split_pane_auto(
        theme,
        if m.compact {
            SplitOrientation::Vertical
        } else {
            SplitOrientation::Horizontal
        },
        labels::SPLIT_OUTER,
        &catalog.split_outer,
        tree_el,
        right,
    );
    let body = col()
        .gap(theme.space_md)
        .child(strip)
        .child(split.h(190.0))
        .child(links(
            theme,
            cx,
            &[
                PageId::Tree,
                PageId::SplitPane,
                PageId::Cards,
                PageId::ContextMenu,
            ],
        ));
    template::panel_el(theme, "Sample · File browser", body)
}
