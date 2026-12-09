//! Theme-aware containers: cards, segmented tabs, scroll views, dividers,
//! tooltips, menus, select menus, dialogs, and toasts.

use zelo_core::{
    AlignItems, AlignSelf, Color, FontWeight, IconKind, JustifyContent, Overflow, SemanticRole,
    TextAlign,
};

use crate::{El, InteractionState, ScrollState, Theme};

/// Height of each tab in a segmented strip.
const TAB_HEIGHT: f32 = 28.0;
/// Inset of the segmented strip around its tabs.
const TAB_INSET: f32 = 3.0;
/// Horizontal padding of one tab.
const TAB_PAD_X: f32 = 14.0;
/// Height of a select field.
const FIELD_HEIGHT: f32 = 36.0;
/// Side of the chevron glyph inside a select field.
const CHEVRON_SIZE: f32 = 12.0;
/// Height of one option row inside a select menu.
const OPTION_HEIGHT: f32 = 30.0;
/// Width of a dialog card.
const DIALOG_WIDTH: f32 = 360.0;
/// Height of a toast pill.
const TOAST_HEIGHT: f32 = 38.0;
/// Width of the scrollbar thumb lane.
const SCROLLBAR_WIDTH: f32 = 4.0;
/// Shortest scrollbar thumb, so it never disappears at a long range.
const SCROLLBAR_MIN_THUMB: f32 = 20.0;

/// Surface card with a hairline border, generous padding, and a semibold title.
#[must_use]
pub fn card(theme: &Theme, title: &str, body: El) -> El {
    let mut content = crate::col().gap(theme.space_md);
    if !title.is_empty() {
        content = content.child(
            crate::text(title)
                .font_size(theme.font_lg)
                .font_weight(FontWeight::SemiBold)
                .fg(theme.text),
        );
    }
    content
        .child(body)
        .p(theme.space_lg)
        .bg(theme.surface)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .shadow(theme.shadow_sm)
        .overflow(Overflow::Hidden)
        .align(AlignItems::Stretch)
}

/// Segmented tab strip; `state` resolves the hover/press/focus state of each tab.
///
/// The selected tab is an elevated pill inside a recessed strip: a soft shadow in
/// the light theme and a crisp border in the dark one.
#[must_use]
pub fn tabs(
    theme: &Theme,
    labels: &[&str],
    selected: usize,
    state: impl Fn(&str) -> InteractionState,
) -> El {
    let tabs: Vec<El> = labels
        .iter()
        .enumerate()
        .map(|(index, label)| {
            let active = index == selected;
            let state = state(label);
            let fill = if active {
                theme.surface_elevated
            } else if state.is_pressed() {
                theme.surface_active
            } else if state.is_hovered() {
                theme.surface_hover
            } else {
                Color::TRANSPARENT
            };
            let text_color = if !state.is_enabled() {
                theme.text_muted
            } else if active || state.is_hovered() {
                theme.text
            } else {
                theme.text_secondary
            };
            let mut tab = El::new()
                .role(SemanticRole::Tab)
                .focusable(state.is_enabled())
                .disabled(!state.is_enabled())
                .checked(active)
                .label(*label)
                .text_display(label)
                .text_align(TextAlign::Center)
                .center_vertical(true)
                .px(TAB_PAD_X, theme.space_sm - 2.0)
                .h(TAB_HEIGHT)
                .bg(fill)
                .fg(text_color)
                .font_size(theme.font_sm)
                .font_weight(if active {
                    FontWeight::Medium
                } else {
                    FontWeight::Regular
                })
                .radius(theme.radius_sm);
            if state.is_focused() {
                tab = tab.border(theme.border_thick, theme.focus_ring);
            } else if active {
                tab = if theme.dark {
                    tab.border(theme.border_hairline, theme.border_strong)
                } else {
                    tab.shadow(theme.shadow_sm)
                };
            }
            tab
        })
        .collect();

    crate::row()
        .gap(TAB_INSET)
        .p(TAB_INSET)
        .align(AlignItems::Center)
        .align_self(zelo_core::AlignSelf::Start)
        .bg(theme.input_bg)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .children(tabs)
}

/// Vertical scroll view that clips `content` to `height` and its own radius.
#[must_use]
pub fn scroll_view(theme: &Theme, height: f32, content: El) -> El {
    crate::col()
        .h(height)
        .overflow(Overflow::Hidden)
        .bg(theme.input_bg)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .child(content)
}

