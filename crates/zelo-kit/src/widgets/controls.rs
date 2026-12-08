//! Compact, theme-aware control widgets built from the chained `El` API.

use zelo_core::{AlignItems, Color, SemanticRole, TextAlign};

use crate::{El, Theme};

/// Visual weight of a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Ghost,
}

/// Button with a theme-aware variant and disabled state.
#[must_use]
pub fn button_styled(
    theme: &Theme,
    label: impl Into<String>,
    variant: ButtonVariant,
    enabled: bool,
) -> El {
    let (bg, fg, border) = match variant {
        ButtonVariant::Primary => (theme.accent, theme.accent_text, None),
        ButtonVariant::Secondary => (theme.surface, theme.text, Some(theme.border)),
        ButtonVariant::Ghost => (Color::TRANSPARENT, theme.text, None),
    };
    let (bg, fg) = if enabled {
        (bg, fg)
    } else {
        (theme.surface, theme.text_muted)
    };
    let mut el = crate::button(label)
        .px(16.0, 8.0)
        .h(34.0)
        .bg(bg)
        .fg(fg)
        .radius(theme.radius_sm)
        .focusable(enabled);
    if let Some(border) = border {
        el = el.border(1.0, border);
    }
    el
}

/// Pill toggle used as an on/off switch chip.
#[must_use]
pub fn toggle(theme: &Theme, label: &str, on: bool) -> El {
    let (bg, fg) = if on {
        (theme.accent, theme.accent_text)
    } else {
        (theme.surface, theme.text_muted)
    };
    El::new()
        .role(SemanticRole::Button)
        .focusable(true)
        .label(label)
        .text_display(label)
        .text_align(TextAlign::Center)
        .center_vertical(true)
        .px(12.0, 6.0)
        .h(28.0)
        .bg(bg)
        .fg(fg)
        .border(1.0, theme.border)
        .radius(999.0)
}

/// Checkbox with a square mark and a label.
#[must_use]
pub fn checkbox(theme: &Theme, label: &str, checked: bool) -> El {
    let fill = if checked { theme.accent } else { theme.surface };
    let mark = if checked {
        theme.accent_text
    } else {
        theme.text_muted
    };
    let mut box_el = El::new()
        .w(18.0)
        .h(18.0)
        .bg(fill)
        .fg(mark)
        .border(1.0, theme.border)
        .radius(4.0);
    if checked {
        box_el = box_el.icon(zelo_core::IconKind::Check);
    }
    crate::row()
        .role(SemanticRole::Button)
        .focusable(true)
        .label(label)
        .gap(8.0)
        .align(AlignItems::Center)
        .h(24.0)
        .children([box_el, crate::text(label).font_size(13.0).fg(theme.text)])
}

/// Radio option with a round mark and a label.
#[must_use]
pub fn radio(theme: &Theme, label: &str, selected: bool) -> El {
    let ring = if selected { theme.accent } else { theme.border };
    let mut dot = El::new().w(18.0).h(18.0).border(2.0, ring).radius(999.0);
    if selected {
        dot = dot.child(
            El::new()
                .w(8.0)
                .h(8.0)
                .at(5.0, 5.0)
                .bg(theme.accent)
                .radius(999.0),
        );
    }
    crate::row()
        .role(SemanticRole::Button)
        .focusable(true)
        .label(label)
        .gap(8.0)
        .align(AlignItems::Center)
        .h(24.0)
        .children([dot, crate::text(label).font_size(13.0).fg(theme.text)])
}

/// Spring-animated switch: `thumb` is the 0..=1 spring position of the knob.
#[must_use]
pub fn switch(theme: &Theme, on: bool, thumb: f32) -> El {
    let position = thumb.clamp(0.0, 1.0);
    let track = if on { theme.accent } else { theme.border };
    let knob_left = 3.0 + position * 20.0;
    El::new()
        .role(SemanticRole::Button)
        .focusable(true)
        .label(if on { "On" } else { "Off" })
        .w(44.0)
        .h(24.0)
        .bg(track)
        .radius(999.0)
        .child(
            El::new()
                .w(18.0)
                .h(18.0)
                .at(3.0, knob_left)
                .bg(theme.surface)
                .radius(999.0),
        )
}

/// Slider track with a filled portion and a knob; `value` is clamped to 0..=1.
#[must_use]
pub fn slider(theme: &Theme, value: f32, width: f32) -> El {
    let value = value.clamp(0.0, 1.0);
    let inner = (width - 16.0).max(1.0);
    let thumb_left = (inner * value).clamp(0.0, inner);
    El::new()
        .role(SemanticRole::Button)
        .focusable(true)
        .label("Slider")
        .w(width)
        .h(24.0)
        .bg(Color::TRANSPARENT)
        .child(
            El::new()
                .h(6.0)
                .w(width)
                .at(9.0, 0.0)
                .bg(theme.border)
                .radius(999.0),
        )
        .child(
            El::new()
                .h(6.0)
                .w((thumb_left + 8.0).min(width))
                .at(9.0, 0.0)
                .bg(theme.accent)
                .radius(999.0),
        )
        .child(
            El::new()
                .w(16.0)
                .h(16.0)
                .at(4.0, thumb_left)
                .bg(theme.surface)
                .border(2.0, theme.accent)
                .radius(999.0),
        )
}

/// Progress bar with a filled portion and a percentage caption.
#[must_use]
pub fn progress(theme: &Theme, value: f32, width: f32) -> El {
    let value = value.clamp(0.0, 1.0);
    crate::col().gap(6.0).w(width).children([
        El::new()
            .h(8.0)
            .w(width)
            .bg(theme.surface)
            .border(1.0, theme.border)
            .radius(999.0)
            .child(
                El::new()
                    .h(6.0)
                    .w((width - 2.0).max(1.0) * value)
                    .at(0.0, 0.0)
                    .bg(theme.accent)
                    .radius(999.0),
            ),
        crate::text(format!("{}%", (value * 100.0).round() as i32))
            .font_size(11.0)
            .fg(theme.text_muted),
    ])
}

/// Small status pill.
#[must_use]
pub fn badge(theme: &Theme, label: &str, accent: bool) -> El {
    let (bg, fg) = if accent {
        (theme.accent, theme.accent_text)
    } else {
        (theme.surface, theme.text_muted)
    };
    crate::text(label)
        .font_size(11.0)
        .fg(fg)
        .text_align(TextAlign::Center)
        .center_vertical(true)
        .px(8.0, 3.0)
        .h(20.0)
        .bg(bg)
        .radius(999.0)
}
