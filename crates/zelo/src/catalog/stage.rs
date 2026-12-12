//! Shared page scaffolding: headers, preview cards, property rows, and captions.
//!
//! Every catalog page is built from these pieces, so the whole catalog shares one
//! spacing rhythm and every page announces the same header structure: a title, a
//! one-line description, and the `AccessKit` roles and state it demonstrates.

use zelo_core::{AlignItems, FontWeight, SemanticRole, TextAlign};
use zelo_kit::{El, Theme, badge, col, row, text};

use crate::catalog::page::PageId;

/// Page header: title, description, and the accessibility badges.
pub(super) fn header(theme: &Theme, page: PageId) -> El {
    let badges: Vec<El> = page
        .access()
        .iter()
        .map(|role| badge(theme, role, false))
        .collect();
    col()
        .gap(theme.space_sm)
        .child(
            text(page.title())
                .role(SemanticRole::Heading)
                .font_size(theme.font_heading)
                .font_weight(FontWeight::Bold)
                .fg(theme.text),
        )
        .child(
            text(page.description())
                .font_size(theme.font_md)
                .fg(theme.text_secondary),
        )
        .child(
            row()
                .gap(theme.space_xs)
                .align(AlignItems::Center)
                .wrap(zelo_core::FlexWrap::Wrap)
                .child(
                    text("AccessKit")
                        .font_size(theme.font_xs)
                        .font_weight(FontWeight::Medium)
                        .fg(theme.text_muted),
                )
                .children(badges),
        )
}

/// Assembles a page from its header and the panels that follow it.
pub(super) fn page(theme: &Theme, id: PageId, body: impl IntoIterator<Item = El>) -> El {
    col().children([header(theme, id)]).children(body)
}

/// Muted caption pinned under a preview.
pub(super) fn caption(theme: &Theme, body: &str) -> El {
    text(body)
        .font_size(theme.font_xs)
        .fg(theme.text_muted)
        .text_align(TextAlign::Start)
}

/// Small section label above a group of controls.
pub(super) fn label(theme: &Theme, body: &str) -> El {
    text(body)
        .font_size(theme.font_xs)
        .font_weight(FontWeight::SemiBold)
        .fg(theme.text_secondary)
}

/// `Name  value` row used for live state readouts and metadata.
pub(super) fn prop(theme: &Theme, name: &str, value: &str) -> El {
    row()
        .gap(theme.space_sm)
        .align(AlignItems::Start)
        .child(
            text(name)
                .font_size(theme.font_sm)
                .fg(theme.text_muted)
                .w(112.0)
                .text_wrap(false),
        )
        .child(
            // State values (Role/Name/States/percent) are Regular
            // (fix-batch P1/A5): Medium here read as faux-bold labels.
            text(value)
                .font_size(theme.font_sm)
                .fg(theme.text)
                .flex_grow(1.0)
                .flex_shrink(1.0)
                .min_w(0.0),
        )
}

/// Row of chips that wraps onto extra lines on a narrow window.
/// Chips never shrink below their measured width, so a long label wraps
/// to the next line instead of squeezing its text out of the pill.
pub(super) fn chip_row(children: Vec<El>) -> El {
    row()
        .gap(8.0)
        .align(AlignItems::Center)
        .wrap(zelo_core::FlexWrap::Wrap)
        .children(
            children
                .into_iter()
                .map(|chip| chip.flex_shrink(0.0))
                .collect::<Vec<_>>(),
        )
}

/// The one-line value a state readout paints, e.g. `on` or `62%`.
pub(super) fn toggle_word(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}
