//! Compact, theme-aware control widgets with hover, press, focus, and disabled
//! states resolved from an [`InteractionState`] the app builds while it renders.

use zelo_core::{AlignItems, Color, FontWeight, IconKind, SemanticRole, TextAlign};

use crate::{El, InteractionState, Theme};

/// Visual weight of a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Ghost,
}

/// Knob colour that stays crisp on its track in both themes.
fn knob(theme: &Theme, on: bool) -> Color {
    if on {
        theme.accent_text
    } else if theme.dark {
        theme.text
    } else {
        theme.surface
    }
}

/// Button with a theme-aware variant plus hover, press, focus, and disabled states.
#[must_use]
pub fn button_styled(
    theme: &Theme,
    label: impl Into<String>,
    variant: ButtonVariant,
    state: InteractionState,
) -> El {
    let (rest, hover, active, rest_fg) = match variant {
        ButtonVariant::Primary => (
            theme.accent,
            theme.accent_hover,
            theme.accent_active,
            theme.accent_text,
        ),
        ButtonVariant::Secondary => (
            theme.surface,
            theme.surface_hover,
            theme.surface_active,
            theme.text,
        ),
        ButtonVariant::Ghost => (
            Color::TRANSPARENT,
            theme.surface_hover,
            theme.surface_active,
            theme.text_secondary,
        ),
    };
    let live_fg = if matches!(variant, ButtonVariant::Ghost) {
        theme.text
    } else {
        rest_fg
    };
    let (bg, fg) = if !state.is_enabled() {
        (theme.surface, theme.text_muted)
    } else if state.is_pressed() {
        (active, live_fg)
    } else if state.is_hovered() {
        (hover, live_fg)
    } else {
        (rest, rest_fg)
    };
    // Use high-contrast foreground text for Primary so the focus ring reads
    // clearly against both the accent fill and the surrounding card/canvas.
    let ring = if matches!(variant, ButtonVariant::Primary) {
        theme.text
    } else {
        theme.focus_ring
    };
    let border = if !state.is_enabled() {
        Some((1.0, theme.border))
    } else if state.is_focused() {
        Some((2.0, ring))
    } else if matches!(variant, ButtonVariant::Secondary) {
        let hairline = if state.is_hovered() {
            theme.border_strong
        } else {
            theme.border
        };
        Some((1.0, hairline))
    } else {
        None
    };

    let mut el = crate::button(label)
        .px(16.0, 8.0)
        .h(34.0)
        .bg(bg)
        .fg(fg)
        .font_size(13.0)
        .font_weight(FontWeight::Medium)
        .radius(theme.radius_sm)
        .focusable(state.is_enabled())
        .pointer_events(state.is_enabled())
        .disabled(!state.is_enabled());
    if let Some((width, color)) = border {
        el = el.border(width, color);
    }
    el
}

/// Pill toggle used as an on/off switch chip.
#[must_use]
pub fn toggle(theme: &Theme, label: &str, on: bool, state: InteractionState) -> El {
    let (bg, fg) = if !state.is_enabled() {
        (theme.surface, theme.text_muted)
    } else if on {
        let fill = if state.is_pressed() {
            theme.accent_active
        } else if state.is_hovered() {
            theme.accent_hover
        } else {
            theme.accent
        };
        (fill, theme.accent_text)
    } else {
        let fill = if state.is_pressed() {
            theme.surface_active
        } else if state.is_hovered() {
            theme.surface_hover
        } else {
            theme.surface
        };
        (fill, theme.text_secondary)
    };
    let border = if state.is_focused() {
        (2.0, theme.focus_ring)
    } else if on && state.is_enabled() {
        (1.0, theme.accent)
    } else {
        (1.0, theme.border)
    };

    El::new()
        .role(SemanticRole::Switch)
        .focusable(state.is_enabled())
        .disabled(!state.is_enabled())
        .checked(on)
        .label(label)
        .text_display(label)
        .text_align(TextAlign::Center)
        .center_vertical(true)
        .px(12.0, 6.0)
        .h(28.0)
        .bg(bg)
        .fg(fg)
        .font_size(12.0)
        .font_weight(FontWeight::Medium)
        .border(border.0, border.1)
        .radius(999.0)
}

