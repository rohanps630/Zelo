//! Overview page: three composed sample screens built only from Zelo
//! components — a settings form with validation, a data table with
//! selection, and a split-pane file browser. Each links to the pages of
//! the components it uses, and each is fully keyboard-operable.

use zelo_core::{AlignItems, FlexWrap, Overflow, TextAlign};
use zelo_kit::{
    ButtonVariant, El, SplitOrientation, TableColumn, Theme, badge, button_auto, button_styled,
    col, field_with, progress, row, select, split_pane, tabs, text, toggle, tree,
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

    let settings = settings_sample(catalog, theme, cx);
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
        meta_cell("Search", super::super::palette::shortcut_hint()),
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
fn links(theme: &Theme, cx: &Cx<'_>, pages: &[PageId]) -> El {
    let chips: Vec<El> = pages
        .iter()
        .map(|page| {
            let label = format!("{}{}", labels::OPEN_PREFIX, page.title());
            button_styled(theme, &label, ButtonVariant::Secondary, cx.state_of(&label))
        })
        .collect();
    stage::chip_row(chips)
}

/// Sample 1: a settings form with required/email validation and linked errors.
fn settings_sample(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let selected = catalog
        .selected_option
        .map(|index| labels::SELECT_OPTIONS[index]);
    let trigger = selected.unwrap_or(labels::SELECT_PLACEHOLDER);
    let plan = select(
        theme,
        labels::SELECT_PLACEHOLDER,
        selected,
        cx.state_of(trigger),
    )
    .expanded(catalog.select_open);
    let body = col()
        .gap(theme.space_md)
        .child(field_with(
            theme,
            "Full name",
            true,
            catalog.ov_name.view_state(theme, cx.state_of("Full name")),
            Some("As it appears on invoices."),
            catalog.ov_name_err.as_deref(),
        ))
        .child(field_with(
            theme,
            "Email",
            true,
            catalog.ov_email.view_state(theme, cx.state_of("Email")),
            Some("We never share your address."),
            catalog.ov_email_err.as_deref(),
        ))
        .child(field_with(
            theme,
            "Plan",
            false,
            plan,
            Some("Pick a plan; the panel is the catalog select."),
            None,
        ))
        .child(row().align(AlignItems::Center).child(toggle(
            theme,
            "Email notifications",
            catalog.ov_notify,
            cx.state_of("Email notifications"),
        )))
        .child(
            row()
                .gap(theme.space_sm)
                .align(AlignItems::Center)
                .children([
                    button_auto(theme, "Save settings", ButtonVariant::Primary),
                    button_auto(theme, "Discard", ButtonVariant::Ghost),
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
    let inner = (m.content_w - theme.space_lg * 2.0).max(120.0);
    let columns = [
        TableColumn::new(labels::COLUMNS[0], inner * SAMPLE_COLS[0]).sortable(),
        TableColumn::new(labels::COLUMNS[1], inner * SAMPLE_COLS[1])
            .align(TextAlign::End)
            .sortable(),
        TableColumn::new(labels::COLUMNS[2], inner * SAMPLE_COLS[2]).sortable(),
    ];
    let rows = catalog.sorted_rows();
    let grid = zelo_kit::table(theme, &columns, &rows, &mut catalog.table, 150.0, |index| {
        cx.state_of(&format!("{}{index}", labels::TABLE_ROW_PREFIX))
    })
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
        .child(badge(theme, "In progress", true))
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
    let strip = tabs(theme, &labels::TABS, catalog.tab, |label| {
        cx.state_of(label)
    });
    let copy = match catalog.tab {
        0 => "Preview: the selected file would render here.",
        1 => "Tokens: spacing, radii, and colours from the active Theme.",
        _ => "Notes: right-click anywhere for the context menu.",
    };
    let right = col()
        .gap(theme.space_md)
        .p(theme.space_sm)
        .child(
            row()
                .gap(theme.space_sm)
                .align(AlignItems::Center)
                .wrap(FlexWrap::Wrap)
                .children([
                    button_auto(theme, "New file", ButtonVariant::Primary),
                    button_auto(theme, "Refresh files", ButtonVariant::Secondary),
                ]),
        )
        .child(text(copy).font_size(theme.font_sm).fg(theme.text_secondary));
    let tree_el = tree(theme, &tree_roots(), &catalog.stateful_tree, |label| {
        cx.state_of(label)
    });
    let split = split_pane(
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
        cx.state_of(labels::SPLIT_OUTER),
    );
    let body = col()
        .gap(theme.space_md)
        .child(strip)
        .child(
            col()
                .w((m.content_w - theme.space_lg * 2.0).max(120.0))
                .h(190.0)
                .overflow(Overflow::Hidden)
                .child(split),
        )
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
