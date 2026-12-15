//! Declarative (`*_auto`) variants of the controls in [`super::controls`]:
//! hover/press/focus paint through interaction styles resolved at
//! emission, so transitions repaint one node instead of rebuilding the
//! view. Palettes match the styled counterparts exactly (parity tests
//! below mount both shapes and compare).

use zelo_core::{AlignItems, Color, FontWeight, IconKind, SemanticRole};

use super::controls::{
    BOX_RADIUS, BOX_SIZE, DOT_SIZE, KNOB_INSET, KNOB_SIZE, SWITCH_WIDTH, THUMB_SIZE,
    TRACK_THICKNESS, knob,
};
use super::toggle::toggle_knob_el;
use crate::{El, Theme};

/// State-free pill toggle: hover/press/focus paint declaratively (see
/// [`super::controls::button_auto`]), so transitions never rebuild the view. Matches
/// [`super::toggle::toggle`]'s palette exactly, knob included (B6).
#[must_use]
#[track_caller]
pub fn toggle_auto(theme: &Theme, label: &str, on: bool, enabled: bool) -> El {
    let (bg, fg, border) = if !enabled {
        (
            theme.surface,
            theme.text_muted,
            (theme.border_hairline, theme.border),
        )
    } else if on {
        (
            theme.accent,
            theme.accent_text,
            (theme.border_hairline, theme.accent),
        )
    } else {
        (
            theme.surface,
            theme.text_secondary,
            (theme.border_hairline, theme.border_strong),
        )
    };
    // Disabled controls paint no interaction fills: hover/active
    // pairings must stay on the rest fill or the muted disabled label
    // lands on the accent hover fill (Phase 7a gap G10, caught by the
    // reference app's contrast invariants).
    let (hover, active) = if !enabled {
        (theme.surface, theme.surface)
    } else if on {
        (theme.accent_hover, theme.accent_active)
    } else {
        (theme.surface_hover, theme.surface_active)
    };
    let knob = toggle_knob_el(theme, on, enabled);
    // Label-less text part (see `toggle`): the root carries the label.
    let text_el = El::new()
        .role(SemanticRole::Text)
        .text_display(label)
        .font_size(theme.font_sm)
        .font_weight(FontWeight::Medium)
        .fg(fg)
        .text_wrap(false);
    let children = if on { [text_el, knob] } else { [knob, text_el] };
    crate::row()
        .role(SemanticRole::Switch)
        .focusable(enabled)
        .disabled(!enabled)
        .checked(on)
        .label(label)
        .align(AlignItems::Center)
        .gap(theme.space_sm)
        .px(theme.space_md, theme.space_sm - 2.0)
        .h(theme.row_h)
        .bg(bg)
        .hover_bg(hover)
        .active_bg(active)
        .focus_ring_width(theme.border_thick)
        .focus_ring_gap(theme.focus_gap)
        .focus_ring_color(theme.focus_ring)
        .border(border.0, border.1)
        .radius(theme.radius_full)
        .children(children)
}

