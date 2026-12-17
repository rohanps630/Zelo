//! The toggle pill (B6): label plus a knob whose position and glyph
//! state on/off beyond the fill colour alone. Extracted from
//! `controls` for the per-file LOC ratchet (pure move, Phase 3).

use zelo_core::{AlignItems, AlignSelf, Color, FontWeight, IconKind, SemanticRole};

use crate::{El, InteractionState, Theme};

/// Diameter of the toggle pill's knob (B6).
pub(super) const TOGGLE_KNOB: f32 = 14.0;

/// Knob fill, ink and optional glyph. The cue is shape + position, not
/// colour alone: a filled check at the trailing edge when on, a clean
/// hollow ring at the leading edge when off (no minus-circle clutter).
pub(super) fn toggle_knob(
    theme: &Theme,
    on: bool,
    enabled: bool,
) -> (Color, Color, Option<IconKind>) {
    if !enabled {
        return if on {
            (theme.text_muted, theme.surface, Some(IconKind::Check))
        } else {
            (Color::TRANSPARENT, theme.text_muted, None)
        };
    }
    if on {
        (theme.accent, theme.accent_text, Some(IconKind::Check))
    } else {
        (Color::TRANSPARENT, theme.text_muted, None)
    }
}

pub(super) fn toggle_knob_el(theme: &Theme, on: bool, enabled: bool) -> El {
    let (bg, ink, glyph) = toggle_knob(theme, on, enabled);
    let mut knob = El::new()
        .w(if glyph.is_some() { TOGGLE_KNOB } else { 8.0 })
        .h(if glyph.is_some() { TOGGLE_KNOB } else { 8.0 })
        .flex_shrink(0.0)
        .radius(theme.radius_full);
    if let Some(kind) = glyph {
        knob = knob.bg(bg).fg(ink).icon(kind);
    } else {
        knob = knob.bg(Color::TRANSPARENT).border(1.0, ink);
    }
    knob
}

/// Pill toggle used as an on/off switch chip: label plus a knob whose
/// position and glyph (check/minus) state on/off beyond the fill (B6).
#[must_use]
#[track_caller]
pub fn toggle(theme: &Theme, label: &str, on: bool, state: InteractionState) -> El {
    toggle_core(theme, label, on, super::PaintMode::Baked(state))
}

/// Shared toggle body (ADR 0011).
#[track_caller]
pub(crate) fn toggle_core(theme: &Theme, label: &str, on: bool, mode: super::PaintMode) -> El {
    let enabled = mode.enabled();
    let (bg, fg, hover, active) = match mode.baked() {
        Some(state) if !state.is_enabled() => (
            theme.surface,
            theme.text_muted,
            theme.surface,
            theme.surface,
        ),
        Some(state) if on => {
            let fill = if state.is_pressed() {
                theme.accent_subtle.over(theme.surface_active)
            } else if state.is_hovered() {
                theme.accent_subtle.over(theme.surface_hover)
            } else {
                theme.accent_subtle
            };
            (fill, theme.accent_on_subtle(), fill, fill)
        }
        Some(state) => {
            let fill = if state.is_pressed() {
                theme.surface_active
            } else if state.is_hovered() {
                theme.surface_hover
            } else {
                theme.surface
            };
            (fill, theme.text_secondary, fill, fill)
        }
        None if !enabled => (
            theme.surface,
            theme.text_muted,
            theme.surface,
            theme.surface,
        ),
        None if on => (
            theme.accent_subtle,
            theme.accent_on_subtle(),
            theme.accent_subtle.over(theme.surface_hover),
            theme.accent_subtle.over(theme.surface_active),
        ),
        None => (
            theme.surface,
            theme.text_secondary,
            theme.surface_hover,
            theme.surface_active,
        ),
    };
    let border = if on && enabled {
        (theme.border_hairline, theme.accent)
    } else if enabled {
        (theme.border_hairline, theme.border_strong)
    } else {
        (theme.border_hairline, theme.border)
    };
    let knob = toggle_knob_el(theme, on, enabled);
    // Label-less text part (`text_display`, not `crate::text`): the pill
    // root already carries the accessible label, and a second labelled
    // node would make label-based driving ambiguous.
    let text_el = El::new()
        .role(SemanticRole::Text)
        .text_display(label)
        .font_size(theme.font_sm)
        .font_weight(FontWeight::Medium)
        .fg(fg)
        .text_wrap(false);
    let children = if on { [text_el, knob] } else { [knob, text_el] };

    let mut el = crate::row()
        .role(SemanticRole::Switch)
        // Hug-content chip: without this a stretch-aligned column pulls
        // the pill to full width (dead space after the knob), unlike
        // leaf buttons whose intrinsic text width hugs naturally.
        .align_self(AlignSelf::Start)
        .focusable(enabled)
        .disabled(!enabled)
        .checked(on)
        .label(label)
        .align(AlignItems::Center)
        .gap(theme.space_sm)
        .px(theme.space_md, theme.space_sm - 2.0)
        .h(theme.row_h)
        .bg(bg)
        .border(border.0, border.1)
        .radius(theme.radius_full)
        .children(children);
    match mode.baked() {
        Some(state) if state.is_focused() => {
            el = el
                .focus_ring_width(theme.border_thick)
                .focus_ring_gap(theme.focus_gap)
                .focus_ring_color(theme.focus_ring)
                .paint_focus_ring(true);
        }
        Some(_) => {}
        None => {
            el = el
                .hover_bg(hover)
                .active_bg(active)
                .focus_ring_width(theme.border_thick)
                .focus_ring_gap(theme.focus_gap)
                .focus_ring_color(theme.focus_ring);
        }
    }
    el
}
