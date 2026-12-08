//! Input pages: Button, Toggle & Switch, and Checkbox & Radio.

use zelo_core::{AlignItems, FlexWrap};
use zelo_kit::{
    ButtonVariant, El, InteractionState, Theme, button_styled, card, checkbox, col, radio, row,
    switch, text, toggle,
};

use super::super::metrics::Metrics;
use super::super::page::PageId;
use super::super::stage;
use super::super::{Catalog, labels};
use crate::app::Cx;

pub(super) fn build(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, _m: &Metrics) -> El {
    match catalog.page() {
        PageId::Button => button_page(catalog, theme, cx),
        PageId::Toggles => toggles_page(catalog, theme, cx),
        PageId::Selection => selection_page(catalog, theme, cx),
        other => stage::header(theme, other),
    }
}

/// The four button variants over one activation reducer.
fn button_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let variants = stage::chip_row(vec![
        button_styled(
            theme,
            "Primary",
            ButtonVariant::Primary,
            cx.state_of("Primary"),
        ),
        button_styled(
            theme,
            "Secondary",
            ButtonVariant::Secondary,
            cx.state_of("Secondary"),
        ),
        button_styled(theme, "Ghost", ButtonVariant::Ghost, cx.state_of("Ghost")),
        button_styled(
            theme,
            "Disabled",
            ButtonVariant::Secondary,
            InteractionState::IDLE.disable(),
        ),
    ]);
    let body = col()
        .gap(theme.space_md)
        .child(variants)
        .child(
            text(format!("Clicked {} times", catalog.clicks()))
                .font_size(theme.font_md)
                .fg(theme.text),
        )
        .child(stage::caption(
            theme,
            "A release activates the control; Enter, Space, and an AccessKit click run the same \
             reducer. The disabled variant never takes hover, focus, or activation.",
        ));
    stage::page(theme, PageId::Button, [card(theme, "Variants", body)])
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
