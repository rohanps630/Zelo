//! Theme-aware container widgets: cards, tabs, scroll views, menus, dialogs, toasts.

use zelo_core::{AlignItems, Color, JustifyContent, Overflow, SemanticRole, TextAlign};

use crate::{El, Theme};

/// Surface card with an optional title.
#[must_use]
pub fn card(theme: &Theme, title: &str, body: El) -> El {
    let mut content = crate::col().gap(10.0);
    if !title.is_empty() {
        content = content.child(crate::text(title).font_size(15.0).fg(theme.text));
    }
    content
        .child(body)
        .p(theme.pad)
        .bg(theme.surface)
        .border(1.0, theme.border)
        .radius(theme.radius_md)
        .align(AlignItems::Stretch)
}

/// Tab strip; the selected tab is highlighted and the rest stay muted.
#[must_use]
pub fn tabs(theme: &Theme, labels: &[&str], selected: usize) -> El {
    let tabs: Vec<El> = labels
        .iter()
        .enumerate()
        .map(|(index, label)| {
            let active = index == selected;
            let (bg, fg) = if active {
                (theme.accent, theme.accent_text)
            } else {
                (Color::TRANSPARENT, theme.text_muted)
            };
            El::new()
                .role(SemanticRole::Button)
                .focusable(true)
                .label(*label)
                .text_display(label)
                .text_align(TextAlign::Center)
                .center_vertical(true)
                .px(12.0, 6.0)
                .h(30.0)
                .bg(bg)
                .fg(fg)
                .radius(theme.radius_sm)
        })
        .collect();
    crate::row()
        .gap(6.0)
        .align(AlignItems::Center)
        .children(tabs)
}

/// Vertical scroll view that clips its content to `height`.
#[must_use]
pub fn scroll_view(theme: &Theme, height: f32, content: El) -> El {
    crate::col()
        .h(height)
        .overflow(Overflow::Hidden)
        .bg(theme.surface)
        .border(1.0, theme.border)
        .radius(theme.radius_sm)
        .child(content)
}

/// Select field showing the current value (or a muted placeholder).
#[must_use]
pub fn select(theme: &Theme, placeholder: &str, selected: Option<&str>) -> El {
    let label = selected.unwrap_or(placeholder);
    let color = if selected.is_some() {
        theme.text
    } else {
        theme.text_muted
    };

    crate::row()
        .gap(8.0)
        .align(AlignItems::Center)
        .h(34.0)
        .px(10.0, 0.0)
        .bg(theme.surface)
        .border(1.0, theme.border)
        .radius(theme.radius_sm)
        .focusable(true)
        .label(label)
        .children([
            crate::text(label).font_size(13.0).fg(color).flex_grow(1.0),
            El::new()
                .w(12.0)
                .h(12.0)
                .fg(theme.text_muted)
                .icon(zelo_core::IconKind::ChevronDown),
        ])
}

/// Dropdown panel for a [`select`] field, mounted by the app as a top-layer overlay.
#[must_use]
pub fn select_menu(theme: &Theme, options: &[&str], selected: Option<&str>, width: f32) -> El {
    let items: Vec<El> = options
        .iter()
        .map(|option| {
            crate::text(*option)
                .role(SemanticRole::Button)
                .focusable(true)
                .font_size(13.0)
                .fg(theme.text)
                .px(10.0, 8.0)
                .h(30.0)
                .bg(if Some(*option) == selected {
                    theme.bg
                } else {
                    theme.surface
                })
        })
        .collect();
    crate::col()
        .w(width.max(120.0))
        .h(30.0 * options.len() as f32)
        .bg(theme.surface)
        .border(1.0, theme.border)
        .radius(theme.radius_sm)
        .children(items)
}

/// Modal dialog layer: a scrim plus a centered card with title, body, and actions.
#[must_use]
pub fn dialog(theme: &Theme, title: &str, body: El, actions: El) -> El {
    let scrim = Color::rgba(0, 0, 0, 120);
    let content = crate::col()
        .p(20.0)
        .gap(14.0)
        .w(360.0)
        .bg(theme.surface)
        .border(1.0, theme.border)
        .radius(theme.radius_md)
        .align(AlignItems::Stretch)
        .children([
            crate::text(title).font_size(17.0).fg(theme.text),
            body,
            crate::row()
                .gap(8.0)
                .justify(JustifyContent::End)
                .align(AlignItems::Center)
                .child(actions),
        ]);

    crate::col()
        .overlay()
        .center()
        .bg(scrim)
        .role(SemanticRole::Dialog)
        .label(title)
        .child(content)
}

/// Bottom-centered toast layer (non-blocking wrapper; clicking the pill dismisses it).
#[must_use]
pub fn toast(theme: &Theme, message: &str) -> El {
    crate::col()
        .overlay()
        .pointer_events(false)
        .justify(JustifyContent::End)
        .align(AlignItems::Center)
        .p(20.0)
        .children([crate::row()
            .role(SemanticRole::Button)
            .focusable(true)
            .label("Dismiss toast")
            .px(14.0, 8.0)
            .h(36.0)
            .bg(theme.surface)
            .border(1.0, theme.border)
            .radius(theme.radius_sm)
            .align(AlignItems::Center)
            .child(
                crate::text(message)
                    .font_size(13.0)
                    .fg(theme.text)
                    .text_align(TextAlign::Center),
            )])
}
