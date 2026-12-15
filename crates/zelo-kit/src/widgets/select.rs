//! Select field and its dropdown panel, styled and declarative forms.

use zelo_core::{AlignItems, Color, FontWeight, IconKind, Overflow, SemanticRole};

use super::placement::DROPDOWN_MIN_WIDTH;
use crate::{El, InteractionState, Theme};

/// Side of the chevron glyph inside a select field.
const CHEVRON_SIZE: f32 = 12.0;
// Heights come from the shared metric scale (Phase 4, H11): the field
// is `theme.control_h` like every button/input, option rows are the
// documented `theme.option_h` variant.

/// Select field showing the current value (or a muted placeholder).
#[must_use]
#[track_caller]
pub fn select(
    theme: &Theme,
    placeholder: &str,
    selected: Option<&str>,
    state: InteractionState,
) -> El {
    let label = selected.unwrap_or(placeholder);
    let text_color = if selected.is_some() && state.is_enabled() {
        theme.text
    } else {
        theme.text_muted
    };
    let fill = if !state.is_enabled() {
        theme.surface
    } else if state.is_pressed() {
        theme.surface_active
    } else if state.is_hovered() {
        theme.surface_hover
    } else {
        theme.input_bg
    };
    // Phase 3: hover is fill-only; focus is the shared outer ring.
    // Phase 5 (A6): the resting field boundary is `border_strong`
    // (>= 3:1), matching the text field on the same form.
    let border = (theme.border_hairline, theme.border_strong);
    let chevron = if state.is_hovered() {
        theme.text
    } else {
        theme.text_muted
    };

    let mut field = crate::row()
        .role(SemanticRole::ComboBox)
        // Collapsed by default; an app that opens a panel overrides
        // with `.expanded(true)` (Phase 7a contract gap).
        .expanded(false)
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .h(theme.control_h)
        .px(theme.space_md, 0.0)
        .bg(fill)
        .border(border.0, border.1)
        .radius(theme.radius_sm)
        .focusable(state.is_enabled())
        .disabled(!state.is_enabled())
        .label(label);
    if state.is_focused() {
        field = field
            .focus_ring_width(theme.border_thick)
            .focus_ring_gap(theme.focus_gap)
            .focus_ring_color(theme.focus_ring)
            .paint_focus_ring(true);
    }
    field.children([
        crate::text(label)
            .font_size(theme.font_md)
            .fg(text_color)
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .min_w(0.0)
            .text_wrap(false),
        El::new()
            .w(CHEVRON_SIZE)
            .h(CHEVRON_SIZE)
            .flex_shrink(0.0)
            .fg(chevron)
            .icon(IconKind::ChevronDown),
    ])
}

/// Dropdown panel for a [`select`] field, mounted by the app as a top-layer overlay.
///
/// `width` is the trigger's width (Phase 4, C2 — build it with
/// `dropdown_panel_width(trigger_width, viewport_width)` so the panel
/// matches its trigger, clamped inside the window). `state` resolves
/// the hover/press/focus state of each option row.
#[must_use]
#[track_caller]
pub fn select_menu(
    theme: &Theme,
    options: &[&str],
    selected: Option<&str>,
    width: f32,
    state: impl Fn(&str) -> InteractionState,
) -> El {
    let items: Vec<El> = options
        .iter()
        .map(|option| {
            let active = Some(*option) == selected;
            let state = state(option);
            let fill = if active {
                theme.accent_subtle
            } else if state.is_pressed() {
                theme.surface_active
            } else if state.is_hovered() {
                theme.surface_hover
            } else {
                Color::TRANSPARENT
            };
            let mut row = crate::row()
                .role(SemanticRole::MenuItem)
                .focusable(state.is_enabled())
                .disabled(!state.is_enabled())
                .checked(active)
                .label(*option)
                .gap(theme.space_sm)
                .align(AlignItems::Center)
                .h(theme.option_h)
                .px(theme.space_sm, 0.0)
                .bg(fill)
                .radius(theme.radius_sm)
                .child(
                    crate::text(*option)
                        .font_size(theme.font_md)
                        .font_weight(if active {
                            FontWeight::Medium
                        } else {
                            FontWeight::Regular
                        })
                        .fg(if state.is_enabled() {
                            theme.text
                        } else {
                            theme.text_muted
                        })
                        .flex_grow(1.0),
                );
            if state.is_focused() {
                row = row.border(theme.border_thick, theme.focus_ring);
            }
            if active {
                row = row.child(
                    El::new()
                        .w(CHEVRON_SIZE)
                        .h(CHEVRON_SIZE)
                        .flex_shrink(0.0)
                        .fg(theme.accent)
                        .icon(IconKind::Check),
                );
            }
            row
        })
        .collect();

    crate::col()
        .role(SemanticRole::Menu)
        .w(width.max(DROPDOWN_MIN_WIDTH))
        .p(theme.space_xs)
        .gap(theme.space_xs * 0.5)
        .bg(theme.surface_elevated)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .shadow(theme.shadow_md)
        .overflow(Overflow::Hidden)
        .children(items)
}