/// State-free checkbox: the box (a part of the row control) carries the
/// declarative hover/press/focus styles and inherits the row's target
/// state at emission. Matches [`super::controls::checkbox`]'s palette exactly.
#[must_use]
#[track_caller]
pub fn checkbox_auto(theme: &Theme, label: &str, checked: bool, enabled: bool) -> El {
    // B5 mirror of the styled form: disabled keeps a visible box —
    // strong 2px edge unchecked, muted filled box + surface check when
    // checked.
    let (box_bg, mark, edge, hover_edge, edge_w) = if checked && enabled {
        (
            theme.accent,
            theme.accent_text,
            theme.accent,
            theme.accent,
            theme.border_hairline,
        )
    } else if checked {
        (
            theme.text_muted,
            theme.surface,
            theme.border_strong,
            theme.border_strong,
            theme.border_thick,
        )
    } else if enabled {
        (
            theme.input_bg,
            theme.text_muted,
            theme.border_strong,
            theme.accent,
            theme.border_hairline,
        )
    } else {
        (
            theme.input_bg,
            theme.text_muted,
            theme.border_strong,
            theme.border_strong,
            theme.border_thick,
        )
    };
    let (hover_bg, active_bg) = if checked && enabled {
        (theme.accent_hover, theme.accent_active)
    } else {
        (theme.surface_hover, theme.surface_active)
    };
    let mut box_el = El::new()
        .w(BOX_SIZE)
        .h(BOX_SIZE)
        .bg(box_bg)
        .hover_bg(hover_bg)
        .active_bg(active_bg)
        .hover_border_color(hover_edge)
        .focus_ring_width(theme.border_thick)
        .focus_ring_gap(theme.focus_gap)
        .focus_ring_color(theme.focus_ring)
        .border(edge_w, edge)
        .radius(BOX_RADIUS);
    if checked {
        box_el = box_el.fg(mark).icon(IconKind::Check);
    }
    let label_color = if enabled {
        theme.text
    } else {
        theme.text_muted
    };

    crate::row()
        .role(SemanticRole::Checkbox)
        .focusable(enabled)
        .disabled(!enabled)
        .checked(checked)
        .label(label)
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .h(theme.row_h_compact)
        .children([
            box_el,
            crate::text(label).font_size(theme.font_md).fg(label_color),
        ])
}

/// State-free radio: the ring carries the declarative border styles and
/// inherits the row's target state at emission. Matches [`super::controls::radio`].
#[must_use]
#[track_caller]
pub fn radio_auto(theme: &Theme, label: &str, selected: bool, enabled: bool) -> El {
    let ring = if !enabled {
        theme.border_strong
    } else if selected {
        theme.accent
    } else {
        theme.border_strong
    };
    let dot_color = if enabled {
        theme.accent
    } else {
        theme.text_muted
    };
    let mut ring_el = El::new()
        .w(BOX_SIZE)
        .h(BOX_SIZE)
        .border(theme.border_thick, ring)
        .hover_border_color(theme.accent)
        .active_border_color(theme.accent_active)
        .focus_ring_width(theme.border_thick)
        .focus_ring_gap(theme.focus_gap)
        .focus_ring_color(theme.focus_ring)
        .radius(theme.radius_full);
    if selected {
        let inset = (BOX_SIZE - DOT_SIZE) * 0.5;
        ring_el = ring_el.child(
            El::new()
                .w(DOT_SIZE)
                .h(DOT_SIZE)
                .at(inset, inset)
                .bg(dot_color)
                .radius(theme.radius_full),
        );
    }
    let label_color = if enabled {
        theme.text
    } else {
        theme.text_muted
    };

    crate::row()
        .role(SemanticRole::Radio)
        .focusable(enabled)
        .disabled(!enabled)
        .checked(selected)
        .label(label)
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .h(theme.row_h_compact)
        .children([
            ring_el,
            crate::text(label).font_size(theme.font_md).fg(label_color),
        ])
}