/// Checkbox with an 18px box, a crisp vector check mark, and a label.
#[must_use]
pub fn checkbox(theme: &Theme, label: &str, checked: bool, state: InteractionState) -> El {
    let (box_bg, mark) = if !state.is_enabled() {
        (theme.input_bg, theme.text_muted)
    } else if checked {
        let fill = if state.is_pressed() {
            theme.accent_active
        } else if state.is_hovered() {
            theme.accent_hover
        } else {
            theme.accent
        };
        (fill, theme.accent_text)
    } else if state.is_hovered() {
        (theme.surface_hover, theme.text_muted)
    } else {
        (theme.input_bg, theme.text_muted)
    };
    let border = if state.is_focused() {
        (2.0, theme.focus_ring)
    } else if checked {
        let edge = if state.is_enabled() {
            theme.accent
        } else {
            theme.border
        };
        (1.0, edge)
    } else if state.is_hovered() {
        (1.0, theme.accent)
    } else {
        (1.0, theme.border_strong)
    };

    let mut box_el = El::new()
        .w(18.0)
        .h(18.0)
        .bg(box_bg)
        .border(border.0, border.1)
        .radius(5.0);
    if checked {
        box_el = box_el.fg(mark).icon(IconKind::Check);
    }
    let label_color = if state.is_enabled() {
        theme.text
    } else {
        theme.text_muted
    };

    crate::row()
        .role(SemanticRole::Checkbox)
        .focusable(state.is_enabled())
        .disabled(!state.is_enabled())
        .checked(checked)
        .label(label)
        .gap(8.0)
        .align(AlignItems::Center)
        .h(24.0)
        .children([box_el, crate::text(label).font_size(13.0).fg(label_color)])
}

/// Radio option with an 18px ring and a filled dot when selected.
#[must_use]
pub fn radio(theme: &Theme, label: &str, selected: bool, state: InteractionState) -> El {
    let ring = if !state.is_enabled() {
        theme.border
    } else if state.is_focused() {
        theme.focus_ring
    } else if selected || state.is_hovered() {
        theme.accent
    } else {
        theme.border_strong
    };
    let dot_color = if state.is_enabled() {
        theme.accent
    } else {
        theme.text_muted
    };
    let mut dot = El::new().w(18.0).h(18.0).border(2.0, ring).radius(999.0);
    if selected {
        dot = dot.child(
            El::new()
                .w(8.0)
                .h(8.0)
                .at(5.0, 5.0)
                .bg(dot_color)
                .radius(999.0),
        );
    }
    let label_color = if state.is_enabled() {
        theme.text
    } else {
        theme.text_muted
    };

    crate::row()
        .role(SemanticRole::Radio)
        .focusable(state.is_enabled())
        .disabled(!state.is_enabled())
        .checked(selected)
        .label(label)
        .gap(8.0)
        .align(AlignItems::Center)
        .h(24.0)
        .children([dot, crate::text(label).font_size(13.0).fg(label_color)])
}

/// Switch: `thumb` is the 0..=1 spring position of the knob on a 42x24 pill.
#[must_use]
pub fn switch(theme: &Theme, label: &str, on: bool, thumb: f32, state: InteractionState) -> El {
    let position = thumb.clamp(0.0, 1.0);
    let track = if !state.is_enabled() {
        theme.surface_active
    } else if on {
        if state.is_pressed() {
            theme.accent_active
        } else if state.is_hovered() {
            theme.accent_hover
        } else {
            theme.accent
        }
    } else if state.is_pressed() {
        theme.surface_active
    } else if state.is_hovered() {
        theme.surface_hover
    } else {
        theme.input_bg
    };
    let border = if state.is_focused() {
        (2.0, theme.focus_ring)
    } else if on && state.is_enabled() {
        (1.0, theme.accent)
    } else {
        (1.0, theme.border_strong)
    };

    El::new()
        .role(SemanticRole::Switch)
        .focusable(state.is_enabled())
        .disabled(!state.is_enabled())
        .checked(on)
        .label(label)
        .w(42.0)
        .h(24.0)
        .bg(track)
        .border(border.0, border.1)
        .radius(999.0)
        .child(
            El::new()
                .w(18.0)
                .h(18.0)
                .at(3.0, 3.0 + position * 18.0)
                .bg(knob(theme, on && state.is_enabled()))
                .radius(999.0)
                .shadow(theme.shadow_sm),
        )
}