/// Scroll view driven by a [`ScrollState`]: scrolls, clips, and grows a scrollbar.
///
/// The content is shifted by the state's offset rather than re-laid out, so
/// wheel scrolling stays a paint-only operation, and the proportional scrollbar
/// only appears once there is something to scroll.
#[must_use]
pub fn scroll_view_stateful(theme: &Theme, height: f32, state: &ScrollState, content: El) -> El {
    let mut view = crate::col()
        .h(height)
        .overflow(Overflow::Hidden)
        .bg(theme.input_bg)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .child(content.scroll_offset(-state.offset()));
    if state.is_scrollable() {
        view = view.child(scrollbar(theme, height, state.offset(), state.max_scroll()));
    }
    view
}

/// Right-edge scrollbar thumb sized and offset in proportion to the scroll range.
///
/// It is an out-of-flow overlay, so adding it to a [`scroll_view`] never changes
/// the layout of the scrolled content.
#[must_use]
pub fn scrollbar(theme: &Theme, height: f32, offset: f32, max_scroll: f32) -> El {
    let track = (height - SCROLLBAR_WIDTH * 2.0).max(1.0);
    let visible = (track / (height + max_scroll.max(0.0))).clamp(0.0, 1.0);
    let thumb = (track * visible).clamp(SCROLLBAR_MIN_THUMB.min(track), track);
    let progress = if max_scroll > 0.0 {
        (offset / max_scroll).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let top = ((track - thumb) * progress).max(0.0);

    crate::col()
        .overlay()
        .pointer_events(false)
        .align(AlignItems::End)
        .p(4.0)
        .children([
            El::new().w(theme.border_hairline).h(top),
            El::new()
                .w(SCROLLBAR_WIDTH)
                .h(thumb)
                .bg(theme.border_strong)
                .radius(theme.radius_full),
        ])
}

/// Select field showing the current value (or a muted placeholder).
#[must_use]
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
    let border = if state.is_focused() {
        (theme.border_thick, theme.focus_ring)
    } else if state.is_hovered() {
        (theme.border_hairline, theme.border_strong)
    } else {
        (theme.border_hairline, theme.border)
    };
    let chevron = if state.is_hovered() {
        theme.text
    } else {
        theme.text_muted
    };

    crate::row()
        .role(SemanticRole::ComboBox)
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .h(FIELD_HEIGHT)
        .px(theme.space_md, 0.0)
        .bg(fill)
        .border(border.0, border.1)
        .radius(theme.radius_sm)
        .focusable(state.is_enabled())
        .disabled(!state.is_enabled())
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
                .fg(chevron)
                .icon(IconKind::ChevronDown),
        ])
}

/// Dropdown panel for a [`select`] field, mounted by the app as a top-layer overlay.
///
/// `state` resolves the hover/press/focus state of each option row.
#[must_use]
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
                .h(OPTION_HEIGHT)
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
        .w(width.max(120.0))
        .p(theme.space_xs)
        .gap(theme.space_xs * 0.5)
        .bg(theme.surface_elevated)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .shadow(theme.shadow_md)
        .overflow(Overflow::Hidden)
        .children(items)
}

