//! Layout and runtime pages: Card & Tabs, ScrollView, SplitPane, the worker
//! wakeup demo, Collapsible, and Accordion — each on the shared template.

use zelo_core::{AlignItems, Overflow};
use zelo_kit::{
    ButtonVariant, El, InteractionState, SplitOrientation, Theme, accordion, button_auto,
    button_styled, card, col, collapsible, row, scroll_view, scroll_view_stateful,
    scrollbar_interactive, split_pane, tabs, text,
};

use super::super::metrics::Metrics;
use super::super::page::PageId;
use super::super::stage;
use super::super::state::scroll_content_height;
use super::super::template::{self, PageSpec};
use super::super::{Catalog, SCROLL_ROW_H, SCROLL_ROWS, SCROLL_VIEW_H, labels};
use crate::app::Cx;

/// Height of the split-pane demo, tall enough for two nested panes.
const SPLIT_H: f32 = 200.0;
/// Section titles of the accordion showcase (header labels are `Section {title}`).
const ACCORDION_TITLES: [&str; 2] = ["Shipping", "Returns"];

pub(super) fn build(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    match catalog.page() {
        PageId::Cards => cards_page(catalog, theme, cx),
        PageId::ScrollView => scroll_page(catalog, theme, cx, m),
        PageId::SplitPane => split_page(catalog, theme, cx, m),
        PageId::Worker => worker_page(catalog, theme, cx, m),
        PageId::Collapsible => collapsible_page(catalog, theme, cx),
        PageId::Accordion => accordion_page(catalog, theme, cx),
        other => stage::header(theme, other),
    }
}

