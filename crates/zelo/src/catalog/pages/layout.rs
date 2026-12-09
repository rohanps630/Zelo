//! Layout and runtime pages: Card & Tabs, ScrollView, SplitPane, and the worker
//! wakeup demo.

use zelo_core::{AlignItems, Overflow};
use zelo_kit::{
    ButtonVariant, El, InteractionState, SplitOrientation, Theme, button_styled, card, col, row,
    scrollbar_interactive, split_pane, tabs, text,
};

use super::super::metrics::Metrics;
use super::super::page::PageId;
use super::super::stage;
use super::super::state::scroll_content_height;
use super::super::{Catalog, SCROLL_ROW_H, SCROLL_ROWS, SCROLL_VIEW_H, labels};
use crate::app::Cx;

/// Height of the split-pane demo, tall enough for two nested panes.
const SPLIT_H: f32 = 200.0;

pub(super) fn build(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    match catalog.page() {
        PageId::Cards => cards_page(catalog, theme, cx),
        PageId::ScrollView => scroll_page(catalog, theme, cx, m),
        PageId::SplitPane => split_page(catalog, theme, cx, m),
        PageId::Worker => worker_page(catalog, theme, cx, m),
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
    let body = col()
        .gap(theme.space_md)
        .child(inner)
        .child(strip)
        .child(stage::prop(
            theme,
            "Tab",
            labels::TABS[catalog.tab.min(labels::TABS.len() - 1)],
        ));
    stage::page(theme, PageId::Cards, [card(theme, "Card & Tabs", body)])
}

/// A stateful scroll container with a draggable scrollbar thumb.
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
    let body = col()
        .gap(theme.space_md)
        .child(viewport)
        .child(stage::prop(
            theme,
            "Offset",
            &format!("{:.0}px", catalog.scroll_view.offset()),
        ))
        .child(stage::caption(
            theme,
            "Wheel over the well, drag the thumb, or focus the thumb and page with the arrow keys. \
             Space jumps back to the top.",
        ));
    stage::page(theme, PageId::ScrollView, [card(theme, "ScrollView", body)])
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
    );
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
    let body = col()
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
    stage::page(theme, PageId::SplitPane, [card(theme, "SplitPane", body)])
}

/// A pane body with a caption, sized by its split.
fn pane(theme: &Theme, title: &str) -> El {
    col()
        .p(theme.space_sm)
        .gap(theme.space_xs)
        .overflow(Overflow::Hidden)
        .child(
            text(title)
                .font_size(theme.font_xs)
                .fg(theme.text_secondary)
                .text_wrap(false),
        )
}

/// A real background thread reporting through the worker wakeup channel.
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
    let body = col()
        .gap(theme.space_md)
        .child(trigger)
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
    stage::page(theme, PageId::Worker, [card(theme, "Worker wakeup", body)])
}