/// State-free tab strip: each tab paints hover/press/focus declaratively.
/// `enabled` applies to every tab (the styled [`tabs`] resolves it per
/// tab through its state closure). Matches [`tabs`]' palette.
#[must_use]
pub fn tabs_auto(theme: &Theme, labels: &[&str], selected: usize, enabled: bool) -> El {
    let tabs: Vec<El> = labels
        .iter()
        .enumerate()
        .map(|(index, label)| {
            let active = index == selected;
            let (fill, hover_fill, active_fill) = if active {
                (
                    theme.surface_elevated,
                    theme.surface_elevated,
                    theme.surface_elevated,
                )
            } else {
                (
                    Color::TRANSPARENT,
                    theme.surface_hover,
                    theme.surface_active,
                )
            };
            let (bg, fg) = if !enabled {
                (fill, theme.text_muted)
            } else if active {
                (fill, theme.text)
            } else {
                (fill, theme.text_secondary)
            };
            let mut tab = El::new()
                .role(SemanticRole::Tab)
                .focusable(enabled)
                .disabled(!enabled)
                .checked(active)
                .label(*label)
                .text_display(label)
                .text_align(TextAlign::Center)
                .center_vertical(true)
                .px(TAB_PAD_X, theme.space_sm - 2.0)
                .h(TAB_HEIGHT)
                .bg(bg)
                .fg(fg)
                .hover_bg(hover_fill)
                .hover_fg(theme.text)
                .active_bg(active_fill)
                .focus_border_width(theme.border_thick)
                .focus_border_color(theme.focus_ring)
                .font_size(theme.font_sm)
                .font_weight(if active {
                    FontWeight::Medium
                } else {
                    FontWeight::Regular
                })
                .radius(theme.radius_sm);
            if active {
                tab = if theme.dark {
                    tab.border(theme.border_hairline, theme.border_strong)
                } else {
                    tab.shadow(theme.shadow_sm)
                };
            }
            tab
        })
        .collect();

    crate::row()
        .gap(TAB_INSET)
        .p(TAB_INSET)
        .align(AlignItems::Center)
        .align_self(zelo_core::AlignSelf::Start)
        .bg(theme.input_bg)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .children(tabs)
}

/// State-free select field: the row paints hover/press/focus
/// declaratively and the chevron (a part) inherits the row's hover.
/// Matches [`select`]'s palette exactly.
#[must_use]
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
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .h(FIELD_HEIGHT)
        .px(theme.space_md, 0.0)
        .bg(fill)
        .hover_bg(theme.surface_hover)
        .active_bg(theme.surface_active)
        .hover_border_color(theme.border_strong)
        .focus_border_width(theme.border_thick)
        .focus_border_color(theme.focus_ring)
        .border(theme.border_hairline, theme.border)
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
                .h(OPTION_HEIGHT)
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
        .w(width.max(120.0))
        .p(theme.space_xs)
        .gap(theme.space_xs * 0.5)
        .bg(theme.surface_elevated)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .shadow(theme.shadow_md)
        .overflow(Overflow::Hidden)
        .children(items)
}

/// Modal dialog layer: a darkened scrim plus an elevated card with a title,
/// body, and right-aligned actions.
#[must_use]
pub fn dialog(theme: &Theme, title: &str, body: El, actions: El) -> El {
    let scrim = theme.scrim_strong;
    let content = crate::col()
        .p(theme.space_2xl)
        .gap(theme.space_md)
        .flex_grow(1.0)
        .flex_shrink(1.0)
        .min_w(0.0)
        .max_w(DIALOG_WIDTH)
        .bg(theme.surface_elevated)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_lg)
        .shadow(theme.shadow_lg)
        .align(AlignItems::Stretch)
        .children([
            crate::text(title)
                .font_size(theme.font_title)
                .font_weight(FontWeight::SemiBold)
                .fg(theme.text),
            body,
            crate::row()
                .gap(theme.space_sm)
                .justify(JustifyContent::End)
                .align(AlignItems::Center)
                .child(actions),
        ]);

    crate::row()
        .overlay()
        .center()
        .p(theme.space_lg)
        .bg(scrim)
        .role(SemanticRole::Dialog)
        .label(title)
        .child(content)
}

/// Bottom-centered toast pill (non-blocking wrapper; clicking the pill dismisses it).
#[must_use]
pub fn toast(theme: &Theme, message: &str) -> El {
    toast_styled(theme, message, InteractionState::IDLE)
}

/// [`toast`] with an interaction state, so the dismiss pill can paint its
/// focus ring (the plain form is always unfocused).
#[must_use]
pub fn toast_styled(theme: &Theme, message: &str, state: InteractionState) -> El {
    let toast_border = if state.is_focused() {
        (theme.border_thick, theme.focus_ring)
    } else {
        (theme.border_hairline, theme.border)
    };
    crate::col()
        .overlay()
        .pointer_events(false)
        .justify(JustifyContent::End)
        .align(AlignItems::Center)
        .p(theme.space_xl)
        .children([crate::row()
            .role(SemanticRole::Button)
            .live(zelo_core::Live::Polite)
            .focusable(state.is_enabled())
            .disabled(!state.is_enabled())
            .label("Dismiss toast")
            .gap(theme.space_sm)
            .align(AlignItems::Center)
            .px(theme.space_lg, theme.space_sm)
            .h(TOAST_HEIGHT)
            .bg(theme.surface_elevated)
            .border(toast_border.0, toast_border.1)
            .radius(theme.radius_full)
            .shadow(theme.shadow_md)
            .children([
                El::new()
                    .w(CHEVRON_SIZE * 0.5)
                    .h(CHEVRON_SIZE * 0.5)
                    .bg(theme.accent)
                    .radius(theme.radius_full),
                crate::text(message)
                    .font_size(theme.font_md)
                    .fg(theme.text)
                    .text_align(TextAlign::Center),
                El::new()
                    .w(CHEVRON_SIZE)
                    .h(CHEVRON_SIZE)
                    .fg(theme.text_muted)
                    .icon(IconKind::Close),
            ])])
}

