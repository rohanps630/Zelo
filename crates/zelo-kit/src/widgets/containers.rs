//! Theme-aware containers: cards, segmented tabs, scroll views, dividers,
//! tooltips, menus, select menus, dialogs, and toasts.

use zelo_core::{
    AlignItems, AlignSelf, Color, FontWeight, IconKind, JustifyContent, Overflow, SemanticRole,
    TextAlign,
};

use crate::{El, InteractionState, ScrollState, Theme};

/// Surface card with a hairline border, generous padding, and a semibold title.
#[must_use]
pub fn card(theme: &Theme, title: &str, body: El) -> El {
    let mut content = crate::col().gap(10.0);
    if !title.is_empty() {
        content = content.child(
            crate::text(title)
                .font_size(14.0)
                .font_weight(FontWeight::SemiBold)
                .fg(theme.text),
        );
    }
    content
        .child(body)
        .p(18.0)
        .bg(theme.surface)
        .border(1.0, theme.border)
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
            let text_color = if active || state.is_hovered() {
                theme.text
            } else {
                theme.text_secondary
            };
            let mut tab = El::new()
                .role(SemanticRole::Tab)
                .focusable(true)
                .checked(active)
                .label(*label)
                .text_display(label)
                .text_align(TextAlign::Center)
                .center_vertical(true)
                .px(14.0, 6.0)
                .h(28.0)
                .bg(fill)
                .fg(text_color)
                .font_size(12.5)
                .font_weight(if active {
                    FontWeight::Medium
                } else {
                    FontWeight::Regular
                })
                .radius(theme.radius_sm);
            if state.is_focused() {
                tab = tab.border(2.0, theme.focus_ring);
            } else if active {
                tab = if theme.dark {
                    tab.border(1.0, theme.border_strong)
                } else {
                    tab.shadow(theme.shadow_sm)
                };
            }
            tab
        })
        .collect();

    crate::row()
        .gap(3.0)
        .p(3.0)
        .align(AlignItems::Center)
        .align_self(zelo_core::AlignSelf::Start)
        .bg(theme.input_bg)
        .border(1.0, theme.border)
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
        .border(1.0, theme.border)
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
        .border(1.0, theme.border)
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
    let track = (height - 8.0).max(1.0);
    let visible = (track / (height + max_scroll.max(0.0))).clamp(0.0, 1.0);
    let thumb = (track * visible).clamp(20.0_f32.min(track), track);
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
            El::new().w(1.0).h(top),
            El::new()
                .w(4.0)
                .h(thumb)
                .bg(theme.border_strong)
                .radius(999.0),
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
        (2.0, theme.focus_ring)
    } else if state.is_hovered() {
        (1.0, theme.border_strong)
    } else {
        (1.0, theme.border)
    };
    let chevron = if state.is_hovered() {
        theme.text
    } else {
        theme.text_muted
    };

    crate::row()
        .role(SemanticRole::Button)
        .gap(8.0)
        .align(AlignItems::Center)
        .h(36.0)
        .px(12.0, 0.0)
        .bg(fill)
        .border(border.0, border.1)
        .radius(theme.radius_sm)
        .focusable(state.is_enabled())
        .disabled(!state.is_enabled())
        .label(label)
        .children([
            crate::text(label)
                .font_size(13.0)
                .fg(text_color)
                .flex_grow(1.0)
                .text_wrap(false),
            El::new()
                .w(12.0)
                .h(12.0)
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
                .focusable(true)
                .checked(active)
                .label(*option)
                .gap(8.0)
                .align(AlignItems::Center)
                .h(30.0)
                .px(10.0, 0.0)
                .bg(fill)
                .radius(theme.radius_sm)
                .child(
                    crate::text(*option)
                        .font_size(13.0)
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
                        .w(12.0)
                        .h(12.0)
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
        .p(4.0)
        .gap(2.0)
        .bg(theme.surface_elevated)
        .border(1.0, theme.border)
        .radius(theme.radius_md)
        .shadow(theme.shadow_md)
        .overflow(Overflow::Hidden)
        .children(items)
}

/// Modal dialog layer: a darkened scrim plus an elevated card with a title,
/// body, and right-aligned actions.
#[must_use]
pub fn dialog(theme: &Theme, title: &str, body: El, actions: El) -> El {
    let scrim = Color::rgba(0, 0, 0, 145);
    let content = crate::col()
        .p(22.0)
        .gap(14.0)
        .w(360.0)
        .bg(theme.surface_elevated)
        .border(1.0, theme.border)
        .radius(theme.radius_lg)
        .shadow(theme.shadow_lg)
        .align(AlignItems::Stretch)
        .children([
            crate::text(title)
                .font_size(17.0)
                .font_weight(FontWeight::SemiBold)
                .fg(theme.text),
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

/// Bottom-centered toast pill (non-blocking wrapper; clicking the pill dismisses it).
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
            .gap(8.0)
            .align(AlignItems::Center)
            .px(14.0, 8.0)
            .h(38.0)
            .bg(theme.surface_elevated)
            .border(1.0, theme.border)
            .radius(999.0)
            .shadow(theme.shadow_md)
            .children([
                El::new().w(6.0).h(6.0).bg(theme.accent).radius(999.0),
                crate::text(message)
                    .font_size(13.0)
                    .fg(theme.text)
                    .text_align(TextAlign::Center),
                El::new()
                    .w(12.0)
                    .h(12.0)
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
        .h(1.0)
        .flex_shrink(0.0)
        .bg(theme.border)
        .pointer_events(false)
}

/// Crisp 1px vertical hairline for toolbars and split headers.
#[must_use]
pub fn divider_vertical(theme: &Theme) -> El {
    El::new()
        .w(1.0)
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
