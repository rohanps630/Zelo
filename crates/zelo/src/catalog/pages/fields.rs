//! Field pages: Slider, TextInput & Textarea, and Select.

use zelo_core::AlignItems;
use zelo_kit::{
    El, InteractionState, TextEdit, Theme, card, col, field_with, row, select, slider, text,
};

use super::super::metrics::Metrics;
use super::super::page::PageId;
use super::super::stage;
use super::super::{Catalog, labels};
use crate::app::Cx;

pub(super) fn build(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    match catalog.page() {
        PageId::Slider => slider_page(catalog, theme, cx, m),
        PageId::TextFields => text_fields_page(catalog, theme, cx),
        PageId::Select => select_page(catalog, theme, cx),
        other => stage::header(theme, other),
    }
}

/// A draggable slider with a live numeric readout.
fn slider_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    let width = (m.content_w - theme.space_lg * 2.0).max(80.0);
    let body = col()
        .gap(theme.space_md)
        .child(slider(
            theme,
            labels::SLIDER,
            catalog.slider,
            width,
            cx.state_of(labels::SLIDER),
        ))
        .child(stage::prop(
            theme,
            "Value",
            &format!("{:.0}%", catalog.slider * 100.0),
        ))
        .child(stage::caption(
            theme,
            "Drag the thumb, or focus it and use ArrowLeft, ArrowRight, Home, and End. Space resets \
             the value to the middle of its range.",
        ));
    stage::page(theme, PageId::Slider, [card(theme, "Slider", body)])
}

/// Single-line and multi-line editing, with live character counts.
fn text_fields_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let input = catalog.input.view_state(theme, cx.state_of(labels::INPUT));
    let area = catalog.area.view_state(theme, cx.state_of(labels::AREA));
    let single = col().gap(theme.space_sm).child(input).child(stage::prop(
        theme,
        "Characters",
        &format!("{}", catalog.input.text().chars().count()),
    ));
    let multi = col().gap(theme.space_sm).child(area).child(stage::prop(
        theme,
        "Lines",
        &format!("{}", catalog.area.text().lines().count().max(1)),
    ));
    let help = stage::caption(
        theme,
        "Click to place the caret, drag to select, double click a word. Option+Arrow jumps by word, \
         Option+Backspace deletes one, and undo, redo, copy, cut, and paste all work.",
    );
    let demo_email = TextEdit::single_line().with_placeholder("you@example.com");
    let demo_name = TextEdit::single_line().with_text("ab");
    let field_demo = card(
        theme,
        "Field helper",
        col()
            .gap(theme.space_md)
            .child(field_with(
                theme,
                "Email",
                true,
                demo_email.view_state(theme, InteractionState::IDLE),
                Some("We never share your address."),
                None,
            ))
            .child(field_with(
                theme,
                "Username",
                true,
                demo_name.view_state(theme, InteractionState::IDLE),
                None,
                Some("Use at least 3 characters."),
            ))
            .child(stage::caption(
                theme,
                "field_with composes label + control + helper/error; validators are pure                  functions in zelo-kit (required, min_len, email_basic, ...).",
            )),
    );
    stage::page(
        theme,
        PageId::TextFields,
        [
            card(
                theme,
                "TextInput",
                col().gap(theme.space_sm).child(single).child(
                    text("Single line: Enter never inserts a newline.")
                        .font_size(theme.font_xs)
                        .fg(theme.text_muted),
                ),
            ),
            card(
                theme,
                "Textarea",
                col().gap(theme.space_sm).child(multi).child(
                    text(
                        "Multi line: Enter inserts a line, ArrowUp and ArrowDown keep the column.",
                    )
                    .font_size(theme.font_xs)
                    .fg(theme.text_muted),
                ),
            ),
            field_demo,
            help,
        ],
    )
}

/// An anchored select field that announces its expanded state.
fn select_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let selected = catalog
        .selected_option
        .map(|index| labels::SELECT_OPTIONS[index]);
    let trigger = selected.unwrap_or(labels::SELECT_PLACEHOLDER);
    let field = select(
        theme,
        labels::SELECT_PLACEHOLDER,
        selected,
        cx.state_of(trigger),
    )
    .expanded(catalog.select_open);
    let body = col()
        .gap(theme.space_md)
        .child(row().align(AlignItems::Start).child(field))
        .child(stage::prop(theme, "Selected", selected.unwrap_or("None")))
        .child(stage::prop(
            theme,
            "Expanded",
            stage::toggle_word(catalog.select_open),
        ))
        .child(stage::caption(
            theme,
            "The panel is anchored under the field, clamped inside the window, and announces \
             whether it is expanded.",
        ));
    stage::page(theme, PageId::Select, [card(theme, "Select", body)])
}
