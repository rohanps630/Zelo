//! Overlay pages: Dialog, Toast, Menu, Tooltip, Popover, Drawer, and
//! Context Menu. Pages build triggers and describe the layer; the layer
//! itself mounts above the shell in `Catalog::top_layers`.

use zelo_core::{AlignItems, FontWeight, Overflow, SemanticRole};
use zelo_kit::{
    ButtonVariant, El, InteractionState, Theme, button_auto, button_styled, checkbox, col, row,
    text,
};

use super::super::metrics::Metrics;
use super::super::page::PageId;
use super::super::stage;
use super::super::template::{self, PageSpec};
use super::super::{Catalog, labels};
use crate::app::Cx;

pub(super) fn build(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, _m: &Metrics) -> El {
    match catalog.page() {
        PageId::Dialog => dialog_page(catalog, theme, cx),
        PageId::Toast => toast_page(catalog, theme, cx),
        PageId::Menu => menu_page(catalog, theme, cx),
        PageId::Tooltip => tooltip_page(catalog, theme, cx),
        PageId::Popover => popover_page(catalog, theme, cx),
        PageId::Drawer => drawer_page(catalog, theme, cx),
        PageId::ContextMenu => context_page(catalog, theme, cx),
        other => stage::header(theme, other),
    }
}

/// Shared playground for trigger pages: a disabled-preview checkbox.
fn disabled_playground(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    col().gap(theme.space_sm).child(checkbox(
        theme,
        labels::DISABLED_PREVIEW,
        catalog.pg_disabled,
        cx.state_of(labels::DISABLED_PREVIEW),
    ))
}

