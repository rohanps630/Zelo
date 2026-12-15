//! Checkbox and radio rows: selection controls sharing the box/ring
//! geometry constants from [`super::controls`] (pure-move extraction
//! from `controls.rs` for the per-file LOC ratchet, ADR 0011 stays).

use zelo_core::{AlignItems, IconKind, SemanticRole};

use super::controls::{BOX_RADIUS, BOX_SIZE, DOT_SIZE};
use crate::{El, InteractionState, Theme};

/// Checkbox with an 18px box, a crisp vector check mark, and a label.
#[must_use]
#[track_caller]
pub fn checkbox(theme: &Theme, label: &str, checked: bool, state: InteractionState) -> El {
    checkbox_core(theme, label, checked, super::PaintMode::Baked(state))
}

/// Shared checkbox body (ADR 0011): one structure, paint-mode decides
/// whether hover/press/focus are baked from a snapshot or declarative.
#[track_caller]
pub(crate) fn checkbox_core(
    theme: &Theme,
    label: &str,
    checked: bool,
    mode: super::PaintMode,
) -> El {
    // B5: disabled keeps a visible box — a 2px `border_strong` edge on
    // the input well when unchecked, and a muted *filled* box (strong
    // edge, surface check) when checked, never a floating check.
    let enabled = mode.enabled();
    let (box_bg, mark, border_w, border_color, hover_edge, hover_bg, active_bg) = match mode.baked()
    {
        Some(state) if !state.is_enabled() && checked => (
            theme.text_muted,
            theme.surface,
            theme.border_thick,
            theme.border_strong,
            theme.border_strong,
            theme.text_muted,
            theme.text_muted,
        ),
        Some(state) if !state.is_enabled() => (
            theme.input_bg,
            theme.text_muted,
            theme.border_thick,
            theme.border_strong,
            theme.border_strong,
            theme.input_bg,
            theme.input_bg,
        ),
        Some(state) if checked => {
            let fill = if state.is_pressed() {
                theme.accent_active
            } else if state.is_hovered() {
                theme.accent_hover
            } else {
                theme.accent
            };
            (
                fill,
                theme.accent_text,
                theme.border_hairline,
                theme.accent,
                theme.accent,
                fill,
                fill,
            )
        }
        Some(state) if state.is_pressed() => (
            theme.surface_active,
            theme.text_muted,
            theme.border_hairline,
            theme.border_strong,
            theme.border_strong,
            theme.surface_active,
            theme.surface_active,
        ),
        Some(state) if state.is_hovered() => (
            theme.surface_hover,
            theme.text_muted,
            theme.border_hairline,
            theme.accent,
            theme.accent,
            theme.surface_hover,
            theme.surface_hover,
        ),
        Some(_) => (
            theme.input_bg,
            theme.text_muted,
            theme.border_hairline,
            theme.border_strong,
            theme.accent,
            theme.surface_hover,
            theme.surface_active,
        ),
        None if checked && enabled => (
            theme.accent,
            theme.accent_text,
            theme.border_hairline,
            theme.accent,
            theme.accent,
            theme.accent_hover,
            theme.accent_active,
        ),
        None if checked => (
            theme.text_muted,
            theme.surface,
            theme.border_thick,
            theme.border_strong,
            theme.border_strong,
            theme.surface_hover,
            theme.surface_active,
        ),
        None if enabled => (
            theme.input_bg,
            theme.text_muted,
            theme.border_hairline,
            theme.border_strong,
            theme.accent,
            theme.surface_hover,
            theme.surface_active,
        ),
        None => (
            theme.input_bg,
            theme.text_muted,
            theme.border_thick,
            theme.border_strong,
            theme.border_strong,
            theme.surface_hover,
            theme.surface_active,
        ),
    };
    let mut box_el = El::new()
        .w(BOX_SIZE)
        .h(BOX_SIZE)
        .bg(box_bg)
        .border(border_w, border_color)
        .radius(BOX_RADIUS);
    match mode.baked() {
        Some(state) if state.is_focused() => {
            box_el = box_el
                .focus_ring_width(theme.border_thick)
                .focus_ring_gap(theme.focus_gap)
                .focus_ring_color(theme.focus_ring)
                .paint_focus_ring(true);
        }
        Some(_) => {}
        None => {
            box_el = box_el
                .hover_bg(hover_bg)
                .active_bg(active_bg)
                .hover_border_color(hover_edge)
                .focus_ring_width(theme.border_thick)
                .focus_ring_gap(theme.focus_gap)
                .focus_ring_color(theme.focus_ring);
        }
    }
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

/// Radio option with an 18px ring and a filled dot when selected.
#[must_use]
#[track_caller]
pub fn radio(theme: &Theme, label: &str, selected: bool, state: InteractionState) -> El {
    radio_core(theme, label, selected, super::PaintMode::Baked(state))
}

/// Shared radio body (ADR 0011).
#[track_caller]
pub(crate) fn radio_core(theme: &Theme, label: &str, selected: bool, mode: super::PaintMode) -> El {
    // B5: the disabled ring keeps the strong 2px edge (never the faint
    // `border` hairline tone); focus is the outer ring, not a recolour.
    let enabled = mode.enabled();
    let ring = match mode {
        super::PaintMode::Baked(state) if !state.is_enabled() => theme.border_strong,
        super::PaintMode::Baked(state) if state.is_pressed() => theme.accent_active,
        super::PaintMode::Baked(state) if selected || state.is_hovered() => theme.accent,
        super::PaintMode::Baked(_) => theme.border_strong,
        super::PaintMode::Auto(_) if !enabled => theme.border_strong,
        super::PaintMode::Auto(_) if selected => theme.accent,
        super::PaintMode::Auto(_) => theme.border_strong,
    };
    let dot_color = if enabled {
        theme.accent
    } else {
        theme.text_muted
    };
    let mut dot = El::new()
        .w(BOX_SIZE)
        .h(BOX_SIZE)
        .border(theme.border_thick, ring)
        .radius(theme.radius_full);
    match mode.baked() {
        Some(state) if state.is_focused() => {
            dot = dot
                .focus_ring_width(theme.border_thick)
                .focus_ring_gap(theme.focus_gap)
                .focus_ring_color(theme.focus_ring)
                .paint_focus_ring(true);
        }
        Some(_) => {}
        None => {
            dot = dot
                .hover_border_color(theme.accent)
                .active_border_color(theme.accent_active)
                .focus_ring_width(theme.border_thick)
                .focus_ring_gap(theme.focus_gap)
                .focus_ring_color(theme.focus_ring);
        }
    }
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
            dot,
            crate::text(label).font_size(theme.font_md).fg(label_color),
        ])
}
