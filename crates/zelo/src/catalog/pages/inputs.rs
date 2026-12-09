//! Input pages: Button, Toggle & Switch, and Checkbox & Radio.

use zelo_core::{AlignItems, FlexWrap};
use zelo_kit::{
    ButtonVariant, El, InteractionState, Theme, button_auto, button_styled, checkbox, col, radio,
    row, switch, text, toggle,
};

use super::super::metrics::Metrics;
use super::super::page::PageId;
use super::super::stage;
use super::super::template::{self, PageSpec};
use super::super::{BUTTON_VARIANT_NAMES, BUTTON_VARIANTS, Catalog, labels};
use crate::app::Cx;

pub(super) fn build(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, _m: &Metrics) -> El {
    match catalog.page() {
        PageId::Button => button_page(catalog, theme, cx),
        PageId::Toggles => toggles_page(catalog, theme, cx),
        PageId::Selection => selection_page(catalog, theme, cx),
        other => stage::header(theme, other),
    }
}

/// The Button page on the shared template: variant, label, and disabled
/// playground props drive one `button_auto` preview, generated snippet,
/// and states strip. All styling is declarative, so hovering rebuilds
/// nothing on this page.
fn button_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let label = catalog.button_preview_label();
    let variant = BUTTON_VARIANTS[catalog.btn_variant.min(BUTTON_VARIANTS.len() - 1)];
    let mut preview = button_auto(theme, label.clone(), variant);
    if catalog.btn_disabled {
        preview = preview.disabled(true);
    }
    let preview = row()
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .child(preview)
        .child(
            text(format!("Clicked {} times", catalog.clicks()))
                .font_size(theme.font_md)
                .fg(theme.text_secondary),
        );

    // All chips neutral; the selected one fills with the accent (the
    // chip's own variant would make "Primary" look selected forever).
    let chips: Vec<El> = BUTTON_VARIANT_NAMES
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let mut chip = button_auto(theme, *name, ButtonVariant::Secondary);
            if catalog.btn_variant == index {
                chip = chip.bg(theme.accent).fg(theme.accent_text);
            }
            chip
        })
        .collect();
    let playground = col()
        .gap(theme.space_md)
        .child(stage::label(theme, "Variant"))
        .child(stage::chip_row(chips))
        .child(stage::label(theme, "Label"))
        .child(
            catalog
                .btn_text
                .view_state(theme, cx.state_of(labels::BUTTON_TEXT_FIELD)),
        )
        .child(checkbox(
            theme,
            labels::DISABLED_PREVIEW,
            catalog.btn_disabled,
            cx.state_of(labels::DISABLED_PREVIEW),
        ));

    // Declarative state copies; the template captions each one. Labels
    // carry a suffix so they never collide with the live preview.
    let states: Vec<(String, El)> = vec![
        (
            "Default".to_owned(),
            button_styled(
                theme,
                format!("{label} · default"),
                variant,
                InteractionState::IDLE,
            ),
        ),
        (
            "Hovered".to_owned(),
            button_styled(
                theme,
                format!("{label} · hovered"),
                variant,
                InteractionState::IDLE.hover(),
            ),
        ),
        (
            "Focused".to_owned(),
            button_styled(
                theme,
                format!("{label} · focused"),
                variant,
                InteractionState::IDLE.focus(),
            ),
        ),
        (
            "Disabled".to_owned(),
            // Labelled exactly `Disabled`: the headless tab-stop test
            // looks this node up to prove disabled controls never focus.
            button_styled(
                theme,
                "Disabled",
                ButtonVariant::Secondary,
                InteractionState::IDLE.disable(),
            ),
        ),
    ];

    template::page(
        theme,
        PageId::Button,
        PageSpec {
            preview,
            preview_label: label,
            playground,
            states,
            snippet: catalog.button_snippet(),
            keyboard: &[
                "Enter / Space — activate (same reducer as a pointer release)",
                "Tab — move through the playground, preview, and panels",
            ],
        },
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// A pill toggle and the spring-animated switch beside it.
///
/// The switch preview is the catalog's one labelled state-reading demo:
/// its thumb is spring-driven from interaction state, so this page is the
/// single exception allowed to rebuild on hover (see the design doc).
fn toggles_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let thumb = catalog.switch_spring.value;
    let disabled = catalog.pg_disabled;
    let toggle_state = if disabled {
        InteractionState::IDLE.disable()
    } else {
        cx.state_of("Toggle")
    };
    let switch_state = if disabled {
        InteractionState::IDLE.disable()
    } else {
        cx.state_of("Switch")
    };
    let preview = col()
        .gap(theme.space_md)
        .child(
            row()
                .gap(theme.space_lg)
                .align(AlignItems::Center)
                .wrap(FlexWrap::Wrap)
                .children([
                    toggle(theme, "Toggle", catalog.toggle_on, toggle_state),
                    row()
                        .gap(theme.space_sm)
                        .align(AlignItems::Center)
                        .child(switch(
                            theme,
                            "Switch",
                            catalog.switch_on,
                            thumb,
                            switch_state,
                        ))
                        .child(
                            text(stage::toggle_word(catalog.switch_on))
                                .font_size(theme.font_sm)
                                .fg(theme.text_secondary),
                        ),
                ]),
        )
        .child(stage::prop(
            theme,
            "Pill",
            stage::toggle_word(catalog.toggle_on),
        ))
        .child(stage::prop(
            theme,
            "Switch",
            stage::toggle_word(catalog.switch_on),
        ))
        .child(stage::prop(theme, "Thumb", &format!("{thumb:.2}")))
        .child(stage::caption(
            theme,
            "Space or Enter flips either control; the switch thumb springs to rest and the frame \
             loop goes fully idle once it settles. This page reads interaction state for the \
             spring thumb — the one labelled exception to the zero-rebuild-on-hover rule.",
        ));
    let playground = col()
        .gap(theme.space_sm)
        .child(stage::chip_row(vec![
            button_auto(theme, "Both on", ButtonVariant::Secondary),
            button_auto(theme, "Both off", ButtonVariant::Secondary),
        ]))
        .child(checkbox(
            theme,
            labels::DISABLED_PREVIEW,
            disabled,
            cx.state_of(labels::DISABLED_PREVIEW),
        ));
    let states = vec![
        (
            "Toggle focused".to_owned(),
            toggle(
                theme,
                "Toggle · focused",
                catalog.toggle_on,
                InteractionState::IDLE.focus(),
            ),
        ),
        (
            "Toggle disabled".to_owned(),
            toggle(
                theme,
                "Toggle · disabled",
                catalog.toggle_on,
                InteractionState::IDLE.disable(),
            ),
        ),
        (
            "Switch focused".to_owned(),
            switch(
                theme,
                "Switch · focused",
                catalog.switch_on,
                thumb,
                InteractionState::IDLE.focus(),
            ),
        ),
    ];
    template::page(
        theme,
        PageId::Toggles,
        PageSpec {
            preview,
            preview_label: "Toggle".to_owned(),
            playground,
            states,
            snippet: format!("toggle(theme, \"Toggle\", {}, state)", catalog.toggle_on),
            keyboard: &[
                "Space / Enter — flip the focused toggle or switch",
                "Tab — reach the playground chips and checkbox",
            ],
        },
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// A checkbox, a radio group, and a disabled sample.
fn selection_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let disabled = catalog.pg_disabled;
    let main_state = if disabled {
        InteractionState::IDLE.disable()
    } else {
        cx.state_of("Checkbox")
    };
    let checks = col()
        .gap(theme.space_xs)
        .child(checkbox(theme, "Checkbox", catalog.checked, main_state))
        .child(checkbox(
            theme,
            "Disabled option",
            false,
            InteractionState::IDLE.disable(),
        ));
    let radios = col()
        .gap(theme.space_xs)
        .child(stage::label(theme, "Radio group"))
        .children(
            labels::RADIOS
                .into_iter()
                .enumerate()
                .map(|(index, label)| {
                    radio(theme, label, catalog.radio == index, cx.state_of(label))
                }),
        );
    let preview = col()
        .gap(theme.space_md)
        .child(checks)
        .child(radios)
        .child(stage::prop(
            theme,
            "Checked",
            stage::toggle_word(catalog.checked),
        ))
        .child(stage::prop(
            theme,
            "Selected",
            labels::RADIOS[catalog.radio.min(labels::RADIOS.len() - 1)],
        ))
        .child(stage::caption(
            theme,
            "Each option announces its checked state, and the disabled sample is skipped by Tab.",
        ));
    let playground = col()
        .gap(theme.space_sm)
        .child(stage::chip_row(vec![button_auto(
            theme,
            "Select Radio C",
            ButtonVariant::Secondary,
        )]))
        .child(checkbox(
            theme,
            labels::DISABLED_PREVIEW,
            disabled,
            cx.state_of(labels::DISABLED_PREVIEW),
        ));
    let states = vec![
        (
            "Checkbox focused".to_owned(),
            checkbox(
                theme,
                "Checkbox · focused",
                catalog.checked,
                InteractionState::IDLE.focus(),
            ),
        ),
        (
            "Checkbox disabled".to_owned(),
            checkbox(
                theme,
                "Checkbox · disabled",
                catalog.checked,
                InteractionState::IDLE.disable(),
            ),
        ),
        (
            "Radio focused".to_owned(),
            radio(
                theme,
                "Radio A · focused",
                catalog.radio == 0,
                InteractionState::IDLE.focus(),
            ),
        ),
    ];
    template::page(
        theme,
        PageId::Selection,
        PageSpec {
            preview,
            preview_label: "Checkbox".to_owned(),
            playground,
            states,
            snippet: format!("checkbox(theme, \"Checkbox\", {}, state)", catalog.checked),
            keyboard: &[
                "Space — toggle the focused checkbox",
                "Arrows — move within the radio group",
            ],
        },
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}