/// A modal layer with a scrim and a focus trap.
fn dialog_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let state = if catalog.pg_disabled {
        InteractionState::IDLE.disable()
    } else {
        cx.state_of(labels::OPEN_DIALOG)
    };
    let trigger = button_styled(theme, labels::OPEN_DIALOG, ButtonVariant::Primary, state);
    let preview = col()
        .gap(theme.space_md)
        .child(row().align(AlignItems::Start).child(trigger))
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
    template::page(
        theme,
        PageId::Dialog,
        PageSpec {
            preview,
            preview_label: labels::OPEN_DIALOG.to_owned(),
            playground: disabled_playground(catalog, theme, cx),
            states: template::trigger_states(theme, labels::OPEN_DIALOG, ButtonVariant::Primary),
            snippet: "dialog(theme, \"Delete 12 files?\", body, actions) // modal; traps Tab"
                .to_owned(),
            keyboard: &["Escape — dismiss", "Tab — cycle inside the dialog"],
        },
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// A non-blocking pill that never takes focus from the page.
fn toast_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let state = if catalog.pg_disabled {
        InteractionState::IDLE.disable()
    } else {
        cx.state_of(labels::SHOW_TOAST)
    };
    let trigger = button_styled(theme, labels::SHOW_TOAST, ButtonVariant::Primary, state);
    let preview = col()
        .gap(theme.space_md)
        .child(row().align(AlignItems::Start).child(trigger))
        .child(stage::caption(
            theme,
            "The toast floats above the page without a scrim, so the controls behind it keep \
             working. Its dismiss pill is a real button and a Tab stop.",
        ));
    let playground = col()
        .gap(theme.space_sm)
        .child(
            catalog
                .pg_toast
                .view_state(theme, cx.state_of(labels::TOAST_MSG)),
        )
        .child(checkbox(
            theme,
            labels::DISABLED_PREVIEW,
            catalog.pg_disabled,
            cx.state_of(labels::DISABLED_PREVIEW),
        ));
    template::page(
        theme,
        PageId::Toast,
        PageSpec {
            preview,
            preview_label: labels::SHOW_TOAST.to_owned(),
            playground,
            states: template::trigger_states(theme, labels::SHOW_TOAST, ButtonVariant::Primary),
            snippet: "toast(theme, message) // polite live region; never steals focus".to_owned(),
            keyboard: &["Tab — reach the dismiss pill while the toast is up"],
        },
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// An anchored command menu with shortcuts and disabled rows.
fn menu_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let state = if catalog.pg_disabled {
        InteractionState::IDLE.disable()
    } else {
        cx.state_of(labels::OPEN_MENU)
    };
    let trigger = button_styled(theme, labels::OPEN_MENU, ButtonVariant::Secondary, state)
        .expanded(catalog.menu_open);
    let preview = col()
        .gap(theme.space_md)
        .child(row().align(AlignItems::Start).child(trigger))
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
    template::page(
        theme,
        PageId::Menu,
        PageSpec {
            preview,
            preview_label: labels::OPEN_MENU.to_owned(),
            playground: disabled_playground(catalog, theme, cx),
            states: template::trigger_states(theme, labels::OPEN_MENU, ButtonVariant::Secondary),
            snippet: "menu(theme, &items, |label| state_of(label)) // anchored under the trigger"
                .to_owned(),
            keyboard: &["Escape — close", "Enter — run the focused command"],
        },
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// A hover hint clamped inside the window; hint copy is a playground prop.
fn tooltip_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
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
    let preview = col()
        .gap(theme.space_md)
        .child(row().align(AlignItems::Start).child(target))
        .child(stage::caption(
            theme,
            "The hint is an out-of-flow layer, so showing it never moves the page, and its left \
             edge is clamped so a narrow window never scrolls it off screen.",
        ));
    let playground = stage::chip_row(vec![
        button_auto(theme, "Short hint", ButtonVariant::Secondary),
        button_auto(theme, "Long hint", ButtonVariant::Secondary),
    ]);
    let _ = cx;
    template::page(
        theme,
        PageId::Tooltip,
        PageSpec::new(
            preview,
            labels::TOOLTIP_TARGET.to_owned(),
            playground,
            format!(
                "tooltip(theme, \"{}\", anchor_rect)",
                catalog.tooltip_hint_text
            ),
            &["Hover — show the hint (no keys; tooltips never take focus)"],
        ),
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// An anchored popover panel under its trigger.
fn popover_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let state = if catalog.pg_disabled {
        InteractionState::IDLE.disable()
    } else {
        cx.state_of(labels::OPEN_POPOVER)
    };
    let trigger = button_styled(theme, labels::OPEN_POPOVER, ButtonVariant::Secondary, state)
        .expanded(catalog.popover.is_open());
    let preview = col()
        .gap(theme.space_md)
        .child(row().align(AlignItems::Start).child(trigger))
        .child(stage::prop(
            theme,
            "Open",
            stage::toggle_word(catalog.popover.is_open()),
        ))
        .child(stage::caption(
            theme,
            "The panel floats under the trigger and is clamped inside the window; Escape, an \
             outside press, or its own Close action dismisses it.",
        ));
    template::page(
        theme,
        PageId::Popover,
        PageSpec {
            preview,
            preview_label: labels::OPEN_POPOVER.to_owned(),
            playground: disabled_playground(catalog, theme, cx),
            states: template::trigger_states(theme, labels::OPEN_POPOVER, ButtonVariant::Secondary),
            snippet: "popover(theme, trigger_bounds, &state, content)".to_owned(),
            keyboard: &["Escape — close the popover"],
        },
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// A slide-over drawer sheet.
fn drawer_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let state = if catalog.pg_disabled {
        InteractionState::IDLE.disable()
    } else {
        cx.state_of(labels::OPEN_DRAWER)
    };
    let trigger = button_styled(theme, labels::OPEN_DRAWER, ButtonVariant::Secondary, state)
        .expanded(catalog.drawer.is_open());
    let preview = col()
        .gap(theme.space_md)
        .child(row().align(AlignItems::Start).child(trigger))
        .child(stage::prop(
            theme,
            "Open",
            stage::toggle_word(catalog.drawer.is_open()),
        ))
        .child(stage::caption(
            theme,
            "A closed drawer mounts nothing. Open, it pins a panel to the left edge over a scrim; \
             Escape or the drawer's Close action dismisses it.",
        ));
    template::page(
        theme,
        PageId::Drawer,
        PageSpec {
            preview,
            preview_label: labels::OPEN_DRAWER.to_owned(),
            playground: disabled_playground(catalog, theme, cx),
            states: template::trigger_states(theme, labels::OPEN_DRAWER, ButtonVariant::Secondary),
            snippet: "drawer(theme, &state, body) // slide-over sheet".to_owned(),
            keyboard: &["Escape — close the drawer"],
        },
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// A context menu opened by right-click (or the playground button).
fn context_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>) -> El {
    let target = row()
        .h(44.0)
        .px(theme.space_md, 0.0)
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .bg(theme.surface_hover)
        .radius(theme.radius_sm)
        .overflow(Overflow::Hidden)
        .label(labels::CONTEXT_TARGET)
        .child(
            text("Right-click this target")
                .font_size(theme.font_sm)
                .font_weight(FontWeight::Medium)
                .fg(theme.text)
                .text_wrap(false),
        );
    let preview = col()
        .gap(theme.space_md)
        .child(row().align(AlignItems::Start).child(target))
        .child(stage::prop(
            theme,
            "Open",
            stage::toggle_word(catalog.context_menu.is_open()),
        ))
        .child(stage::caption(
            theme,
            "Right-clicking anywhere dispatches the pointer position to the app; the menu mounts \
             there, clamped to the window. Escape or choosing a row closes it.",
        ));
    let playground = col()
        .gap(theme.space_sm)
        .child(stage::chip_row(vec![button_auto(
            theme,
            labels::OPEN_CONTEXT,
            ButtonVariant::Secondary,
        )]))
        .child(checkbox(
            theme,
            labels::DISABLED_PREVIEW,
            catalog.pg_disabled,
            cx.state_of(labels::DISABLED_PREVIEW),
        ));
    template::page(
        theme,
        PageId::ContextMenu,
        PageSpec {
            preview,
            preview_label: labels::CONTEXT_TARGET.to_owned(),
            playground,
            states: template::trigger_states(theme, labels::OPEN_CONTEXT, ButtonVariant::Secondary),
            snippet: "context_menu(theme, &items, &state, |l| state_of(l))".to_owned(),
            keyboard: &["Right-click — open at the pointer", "Escape — close"],
        },
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}
