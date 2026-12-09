//! Input pages: Button, Toggle & Switch, and Checkbox & Radio.

use zelo_core::{AlignItems, FlexWrap};
use zelo_kit::{
    ButtonVariant, El, InteractionState, Theme, button_auto, button_styled, card, checkbox, col,
    radio, row, switch, text, toggle,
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

    let chips: Vec<El> = BUTTON_VARIANT_NAMES
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let mut chip = button_auto(theme, *name, BUTTON_VARIANTS[index]);
            if catalog.btn_variant == index {
                chip = chip.border(theme.border_thick, theme.focus_ring);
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
    )
}

/// A pill toggle and the spring-animated switch beside it.
fn toggles_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let thumb = catalog.switch_spring.value;
    let controls = row()
        .gap(theme.space_lg)
        .align(AlignItems::Center)
        .wrap(FlexWrap::Wrap)
        .children([
            toggle(theme, "Toggle", catalog.toggle_on, cx.state_of("Toggle")),
            row()
                .gap(theme.space_sm)
                .align(AlignItems::Center)
                .child(switch(
                    theme,
                    "Switch",
                    catalog.switch_on,
                    thumb,
                    cx.state_of("Switch"),
                ))
                .child(
                    text(stage::toggle_word(catalog.switch_on))
                        .font_size(theme.font_sm)
                        .fg(theme.text_secondary),
                ),
        ]);
    let body = col()
        .gap(theme.space_md)
        .child(controls)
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
             loop goes fully idle once it settles.",
        ));
    stage::page(
        theme,
        PageId::Toggles,
        [card(theme, "Toggle & Switch", body)],
    )
}

/// A checkbox, a radio group, and a disabled sample.
fn selection_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let checks = col()
        .gap(theme.space_xs)
        .child(checkbox(
            theme,
            "Checkbox",
            catalog.checked,
            cx.state_of("Checkbox"),
        ))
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
    let body = col()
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
    stage::page(
        theme,
        PageId::Selection,
        [card(theme, "Checkbox & Radio", body)],
    )
}
