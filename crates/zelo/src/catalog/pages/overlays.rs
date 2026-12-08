//! Overlay pages: Dialog, Toast, Menu, and Tooltip.
//!
//! The pages build their triggers and describe the layer; the layer itself is
//! mounted above the whole shell by [`Catalog::top_layers`], so it can float over
//! the sidebar and stay clamped inside the window.
//!
//! [`Catalog::top_layers`]: crate::catalog::Catalog

use zelo_core::{AlignItems, FontWeight, SemanticRole};
use zelo_kit::{ButtonVariant, El, Theme, button_styled, card, col, row};

use super::super::metrics::Metrics;
use super::super::page::PageId;
use super::super::stage;
use super::super::{Catalog, labels};
use crate::app::Cx;

pub(super) fn build(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, _m: &Metrics) -> El {
    match catalog.page() {
        PageId::Dialog => dialog_page(catalog, theme, cx),
        PageId::Toast => toast_page(theme, cx),
        PageId::Menu => menu_page(catalog, theme, cx),
        PageId::Tooltip => tooltip_page(theme),
        other => stage::header(theme, other),
    }
}

/// A modal layer with a scrim and a focus trap.
fn dialog_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let trigger = button_styled(
        theme,
        labels::OPEN_DIALOG,
        ButtonVariant::Primary,
        cx.state_of(labels::OPEN_DIALOG),
    );
    let body = col()
        .gap(theme.space_md)
        .child(trigger)
        .child(stage::prop(
            theme,
            "Open",
            stage::toggle_word(catalog.dialog_open),
        ))
        .child(stage::caption(
            theme,
            "The scrim dims the page and absorbs presses, Tab cycles inside the dialog, and Escape \
             or a press on the scrim dismisses it. At 320px the card shrinks instead of clipping.",
        ));
    stage::page(theme, PageId::Dialog, [card(theme, "Dialog", body)])
}

/// A non-blocking pill that never takes focus from the page.
fn toast_page(theme: &Theme, cx: &Cx<'_>) -> El {
    let trigger = button_styled(
        theme,
        labels::SHOW_TOAST,
        ButtonVariant::Primary,
        cx.state_of(labels::SHOW_TOAST),
    );
    let body = col()
        .gap(theme.space_md)
        .child(trigger)
        .child(stage::caption(
            theme,
            "The toast floats above the page without a scrim, so the controls behind it keep \
             working. Its dismiss pill is a real button and a Tab stop.",
        ));
    stage::page(theme, PageId::Toast, [card(theme, "Toast", body)])
}

/// An anchored command menu with shortcuts and disabled rows.
fn menu_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let trigger = button_styled(
        theme,
        labels::OPEN_MENU,
        ButtonVariant::Secondary,
        cx.state_of(labels::OPEN_MENU),
    )
    .expanded(catalog.menu_open);
    let body = col()
        .gap(theme.space_md)
        .child(trigger)
        .child(stage::prop(
            theme,
            "Expanded",
            stage::toggle_word(catalog.menu_open),
        ))
        .child(stage::caption(
            theme,
            "Rows carry a shortcut hint, a divider, a destructive Delete, and a disabled Archive \
             that Tab never stops on. Choosing a command closes the menu and raises a toast.",
        ));
    stage::page(theme, PageId::Menu, [card(theme, "Menu", body)])
}

/// A hover hint clamped inside the window.
fn tooltip_page(theme: &Theme) -> El {
    let target = row()
        .h(28.0)
        .px(theme.space_md, 0.0)
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .bg(theme.surface_hover)
        .radius(theme.radius_sm)
        .label(labels::TOOLTIP_TARGET)
        .child(
            El::new()
                .role(SemanticRole::Text)
                .text_display("Hover this badge")
                .font_size(theme.font_sm)
                .font_weight(FontWeight::Medium)
                .fg(theme.text)
                .text_wrap(false),
        );
    let body = col()
        .gap(theme.space_md)
        .child(row().align(AlignItems::Start).child(target))
        .child(stage::caption(
            theme,
            "The hint is an out-of-flow layer, so showing it never moves the page, and its left \
             edge is clamped so a narrow window never scrolls it off screen.",
        ));
    stage::page(theme, PageId::Tooltip, [card(theme, "Tooltip", body)])
}
