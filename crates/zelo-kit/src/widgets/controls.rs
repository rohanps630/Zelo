//! Compact, theme-aware control widgets with hover, press, focus, and disabled
//! states resolved from an [`InteractionState`] the app builds while it renders.

use zelo_core::{AlignItems, Color, FontWeight, IconKind, SemanticRole, TextAlign};

use crate::{El, InteractionState, Theme};

/// Height of a standard button, tall enough for a comfortable pointer target.
/// Height of a pill toggle and of a text field row.
const ROW_HEIGHT: f32 = 28.0;
/// Height of a checkbox, radio, and switch row.
const CONTROL_ROW_HEIGHT: f32 = 24.0;
/// Side of a checkbox box and of a radio ring.
const BOX_SIZE: f32 = 18.0;
/// Corner of a checkbox box, one pixel tighter than a small radius.
const BOX_RADIUS: f32 = 5.0;
/// Diameter of the dot inside a selected radio.
const DOT_SIZE: f32 = 8.0;
/// Width and height of a switch track.
const SWITCH_WIDTH: f32 = 42.0;
/// Diameter of a switch knob.
const KNOB_SIZE: f32 = 18.0;
/// Inset of a switch knob from its track edge.
const KNOB_INSET: f32 = 3.0;
/// Diameter of a slider thumb.
const THUMB_SIZE: f32 = 16.0;
/// Thickness of a slider track and of a progress bar.
const TRACK_THICKNESS: f32 = 5.0;
/// Height of a progress bar's caption.
const CAPTION_HEIGHT: f32 = 6.0;
/// Height of a status badge.
const BADGE_HEIGHT: f32 = 20.0;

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
    // Primary rings in `accent_text`, not `focus_ring`: on dark the ring
    // colour *is* the accent fill (invisible), and `theme.text` measures
    // only 2.2:1 against accent. `accent_text` is the on-accent foreground
    // by construction (dark navy / white), clearing 3:1 on every fill —
    // asserted in `theme::tests::focus_ring_meets_non_text_contrast...`.
    let ring = if matches!(variant, ButtonVariant::Primary) {
        theme.accent_text
    } else {
        theme.focus_ring
    };
    // Tactile response mirroring `button_auto`: hover and press thicken
    // the border in the ring colour on top of the fill step.
    let border = if !state.is_enabled() {
        Some((theme.border_hairline, theme.border))
    } else if state.is_focused() || state.is_pressed() {
        Some((theme.border_thick, ring))
    } else if state.is_hovered() {
        let hover_ring = if matches!(variant, ButtonVariant::Primary) {
            ring
        } else {
            theme.border_strong
        };
        Some((theme.border_thick, hover_ring))
    } else if matches!(variant, ButtonVariant::Secondary) {
        Some((theme.border_hairline, theme.border))
    } else {
        None
    };

    let mut el = crate::button(label)
        .px(theme.space_lg, theme.space_sm)
        .h(theme.control_h)
        .bg(bg)
        .fg(fg)
        .font_size(theme.font_md)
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

/// State-free button: hover/press/focus paint through declarative interaction
/// styles resolved at emission, so transitions repaint this node only —
/// no `view()` rebuild — provided the app's view never reads interaction
/// state (see `Cx::state_of`). Matches `button_styled`'s palette exactly.
#[must_use]
pub fn button_auto(theme: &Theme, label: impl Into<String>, variant: ButtonVariant) -> El {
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
    let ring = if matches!(variant, ButtonVariant::Primary) {
        theme.accent_text
    } else {
        theme.focus_ring
    };
    // Tactile response: hover and press thicken the border (in the ring
    // colour) on top of the fill step, so a click reads at a glance and
    // at arm's length — a fill-only nudge was effectively invisible.
    let mut el = crate::button(label)
        .px(theme.space_lg, theme.space_sm)
        .h(theme.control_h)
        .bg(rest)
        .fg(rest_fg)
        .hover_bg(hover)
        .hover_fg(live_fg)
        .hover_border_width(theme.border_thick)
        .hover_border_color(ring)
        .active_bg(active)
        .active_fg(live_fg)
        .active_border_width(theme.border_thick)
        .active_border_color(ring)
        .focus_border_width(theme.border_thick)
        .focus_border_color(ring)
        .font_size(theme.font_md)
        .font_weight(FontWeight::Medium)
        .radius(theme.radius_sm);
    if matches!(variant, ButtonVariant::Secondary) {
        el = el.border(theme.border_hairline, theme.border);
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
        (theme.border_thick, theme.focus_ring)
    } else if on && state.is_enabled() {
        (theme.border_hairline, theme.accent)
    } else {
        (theme.border_hairline, theme.border)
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
        .px(theme.space_md, theme.space_sm - 2.0)
        .h(ROW_HEIGHT)
        .bg(bg)
        .fg(fg)
        .font_size(theme.font_sm)
        .font_weight(FontWeight::Medium)
        .border(border.0, border.1)
        .radius(theme.radius_full)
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
    } else if state.is_pressed() {
        (theme.surface_active, theme.text_muted)
    } else if state.is_hovered() {
        (theme.surface_hover, theme.text_muted)
    } else {
        (theme.input_bg, theme.text_muted)
    };
    let border = if state.is_focused() {
        (theme.border_thick, theme.focus_ring)
    } else if checked {
        let edge = if state.is_enabled() {
            theme.accent
        } else {
            theme.border
        };
        (theme.border_hairline, edge)
    } else if state.is_hovered() {
        (theme.border_hairline, theme.accent)
    } else {
        (theme.border_hairline, theme.border_strong)
    };

    let mut box_el = El::new()
        .w(BOX_SIZE)
        .h(BOX_SIZE)
        .bg(box_bg)
        .border(border.0, border.1)
        .radius(BOX_RADIUS);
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
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .h(CONTROL_ROW_HEIGHT)
        .children([
            box_el,
            crate::text(label).font_size(theme.font_md).fg(label_color),
        ])
}