/// Crisp 1px horizontal hairline separating groups of content.
///
/// It never shrinks, so a hairline stays exactly one pixel inside a squeezed
/// column instead of collapsing to nothing.
#[must_use]
pub fn divider(theme: &Theme) -> El {
    El::new()
        .h(theme.border_hairline)
        .flex_shrink(0.0)
        .bg(theme.border)
        .pointer_events(false)
}

/// Crisp 1px vertical hairline for toolbars and split headers.
#[must_use]
pub fn divider_vertical(theme: &Theme) -> El {
    El::new()
        .w(theme.border_hairline)
        .flex_shrink(0.0)
        .align_self(AlignSelf::Stretch)
        .bg(theme.border)
        .pointer_events(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zelo_core::{Arena, FramePhase, Size, compute_layout};

    /// Mounts and lays out a stateful scroll view, returning its viewport node.
    fn mounted(state: &ScrollState) -> Result<(Arena, zelo_core::NodeId), zelo_core::PhaseError> {
        let theme = Theme::dark();
        let content = crate::col().gap(4.0).children(
            (0..10)
                .map(|index| crate::text(format!("Row {index}")).font_size(12.0).h(36.0))
                .collect::<Vec<_>>(),
        );
        let mut arena = Arena::new();
        let root = crate::col()
            .w(300.0)
            .h(200.0)
            .child(scroll_view_stateful(&theme, 120.0, state, content))
            .mount(&mut arena)?;
        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(300.0, 200.0))?;
        arena.transition_phase(FramePhase::PaintReadOnly)?;
        let view = arena
            .get(root)
            .and_then(|node| node.children.first().copied())
            .ok_or(zelo_core::PhaseError::MutationDuringPaint)?;
        Ok((arena, view))
    }

    #[test]
    fn stateful_scroll_view_offsets_clips_and_grows_a_scrollbar()
    -> Result<(), zelo_core::PhaseError> {
        let mut state = ScrollState::new(400.0).with_viewport(120.0);
        assert!(state.scroll_to(90.0));
        let (arena, view) = mounted(&state)?;
        let viewport = arena
            .get(view)
            .ok_or(zelo_core::PhaseError::MutationDuringPaint)?;
        assert_eq!(viewport.layout.overflow, Overflow::Hidden);
        assert_eq!(viewport.bounds.height, 120.0);

        let scrolled = viewport
            .children
            .first()
            .and_then(|id| arena.get(*id))
            .ok_or(zelo_core::PhaseError::MutationDuringPaint)?;
        assert_eq!(
            scrolled.bounds.y,
            viewport.bounds.y - 90.0,
            "the rows ride the scroll offset"
        );
        assert_eq!(
            viewport.children.len(),
            2,
            "the proportional scrollbar overlays the rows"
        );
        let bar = viewport
            .children
            .get(1)
            .and_then(|id| arena.get(*id))
            .ok_or(zelo_core::PhaseError::MutationDuringPaint)?;
        assert!(
            !bar.pointer_events,
            "the scrollbar never steals the pointer"
        );
        assert_eq!(bar.bounds.width, viewport.bounds.width);

        // Content that already fits never grows a scrollbar.
        let short = ScrollState::new(80.0).with_viewport(120.0);
        let (arena, view) = mounted(&short)?;
        let viewport = arena
            .get(view)
            .ok_or(zelo_core::PhaseError::MutationDuringPaint)?;
        assert_eq!(viewport.children.len(), 1, "no scrollbar without overflow");
        Ok(())
    }
}