/// An elevated card holding a nested surface and a segmented tab strip.
fn cards_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let strip = tabs(theme, &labels::TABS, catalog.tab, |label| {
        cx.state_of(label)
    });
    let copy = match catalog.tab {
        0 => "The preview lives on an elevated surface: a card inside a card.",
        1 => "Radii, spacing, and colours come from the same Theme the widgets read.",
        _ => "A segmented strip swaps this body without moving anything else on the page.",
    };
    let inner = card(
        theme,
        "Nested surface",
        text(copy).font_size(theme.font_md).fg(theme.text_secondary),
    );
    let preview = col()
        .gap(theme.space_md)
        .child(inner)
        .child(strip)
        .child(stage::prop(
            theme,
            "Tab",
            labels::TABS[catalog.tab.min(labels::TABS.len() - 1)],
        ));
    let playground = stage::chip_row(vec![button_auto(
        theme,
        "Next tab",
        ButtonVariant::Secondary,
    )]);
    template::page(
        theme,
        PageId::Cards,
        PageSpec::new(
            preview,
            labels::TABS[catalog.tab.min(labels::TABS.len() - 1)].to_owned(),
            playground,
            format!("tabs(theme, &tabs, {}, ..)", catalog.tab),
            &["Arrows / Enter — move within the tab strip"],
        ),
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// A stateful scroll container with a draggable scrollbar thumb, plus the
/// stateless and stateful `scroll_view` builders it is composed from.
fn scroll_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    let inner = (m.content_w - theme.space_lg * 2.0).max(120.0);
    catalog.scroll_view.set_viewport_height(SCROLL_VIEW_H);
    catalog
        .scroll_view
        .set_content_height(scroll_content_height());
    let offset = catalog.scroll_view.offset();
    let rows: Vec<El> = (0..SCROLL_ROWS)
        .map(|index| {
            row()
                .h(SCROLL_ROW_H)
                .px(theme.space_sm, 0.0)
                .align(AlignItems::Center)
                .overflow(Overflow::Hidden)
                .child(
                    text(format!("Scrolled row {index}"))
                        .font_size(theme.font_sm)
                        .fg(theme.text)
                        .text_wrap(false),
                )
        })
        .collect();
    let mut viewport = row()
        .w(inner)
        .h(SCROLL_VIEW_H)
        .gap(0.0)
        .overflow(Overflow::Hidden)
        .bg(theme.input_bg)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .child(
            col()
                .label(labels::SCROLL_VIEW)
                .h(SCROLL_VIEW_H)
                .flex_grow(1.0)
                .min_w(0.0)
                .overflow(Overflow::Hidden)
                .child(col().gap(4.0).scroll_offset(-offset).children(rows)),
        );
    if catalog.scroll_view.is_scrollable() {
        viewport = viewport.child(scrollbar_interactive(
            theme,
            SCROLL_VIEW_H,
            &catalog.scroll_view,
            cx.state_of(labels::SCROLL_VIEW_BAR),
            labels::SCROLL_VIEW_BAR,
        ));
    }
    catalog.scroll_demo.set_viewport_height(90.0);
    catalog.scroll_demo.set_content_height(220.0);
    let builders = col()
        .gap(theme.space_sm)
        .child(stage::label(theme, "scroll_view_stateful"))
        .child(scroll_view_stateful(
            theme,
            90.0,
            &catalog.scroll_demo,
            col().gap(4.0).children(
                (0..8)
                    .map(|index| {
                        text(format!("Stateful demo row {index}"))
                            .font_size(theme.font_sm)
                            .fg(theme.text)
                    })
                    .collect::<Vec<_>>(),
            ),
        ))
        .child(stage::label(theme, "scroll_view (stateless, clipped)"))
        .child(scroll_view(
            theme,
            54.0,
            col().gap(4.0).children(
                (0..4)
                    .map(|index| {
                        text(format!("Clipped row {index}"))
                            .font_size(theme.font_sm)
                            .fg(theme.text)
                    })
                    .collect::<Vec<_>>(),
            ),
        ));
    let preview = col()
        .gap(theme.space_md)
        .child(viewport)
        .child(stage::prop(
            theme,
            "Offset",
            &format!("{:.0}px", catalog.scroll_view.offset()),
        ))
        .child(builders)
        .child(stage::caption(
            theme,
            "Wheel over the well, drag the thumb, or focus the thumb and page with the arrow keys. \
             Space jumps back to the top.",
        ));
    let playground = stage::chip_row(vec![
        button_auto(theme, "Scroll to top", ButtonVariant::Secondary),
        button_auto(theme, "Scroll to end", ButtonVariant::Secondary),
    ]);
    template::page(
        theme,
        PageId::ScrollView,
        PageSpec::new(
            preview,
            labels::SCROLL_VIEW.to_owned(),
            playground,
            "scroll_view_stateful(theme, height, &state, content)".to_owned(),
            &[
                "Arrows — page the focused scrollbar thumb",
                "Space — jump to the top",
            ],
        ),
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// Nested horizontal and vertical splits, both draggable.
fn split_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    let inner = (m.content_w - theme.space_lg * 2.0).max(140.0);
    let left = pane(theme, "Left pane");
    let top = pane(theme, "Top pane");
    let bottom = pane(theme, "Bottom pane");
    let nested = split_pane(
        theme,
        SplitOrientation::Vertical,
        labels::SPLIT_INNER,
        &catalog.split_inner,
        top,
        bottom,
        cx.state_of(labels::SPLIT_INNER),
    )
    .h(SPLIT_H - theme.space_sm);
    let demo = split_pane(
        theme,
        SplitOrientation::Horizontal,
        labels::SPLIT_OUTER,
        &catalog.split_outer,
        left,
        nested,
        cx.state_of(labels::SPLIT_OUTER),
    )
    .h(SPLIT_H);
    let preview = col()
        .gap(theme.space_md)
        .child(col().h(SPLIT_H).w(inner).overflow(Overflow::Hidden).child(demo))
        .child(stage::prop(
            theme,
            "Outer",
            &format!("{:.0}%", catalog.split_outer.ratio() * 100.0),
        ))
        .child(stage::prop(
            theme,
            "Inner",
            &format!("{:.0}%", catalog.split_inner.ratio() * 100.0),
        ))
        .child(stage::caption(
            theme,
            "Drag either handle, or focus one and step it with the arrow keys. Home and End pin the \
             split to its bounds.",
        ));
    let playground = stage::chip_row(vec![
        button_auto(theme, "Split 25%", ButtonVariant::Secondary),
        button_auto(theme, "Split 50%", ButtonVariant::Secondary),
        button_auto(theme, "Split 75%", ButtonVariant::Secondary),
    ]);
    template::page(
        theme,
        PageId::SplitPane,
        PageSpec::new(
            preview,
            labels::SPLIT_OUTER.to_owned(),
            playground,
            format!(
                "split_pane(theme, Horizontal, \"Outer split\", &state, left, right, ..)\n// outer: {:.0}%",
                catalog.split_outer.ratio() * 100.0
            ),
            &[
                "Arrows — step the focused handle",
                "Home / End — pin to bounds",
            ],
        ),
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// A pane body with a caption. Panes carry an explicit height and tint
/// so the nested split reads as four surfaces instead of collapsing
/// onto its labels.
fn pane(theme: &Theme, title: &str) -> El {
    col()
        .flex_grow(1.0)
        .p(theme.space_sm)
        .gap(theme.space_xs)
        .bg(theme.input_bg)
        .radius(theme.radius_sm)
        .overflow(Overflow::Hidden)
        .child(
            text(title)
                .font_size(theme.font_sm)
                .fg(theme.text_secondary)
                .text_wrap(false),
        )
}

/// Background work reporting through the wakeup channel (thread native,
/// timers in the browser — see `platform::worker_capability`).
fn worker_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    let width = (m.content_w - theme.space_lg * 2.0).max(80.0);
    let running = catalog.worker.running;
    let state = if running {
        InteractionState::IDLE.disable()
    } else {
        cx.state_of(labels::START_WORKER)
    };
    let trigger = button_styled(theme, labels::START_WORKER, ButtonVariant::Primary, state);
    let status = if catalog.worker.running {
        "running"
    } else if catalog.worker.finished {
        "finished"
    } else {
        "idle"
    };
    let preview = col()
        .gap(theme.space_md)
        .child(zelo_kit::progress(theme, catalog.worker.fraction(), width))
        .child(stage::prop(
            theme,
            "Progress",
            &format!("{} of {}", catalog.worker.done, catalog.worker.total),
        ))
        .child(stage::prop(theme, "Status", status))
        .child(stage::caption(
            theme,
            if super::super::platform::worker_capability()
                == super::super::platform::WorkerCapability::Thread
            {
                "The worker is a real std::thread: it reports through Cx::wakeup_sender, the platform \
                 waker wakes the sleeping loop, and App::on_message folds each message in. Nothing \
                 polls, so an idle catalog wakes the CPU zero times."
            } else {
                "Threads are unavailable in the browser, so this demo drives the same steps with \
                 cx.after timers instead of std::thread::spawn (which would panic on wasm). \
                 App::on_message folds each message in exactly as on native."
            },
        ));
    let playground = row().align(AlignItems::Start).child(trigger);
    let percent = format!("{}%", (catalog.worker.fraction() * 100.0).round() as i32);
    template::page(
        theme,
        PageId::Worker,
        PageSpec::new(
            preview,
            percent,
            playground,
            if super::super::platform::worker_capability()
                == super::super::platform::WorkerCapability::Thread
            {
                "std::thread::spawn(move || sender.send(CatalogJob::Finished))".to_owned()
            } else {
                "cx.after(step_delay, CatalogJob::Progress { done, total })".to_owned()
            },
            &["Enter / Space on Start worker — run the demo to completion"],
        ),
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// A disclosure whose collapsed body unmounts entirely.
fn collapsible_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let preview = col()
        .gap(theme.space_md)
        .child(collapsible(
            theme,
            "More details",
            text("Collapsed bodies unmount entirely, so hidden content costs no nodes.")
                .font_size(theme.font_md)
                .fg(theme.text_secondary),
            catalog.stateful_collapsible,
            cx.state_of("Section More details"),
        ))
        .child(stage::prop(
            theme,
            "Expanded",
            stage::toggle_word(catalog.stateful_collapsible.is_open()),
        ));
    let playground = stage::chip_row(vec![button_auto(
        theme,
        "Toggle section",
        ButtonVariant::Secondary,
    )]);
    template::page(
        theme,
        PageId::Collapsible,
        PageSpec::new(
            preview,
            "Section More details".to_owned(),
            playground,
            format!(
                "collapsible(theme, \"More details\", body, state)\n// expanded: {}",
                catalog.stateful_collapsible.is_open()
            ),
            &["Enter / Space on the header — expand or collapse"],
        ),
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// Exclusive sections: opening one closes the others.
fn accordion_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let preview = col()
        .gap(theme.space_md)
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
        .child(stage::prop(
            theme,
            "Shipping open",
            stage::toggle_word(catalog.stateful_accordion.is_open(0)),
        ));
    let playground = stage::chip_row(vec![
        button_auto(theme, "Open Shipping", ButtonVariant::Secondary),
        button_auto(theme, "Open Returns", ButtonVariant::Secondary),
    ]);
    template::page(
        theme,
        PageId::Accordion,
        PageSpec::new(
            preview,
            "Section Shipping".to_owned(),
            playground,
            "accordion(theme, sections, &state, |i| state_of(i))".to_owned(),
            &["Enter / Space on a header — open it (closing the others)"],
        ),
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}