/// State-free select field: the row paints hover/press/focus
/// declaratively and the chevron (a part) inherits the row's hover.
/// Matches [`select`]'s palette exactly.
#[must_use]
#[track_caller]
pub fn select_auto(theme: &Theme, placeholder: &str, selected: Option<&str>, enabled: bool) -> El {
    let label = selected.unwrap_or(placeholder);
    let text_color = if selected.is_some() && enabled {
        theme.text
    } else {
        theme.text_muted
    };
    let fill = if enabled {
        theme.input_bg
    } else {
        theme.surface
    };

    crate::row()
        .role(SemanticRole::ComboBox)
        // Collapsed by default; an app that opens a panel overrides
        // with `.expanded(true)` (Phase 7a contract gap).
        .expanded(false)
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .h(theme.control_h)
        .px(theme.space_md, 0.0)
        .bg(fill)
        .hover_bg(theme.surface_hover)
        .active_bg(theme.surface_active)
        .focus_ring_width(theme.border_thick)
        .focus_ring_gap(theme.focus_gap)
        .focus_ring_color(theme.focus_ring)
        .border(theme.border_hairline, theme.border_strong)
        .radius(theme.radius_sm)
        .focusable(enabled)
        .disabled(!enabled)
        .label(label)
        .children([
            crate::text(label)
                .font_size(theme.font_md)
                .fg(text_color)
                .flex_grow(1.0)
                .flex_shrink(1.0)
                .min_w(0.0)
                .text_wrap(false),
            El::new()
                .w(CHEVRON_SIZE)
                .h(CHEVRON_SIZE)
                .flex_shrink(0.0)
                .fg(theme.text_muted)
                .hover_fg(theme.text)
                .active_fg(theme.text)
                .icon(IconKind::ChevronDown),
        ])
}

/// State-free dropdown panel for a [`select_auto`] field: option rows
/// paint hover/press/focus declaratively. Matches [`select_menu`].
#[must_use]
#[track_caller]
pub fn select_menu_auto(theme: &Theme, options: &[&str], selected: Option<&str>, width: f32) -> El {
    let items: Vec<El> = options
        .iter()
        .map(|option| {
            let active = Some(*option) == selected;
            let (fill, hover_fill, active_fill) = if active {
                (
                    theme.accent_subtle,
                    theme.accent_subtle,
                    theme.accent_subtle,
                )
            } else {
                (
                    Color::TRANSPARENT,
                    theme.surface_hover,
                    theme.surface_active,
                )
            };
            let mut row = crate::row()
                .role(SemanticRole::MenuItem)
                .focusable(true)
                .checked(active)
                .label(*option)
                .gap(theme.space_sm)
                .align(AlignItems::Center)
                .h(theme.option_h)
                .px(theme.space_sm, 0.0)
                .bg(fill)
                .hover_bg(hover_fill)
                .active_bg(active_fill)
                .focus_border_width(theme.border_thick)
                .focus_border_color(theme.focus_ring)
                .radius(theme.radius_sm)
                .child(
                    crate::text(*option)
                        .font_size(theme.font_md)
                        .font_weight(if active {
                            FontWeight::Medium
                        } else {
                            FontWeight::Regular
                        })
                        .fg(theme.text)
                        .flex_grow(1.0),
                );
            if active {
                row = row.child(
                    El::new()
                        .w(CHEVRON_SIZE)
                        .h(CHEVRON_SIZE)
                        .flex_shrink(0.0)
                        .fg(theme.accent)
                        .icon(IconKind::Check),
                );
            }
            row
        })
        .collect();

    crate::col()
        .role(SemanticRole::Menu)
        .w(width.max(DROPDOWN_MIN_WIDTH))
        .p(theme.space_xs)
        .gap(theme.space_xs * 0.5)
        .bg(theme.surface_elevated)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .shadow(theme.shadow_md)
        .overflow(Overflow::Hidden)
        .children(items)
}