/// Slider with a recessed 5px track, an accent fill, and a 16px thumb.
///
/// While the thumb is held it grows a soft accent halo, and a focused slider
/// draws its ring on the thumb instead of around the whole lane.
#[must_use]
pub fn slider(theme: &Theme, value: f32, width: f32, state: InteractionState) -> El {
    let value = value.clamp(0.0, 1.0);
    let inner = (width - 16.0).max(1.0);
    let thumb_left = (inner * value).clamp(0.0, inner);
    let fill = if !state.is_enabled() {
        theme.text_muted
    } else if state.is_pressed() {
        theme.accent_active
    } else {
        theme.accent
    };
    let track = if state.is_enabled() {
        theme.border
    } else {
        theme.surface_active
    };
    let thumb_edge = if state.is_focused() {
        theme.focus_ring
    } else {
        fill
    };

    let mut el = El::new()
        .role(SemanticRole::Slider)
        .focusable(state.is_enabled())
        .disabled(!state.is_enabled())
        .numeric(f64::from(value), 0.0, 1.0)
        .label("Slider")
        .w(width)
        .h(24.0)
        .bg(Color::TRANSPARENT);
    if state.is_pressed() {
        el = el.child(
            El::new()
                .w(24.0)
                .h(24.0)
                .at(0.0, (thumb_left - 4.0).clamp(0.0, (width - 24.0).max(0.0)))
                .bg(theme.accent_subtle)
                .radius(999.0),
        );
    }
    el.child(
        El::new()
            .h(5.0)
            .w(width)
            .at(9.5, 0.0)
            .bg(track)
            .radius(999.0),
    )
    .child(
        El::new()
            .h(5.0)
            .w((thumb_left + 8.0).min(width))
            .at(9.5, 0.0)
            .bg(fill)
            .radius(999.0),
    )
    .child(
        El::new()
            .w(16.0)
            .h(16.0)
            .at(4.0, thumb_left)
            .bg(knob(theme, false))
            .border(2.0, thumb_edge)
            .radius(999.0)
            .shadow(theme.shadow_sm),
    )
}

/// Progress bar with a recessed track and a right-aligned percentage caption.
#[must_use]
pub fn progress(theme: &Theme, value: f32, width: f32) -> El {
    let value = value.clamp(0.0, 1.0);
    let percent = (value * 100.0).round() as i32;
    crate::col().gap(6.0).w(width).children([
        El::new()
            .h(6.0)
            .w(width)
            .bg(theme.border)
            .radius(999.0)
            .child(
                El::new()
                    .h(6.0)
                    .w(width * value)
                    .bg(theme.accent)
                    .radius(999.0),
            ),
        crate::text(format!("{percent}%"))
            .font_size(11.0)
            .font_weight(FontWeight::Medium)
            .fg(theme.text_secondary)
            .text_align(TextAlign::End)
            .w(width),
    ])
}

/// Small status pill: accent reads as informational, neutral as idle.
#[must_use]
pub fn badge(theme: &Theme, label: &str, accent: bool) -> El {
    let (bg, fg) = if accent {
        (theme.accent_subtle, theme.accent)
    } else {
        (theme.surface_hover, theme.text_secondary)
    };
    crate::text(label)
        .font_size(11.0)
        .font_weight(FontWeight::Medium)
        .fg(fg)
        .text_align(TextAlign::Center)
        .center_vertical(true)
        .px(8.0, 3.0)
        .h(20.0)
        .bg(bg)
        .radius(999.0)
}