/// Radio option with an 18px ring and a filled dot when selected.
#[must_use]
pub fn radio(theme: &Theme, label: &str, selected: bool, state: InteractionState) -> El {
    let ring = if !state.is_enabled() {
        theme.border
    } else if state.is_focused() {
        theme.focus_ring
    } else if state.is_pressed() {
        theme.accent_active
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
    let mut dot = El::new()
        .w(BOX_SIZE)
        .h(BOX_SIZE)
        .border(theme.border_thick, ring)
        .radius(theme.radius_full);
    if selected {
        let inset = (BOX_SIZE - DOT_SIZE) * 0.5;
        dot = dot.child(
            El::new()
                .w(DOT_SIZE)
                .h(DOT_SIZE)
                .at(inset, inset)
                .bg(dot_color)
                .radius(theme.radius_full),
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
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .h(CONTROL_ROW_HEIGHT)
        .children([
            dot,
            crate::text(label).font_size(theme.font_md).fg(label_color),
        ])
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
        (theme.border_thick, theme.focus_ring)
    } else if on && state.is_enabled() {
        (theme.border_hairline, theme.accent)
    } else {
        (theme.border_hairline, theme.border_strong)
    };
    let travel = SWITCH_WIDTH - KNOB_SIZE - KNOB_INSET * 2.0;

    El::new()
        .role(SemanticRole::Switch)
        .focusable(state.is_enabled())
        .disabled(!state.is_enabled())
        .checked(on)
        .label(label)
        .w(SWITCH_WIDTH)
        .h(CONTROL_ROW_HEIGHT)
        .bg(track)
        .border(border.0, border.1)
        .radius(theme.radius_full)
        .child(
            El::new()
                .w(KNOB_SIZE)
                .h(KNOB_SIZE)
                .at(KNOB_INSET, KNOB_INSET + position * travel)
                .bg(knob(theme, on && state.is_enabled()))
                .radius(theme.radius_full)
                .shadow(theme.shadow_sm),
        )
}

/// Slider with a recessed 5px track, an accent fill, and a 16px thumb.
///
/// While the thumb is held it grows a soft accent halo, and a focused slider
/// draws its ring on the thumb instead of around the whole lane. `label` names
/// the control for assistive technology and for the app's own `state_of(..)`.
#[must_use]
pub fn slider(theme: &Theme, label: &str, value: f32, width: f32, state: InteractionState) -> El {
    let value = value.clamp(0.0, 1.0);
    let inner = (width - THUMB_SIZE).max(1.0);
    let thumb_left = (inner * value).clamp(0.0, inner);
    let fill = if !state.is_enabled() {
        theme.text_muted
    } else if state.is_pressed() {
        theme.accent_active
    } else if state.is_hovered() {
        theme.accent_hover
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
        .label(label)
        .w(width)
        .h(CONTROL_ROW_HEIGHT)
        .bg(Color::TRANSPARENT);
    let half = (CONTROL_ROW_HEIGHT - TRACK_THICKNESS) * 0.5;
    let halo = thumb_left - (CONTROL_ROW_HEIGHT - THUMB_SIZE) * 0.5;
    if state.is_pressed() {
        el = el.child(
            El::new()
                .w(CONTROL_ROW_HEIGHT)
                .h(CONTROL_ROW_HEIGHT)
                .at(0.0, halo.clamp(0.0, (width - CONTROL_ROW_HEIGHT).max(0.0)))
                .bg(theme.accent_subtle)
                .radius(theme.radius_full),
        );
    }
    el.child(
        El::new()
            .h(TRACK_THICKNESS)
            .w(width)
            .at(half, 0.0)
            .bg(track)
            .radius(theme.radius_full),
    )
    .child(
        El::new()
            .h(TRACK_THICKNESS)
            .w((thumb_left + THUMB_SIZE * 0.5).min(width))
            .at(half, 0.0)
            .bg(fill)
            .radius(theme.radius_full),
    )
    .child(
        El::new()
            .w(THUMB_SIZE)
            .h(THUMB_SIZE)
            .at((CONTROL_ROW_HEIGHT - THUMB_SIZE) * 0.5, thumb_left)
            .bg(knob(theme, false))
            .border(theme.border_thick, thumb_edge)
            .radius(theme.radius_full)
            .shadow(theme.shadow_sm),
    )
}

/// Progress bar with a recessed track and a right-aligned percentage caption.
#[must_use]
pub fn progress(theme: &Theme, value: f32, width: f32) -> El {
    let value = value.clamp(0.0, 1.0);
    let percent = (value * 100.0).round() as i32;
    let caption = (TRACK_THICKNESS * 1.2).max(4.0);
    crate::col().gap(theme.space_sm).w(width).children([
        El::new()
            .role(SemanticRole::ProgressBar)
            .numeric(f64::from(value), 0.0, 1.0)
            .h(caption)
            .w(width)
            .bg(theme.border)
            .radius(theme.radius_full)
            .child(
                El::new()
                    .h(caption)
                    .w(width * value)
                    .bg(theme.accent)
                    .radius(theme.radius_full),
            ),
        crate::text(format!("{percent}%"))
            .font_size(theme.font_xs)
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
        .font_size(theme.font_xs)
        .font_weight(FontWeight::Medium)
        .fg(fg)
        .text_align(TextAlign::Center)
        .center_vertical(true)
        .px(theme.space_sm, CAPTION_HEIGHT * 0.5)
        .h(BADGE_HEIGHT)
        .bg(bg)
        .radius(theme.radius_full)
}
