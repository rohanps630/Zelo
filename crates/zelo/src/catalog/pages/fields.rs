//! Field pages: Slider, Range Slider, TextInput & Textarea, Number Input,
//! Select, Combobox, and Colour Picker — each on the shared template.

use zelo_core::AlignItems;
use zelo_kit::{
    ButtonVariant, El, InteractionState, TextEdit, Theme, button_auto, checkbox, col, field_with,
    number_input_styled, range_slider, row, select, slider, text,
};

use super::super::metrics::Metrics;
use super::super::page::PageId;
use super::super::stage;
use super::super::template::{self, PageSpec};
use super::super::{Catalog, labels};
use crate::app::Cx;

pub(super) fn build(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    match catalog.page() {
        PageId::Slider => slider_page(catalog, theme, cx, m),
        PageId::RangeSlider => range_page(catalog, theme, cx, m),
        PageId::TextFields => text_fields_page(catalog, theme, cx),
        PageId::NumberInput => number_page(catalog, theme, cx),
        PageId::Select => select_page(catalog, theme, cx),
        PageId::Combobox => combobox_page(catalog, theme, cx),
        PageId::ColorPicker => color_page(catalog, theme, cx, m),
        other => stage::header(theme, other),
    }
}

/// A draggable slider with a live numeric readout and preset playground.
fn slider_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    let width = (m.content_w - theme.space_lg * 2.0).max(80.0);
    let preview = col()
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
    let playground = stage::chip_row(vec![
        button_auto(theme, "Set 0%", ButtonVariant::Secondary),
        button_auto(theme, "Set 50%", ButtonVariant::Secondary),
        button_auto(theme, "Set 100%", ButtonVariant::Secondary),
    ]);
    let states = vec![
        (
            "Focused".to_owned(),
            slider(
                theme,
                &format!("{} · focused", labels::SLIDER),
                catalog.slider,
                width,
                InteractionState::IDLE.focus(),
            ),
        ),
        (
            "Disabled".to_owned(),
            slider(
                theme,
                &format!("{} · disabled", labels::SLIDER),
                catalog.slider,
                width,
                InteractionState::IDLE.disable(),
            ),
        ),
    ];
    template::page(
        theme,
        PageId::Slider,
        PageSpec {
            preview,
            preview_label: labels::SLIDER.to_owned(),
            playground,
            states,
            snippet: format!(
                "slider(theme, \"Volume\", {:.2}, width, state)",
                catalog.slider
            ),
            keyboard: &[
                "Arrows — step the focused slider",
                "Home / End — jump to the ends",
            ],
        },
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// A clamped, snapped range value driven by its state struct.
fn range_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    let width = (m.content_w - theme.space_lg * 2.0).max(80.0);
    let preview = col()
        .gap(theme.space_md)
        .child(range_slider(
            theme,
            labels::STATEFUL_RANGE,
            &catalog.stateful_range,
            width,
            cx.state_of(labels::STATEFUL_RANGE),
        ))
        .child(stage::prop(
            theme,
            "Value",
            &format!("{}", catalog.stateful_range.value()),
        ));
    let playground = stage::chip_row(vec![
        button_auto(theme, "Range 0", ButtonVariant::Secondary),
        button_auto(theme, "Range 40", ButtonVariant::Secondary),
        button_auto(theme, "Range 100", ButtonVariant::Secondary),
    ]);
    let states = vec![
        (
            "Focused".to_owned(),
            range_slider(
                theme,
                &format!("{} · focused", labels::STATEFUL_RANGE),
                &catalog.stateful_range,
                width,
                InteractionState::IDLE.focus(),
            ),
        ),
        (
            "Disabled".to_owned(),
            range_slider(
                theme,
                &format!("{} · disabled", labels::STATEFUL_RANGE),
                &catalog.stateful_range,
                width,
                InteractionState::IDLE.disable(),
            ),
        ),
    ];
    template::page(
        theme,
        PageId::RangeSlider,
        PageSpec {
            preview,
            preview_label: labels::STATEFUL_RANGE.to_owned(),
            playground,
            states,
            snippet: format!(
                "range_slider(theme, \"Range\", &state, width, state)\n// value: {}",
                catalog.stateful_range.value()
            ),
            keyboard: &["Arrows — step by 1", "Home / End — jump to min / max"],
        },
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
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
    let max140 = zelo_kit::max_len(140);
    let area_rules: Vec<&dyn Fn(&str) -> zelo_kit::FieldResult> = vec![&max140];
    let area_err = zelo_kit::first_error(catalog.area.text(), &area_rules);
    let area_status = area_err.map_or_else(
        || {
            text("Within the 140-character limit (max_len).")
                .font_size(theme.font_xs)
                .fg(theme.text_muted)
        },
        |error| text(error).font_size(theme.font_xs).fg(theme.danger),
    );
    let demo_email = TextEdit::single_line().with_placeholder("you@example.com");
    let demo_name = TextEdit::single_line().with_text("ab");
    let min3 = zelo_kit::min_len(3);
    let username_rules: Vec<&dyn Fn(&str) -> zelo_kit::FieldResult> = vec![&min3];
    let username_err = zelo_kit::first_error(demo_name.text(), &username_rules);
    let field_demo = col()
        .gap(theme.space_md)
        .child(stage::label(theme, "Field helper"))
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
            username_err.as_deref(),
        ))
        .child(stage::caption(
            theme,
            "field_with composes label + control + helper/error; validators are pure functions \
             in zelo-kit (required, min_len, email_basic, ...).",
        ));
    let preview = col()
        .gap(theme.space_md)
        .child(stage::label(theme, "TextInput"))
        .child(single)
        .child(
            text("Single line: Enter never inserts a newline.")
                .font_size(theme.font_xs)
                .fg(theme.text_muted),
        )
        .child(stage::label(theme, "Textarea"))
        .child(multi)
        .child(
            text("Multi line: Enter inserts a line, ArrowUp and ArrowDown keep the column.")
                .font_size(theme.font_xs)
                .fg(theme.text_muted),
        )
        .child(area_status)
        .child(field_demo)
        .child(stage::caption(
            theme,
            "Click to place the caret, drag to select, double click a word. Option+Arrow jumps by \
             word, Option+Backspace deletes one, and undo, redo, copy, cut, and paste all work.",
        ));
    let playground = stage::chip_row(vec![
        button_auto(theme, "Fill sample", ButtonVariant::Secondary),
        button_auto(theme, "Clear fields", ButtonVariant::Secondary),
    ]);
    template::page(
        theme,
        PageId::TextFields,
        PageSpec {
            preview,
            preview_label: labels::INPUT.to_owned(),
            playground,
            states: Vec::new(),
            snippet: "field_with(theme, \"Email\", true, edit.view_state(theme, state),\n    Some(\"We never share your address.\"), validator)"
                .to_owned(),
            keyboard: &[
                "Arrows / Option+Arrows — move by char / word",
                "Primary+Z / Primary+Shift+Z — undo / redo",
            ],
        },
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// A numeric field with steppers; presets set the value and sync the text.
fn number_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let preview = col()
        .gap(theme.space_md)
        .child(number_input_styled(
            theme,
            labels::STATEFUL_NUMBER,
            &catalog.stateful_number,
            &catalog.stateful_number_edit,
            cx.state_of(labels::STATEFUL_NUMBER),
            cx.state_of(&format!("{} decrease", labels::STATEFUL_NUMBER)),
            cx.state_of(&format!("{} increase", labels::STATEFUL_NUMBER)),
        ))
        .child(stage::prop(
            theme,
            "Value",
            &format!("{}", catalog.stateful_number.value()),
        ));
    let playground = stage::chip_row(vec![
        button_auto(theme, "Set quantity 0", ButtonVariant::Secondary),
        button_auto(theme, "Set quantity 2", ButtonVariant::Secondary),
        button_auto(theme, "Set quantity 9", ButtonVariant::Secondary),
    ]);
    template::page(
        theme,
        PageId::NumberInput,
        PageSpec::new(
            preview,
            labels::STATEFUL_NUMBER.to_owned(),
            playground,
            format!(
                "number_input_styled(theme, \"Quantity\", &state, &edit, ..)\n// value: {}",
                catalog.stateful_number.value()
            ),
            &[
                "Arrows / steppers — move by the step (1)",
                "Type — text syncs on commit",
            ],
        ),
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// An anchored select field that announces its expanded state.
fn select_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let selected = catalog
        .selected_option
        .map(|index| labels::SELECT_OPTIONS[index]);
    let trigger = selected.unwrap_or(labels::SELECT_PLACEHOLDER);
    let state = if catalog.pg_disabled {
        InteractionState::IDLE.disable()
    } else {
        cx.state_of(trigger)
    };
    let field =
        select(theme, labels::SELECT_PLACEHOLDER, selected, state).expanded(catalog.select_open);
    let preview = col()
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
    let playground = col()
        .gap(theme.space_sm)
        .child(stage::chip_row(vec![button_auto(
            theme,
            "Clear selection",
            ButtonVariant::Secondary,
        )]))
        .child(checkbox(
            theme,
            labels::DISABLED_PREVIEW,
            catalog.pg_disabled,
            cx.state_of(labels::DISABLED_PREVIEW),
        ));
    let states = vec![
        (
            "Focused".to_owned(),
            select(
                theme,
                "Choose an option · focused",
                None,
                InteractionState::IDLE.focus(),
            ),
        ),
        (
            "Disabled".to_owned(),
            select(
                theme,
                "Choose an option · disabled",
                None,
                InteractionState::IDLE.disable(),
            ),
        ),
    ];
    template::page(
        theme,
        PageId::Select,
        PageSpec {
            preview,
            preview_label: trigger.to_owned(),
            playground,
            states,
            snippet: format!("select(theme, \"Choose an option\", {:?}, state)", selected),
            keyboard: &["Enter / Space — open the panel", "Escape — close it"],
        },
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// A combobox: select field + in-flow option panel, playground chooses.
fn combobox_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let preview = col()
        .gap(theme.space_md)
        .child(zelo_kit::combobox_styled(
            theme,
            labels::STATEFUL_COMBO_PLACEHOLDER,
            &labels::STATEFUL_COMBO_OPTIONS,
            220.0,
            &catalog.stateful_combobox,
            cx.state_of(labels::STATEFUL_COMBO_PLACEHOLDER),
            |option| cx.state_of(option),
        ))
        .child(stage::prop(
            theme,
            "Selected",
            catalog
                .stateful_combobox
                .selected()
                .map_or("None", |index| labels::STATEFUL_COMBO_OPTIONS[index]),
        ))
        .child(stage::prop(
            theme,
            "Expanded",
            stage::toggle_word(catalog.stateful_combobox.is_open()),
        ));
    let chips: Vec<El> = labels::STATEFUL_COMBO_OPTIONS
        .iter()
        .map(|option| button_auto(theme, format!("Choose {option}"), ButtonVariant::Secondary))
        .collect();
    let playground = stage::chip_row(chips);
    template::page(
        theme,
        PageId::Combobox,
        PageSpec::new(
            preview,
            labels::STATEFUL_COMBO_PLACEHOLDER.to_owned(),
            playground,
            "combobox_styled(theme, \"Pick a framework\", &options, 220.0, &state, ..)".to_owned(),
            &[
                "Enter / Space — toggle the panel",
                "Arrows — move through options",
            ],
        ),
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// Hue/saturation/value editing with hue chips in the playground.
fn color_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    let width = (m.content_w - theme.space_lg * 2.0).max(80.0);
    let preview = col()
        .gap(theme.space_md)
        .child(zelo_kit::color_picker(
            theme,
            labels::STATEFUL_COLOR,
            &catalog.stateful_color,
            width,
            cx.state_of(labels::STATEFUL_COLOR),
        ))
        .child(stage::prop(
            theme,
            "Hue",
            &format!("{:.0}°", catalog.stateful_color.hue()),
        ));
    let playground = stage::chip_row(vec![
        button_auto(theme, "Hue 0", ButtonVariant::Secondary),
        button_auto(theme, "Hue 120", ButtonVariant::Secondary),
        button_auto(theme, "Hue 240", ButtonVariant::Secondary),
    ]);
    template::page(
        theme,
        PageId::ColorPicker,
        PageSpec::new(
            preview,
            labels::STATEFUL_COLOR.to_owned(),
            playground,
            format!(
                "color_picker(theme, \"Hue\", &state, width, state)\n// hue: {:.0}",
                catalog.stateful_color.hue()
            ),
            &["Arrows left/right — hue", "Arrows up/down — saturation"],
        ),
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}