/// State-free switch: the track paints hover/press/focus declaratively;
/// `thumb` stays app state (typically a spring), so animating it still
/// rebuilds — only pointer transitions are free. Matches [`super::controls::switch`].
#[must_use]
#[track_caller]
pub fn switch_auto(theme: &Theme, label: &str, on: bool, thumb: f32, enabled: bool) -> El {
    let position = crate::el::finite_or_zero(thumb).clamp(0.0, 1.0);
    // B4/B5 mirror of the styled form: mid-grey off track, muted
    // disabled tracks, visible disabled knob.
    let track = if !enabled {
        if on {
            theme.text_muted
        } else {
            theme.surface_active
        }
    } else if on {
        theme.accent
    } else {
        theme.switch_off
    };
    // Disabled: no interaction fills (same G10 pattern as toggle_auto).
    let (hover, active) = if !enabled {
        (track, track)
    } else if on {
        (theme.accent_hover, theme.accent_active)
    } else {
        (theme.switch_off_hover, theme.switch_off_hover)
    };
    let border = if on && enabled {
        (theme.border_hairline, theme.accent)
    } else {
        (theme.border_hairline, theme.border_strong)
    };
    let knob_color = if enabled {
        knob(theme, on)
    } else if on {
        theme.surface
    } else {
        theme.text_muted
    };
    let travel = SWITCH_WIDTH - KNOB_SIZE - KNOB_INSET * 2.0;

    El::new()
        .role(SemanticRole::Switch)
        .focusable(enabled)
        .disabled(!enabled)
        .checked(on)
        .label(label)
        .w(SWITCH_WIDTH)
        .h(theme.row_h_compact)
        .bg(track)
        .hover_bg(hover)
        .active_bg(active)
        .focus_ring_width(theme.border_thick)
        .focus_ring_gap(theme.focus_gap)
        .focus_ring_color(theme.focus_ring)
        .border(border.0, border.1)
        .radius(theme.radius_full)
        .child(
            El::new()
                .w(KNOB_SIZE)
                .h(KNOB_SIZE)
                .at(KNOB_INSET, KNOB_INSET + position * travel)
                .bg(knob_color)
                .radius(theme.radius_full)
                .shadow(theme.shadow_sm),
        )
}

/// State-free slider: fill, thumb edge, focus ring, and the pressed halo
/// are declarative parts inheriting the lane's target state. The halo
/// always exists (transparent until pressed). Matches [`super::controls::slider`].
#[must_use]
#[track_caller]
pub fn slider_auto(theme: &Theme, label: &str, value: f32, width: f32, enabled: bool) -> El {
    let value = crate::el::finite_or_zero(value).clamp(0.0, 1.0);
    let inner = (width - THUMB_SIZE).max(1.0);
    let thumb_left = (inner * value).clamp(0.0, inner);
    let fill_rest = if enabled {
        theme.accent
    } else {
        theme.text_muted
    };
    let track_color = if enabled {
        theme.border
    } else {
        theme.surface_active
    };

    let lane = theme.row_h_compact;
    let half = (lane - TRACK_THICKNESS) * 0.5;
    let halo_left = thumb_left - (lane - THUMB_SIZE) * 0.5;
    El::new()
        .role(SemanticRole::Slider)
        .focusable(enabled)
        .disabled(!enabled)
        .numeric(f64::from(value), 0.0, 1.0)
        .label(label)
        .w(width)
        .h(theme.row_h_compact)
        .focus_ring_width(theme.border_thick)
        .focus_ring_gap(theme.focus_gap)
        .focus_ring_color(theme.focus_ring)
        .bg(Color::TRANSPARENT)
        .child(
            El::new()
                .w(lane)
                .h(lane)
                .at(0.0, halo_left.clamp(0.0, (width - lane).max(0.0)))
                .active_bg(theme.accent_subtle)
                .radius(theme.radius_full),
        )
        .child(
            El::new()
                .h(TRACK_THICKNESS)
                .w(width)
                .at(half, 0.0)
                .bg(track_color)
                .radius(theme.radius_full),
        )
        .child(
            El::new()
                .h(TRACK_THICKNESS)
                .w((thumb_left + THUMB_SIZE * 0.5).min(width))
                .at(half, 0.0)
                .bg(fill_rest)
                .hover_bg(theme.accent_hover)
                .active_bg(theme.accent_active)
                .radius(theme.radius_full),
        )
        .child(
            El::new()
                .w(THUMB_SIZE)
                .h(THUMB_SIZE)
                .at((lane - THUMB_SIZE) * 0.5, thumb_left)
                .bg(knob(theme, false))
                .border(theme.border_thick, fill_rest)
                .hover_border_color(theme.accent_hover)
                .active_border_color(theme.accent_active)
                .radius(theme.radius_full)
                .shadow(theme.shadow_sm),
        )
}

#[cfg(test)]
#[path = "controls_auto/tests.rs"]
mod tests;
