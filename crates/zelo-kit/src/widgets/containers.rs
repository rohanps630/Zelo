//! Theme-aware containers: cards, segmented tabs, scroll views, dividers,
//! tooltips, menus, select menus, dialogs, and toasts.

use zelo_core::{
    AlignItems, AlignSelf, Color, FontWeight, IconKind, JustifyContent, Overflow, SemanticRole,
    TextAlign,
};

use crate::{El, InteractionState, ScrollState, Theme};

// Tab and toast heights come from the shared metric scale (Phase 4,
// H11): `theme.row_h` for tabs, `theme.toast_h` for the toast pill.
/// Inset of the segmented strip around its tabs.
const TAB_INSET: f32 = 3.0;
/// Horizontal padding of one tab.
const TAB_PAD_X: f32 = 14.0;
/// Side of the dot at a toast's leading edge.
const TOAST_DOT: f32 = 6.0;
/// Width of a dialog card.
const DIALOG_WIDTH: f32 = 360.0;
/// Width of the scrollbar thumb lane.
/// Width of the overlay track (the thumb rests narrower and grows on hover).
const SCROLLBAR_WIDTH: f32 = 6.0;
/// Shortest scrollbar thumb, so it never disappears at a long range.
const SCROLLBAR_MIN_THUMB: f32 = 20.0;

/// Surface card with a hairline border, generous padding, and a semibold title.
#[must_use]
#[track_caller]
pub fn card(theme: &Theme, title: &str, body: El) -> El {
    let mut content = crate::col().gap(theme.space_md);
    if !title.is_empty() {
        content = content.child(
            crate::text(title)
                .role(SemanticRole::Heading)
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
#[track_caller]
pub fn tabs(
    theme: &Theme,
    labels: &[&str],
    selected: usize,
    state: impl Fn(&str) -> InteractionState,
) -> El {
    tabs_core(theme, labels, selected, TabsPaint::Baked(&state))
}

/// Per-tab paint source for tab strips (ADR 0011).
pub(crate) enum TabsPaint<'a> {
    Baked(&'a dyn Fn(&str) -> InteractionState),
    Auto(bool),
}

/// Shared tab-strip body (ADR 0011).
#[track_caller]
pub(crate) fn tabs_core(
    theme: &Theme,
    labels: &[&str],
    selected: usize,
    mode: TabsPaint<'_>,
) -> El {
    let tabs: Vec<El> = labels
        .iter()
        .enumerate()
        .map(|(index, label)| {
            let active = index == selected;
            let (fill, text_color, hover_fill, active_fill, enabled, focused) = match &mode {
                TabsPaint::Baked(resolve) => {
                    let state = resolve(label);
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
                    (
                        fill,
                        text_color,
                        fill,
                        fill,
                        state.is_enabled(),
                        state.is_focused(),
                    )
                }
                TabsPaint::Auto(enabled) => {
                    let fills = if active {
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
                    let text_color = if !enabled {
                        theme.text_muted
                    } else if active {
                        theme.text
                    } else {
                        theme.text_secondary
                    };
                    (fills.0, text_color, fills.1, fills.2, *enabled, false)
                }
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
                .h(theme.row_h)
                .bg(fill)
                .fg(text_color)
                .font_size(theme.font_sm)
                .font_weight(if active {
                    FontWeight::Medium
                } else {
                    FontWeight::Regular
                })
                .radius(theme.radius_sm);
            match &mode {
                TabsPaint::Baked(_) if focused => {
                    tab = tab
                        .focus_bg(theme.surface_hover)
                        .border(theme.border_hairline, theme.focus_ring);
                }
                TabsPaint::Baked(_) if active => {
                    tab = if theme.dark {
                        tab.border(theme.border_hairline, theme.border_strong)
                    } else {
                        tab.shadow(theme.shadow_sm)
                    };
                }
                TabsPaint::Baked(_) => {}
                TabsPaint::Auto(_) => {
                    tab = tab
                        .hover_bg(hover_fill)
                        .hover_fg(theme.text)
                        .active_bg(active_fill)
                        .focus_bg(theme.surface_hover)
                        .focus_border_width(theme.border_hairline)
                        .focus_border_color(theme.focus_ring);
                    if active {
                        tab = if theme.dark {
                            tab.border(theme.border_hairline, theme.border_strong)
                        } else {
                            tab.shadow(theme.shadow_sm)
                        };
                    }
                }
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

/// Clip-only viewport: clips `content` to `height` and its own radius but
/// holds no scroll state — offsetting is the caller's job. For scrolling
/// use `scroll_view_stateful` / [`ScrollState`].
///
/// The content rides inside the shared scroll padding (Phase 4, C5:
/// `theme.scroll_pad` on every side, reserving the 4px outer focus-ring
/// reach), so rows never sit flush against the border or the scrollbar.
#[must_use]
#[track_caller]
pub fn scroll_view(theme: &Theme, height: f32, content: El) -> El {
    crate::col()
        .h(height)
        .overflow(Overflow::Hidden)
        .bg(theme.input_bg)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .child(crate::col().p(theme.scroll_pad).child(content))
}

/// Scroll view driven by a [`ScrollState`]: scrolls, clips, and grows a scrollbar.
///
/// The content is shifted by the state's offset rather than re-laid out, so
/// wheel scrolling stays a paint-only operation, and the proportional scrollbar
/// only appears once there is something to scroll. The scrolling content
/// carries the shared scroll padding (Phase 4, C5) inside itself, so the
/// frame height and the caller's [`ScrollState`] viewport stay in sync
/// while the first row insets by `theme.scroll_pad` at rest.
#[must_use]
#[track_caller]
pub fn scroll_view_stateful(theme: &Theme, height: f32, state: &ScrollState, content: El) -> El {
    scroll_view_stateful_padded(theme, height, state, content, theme.scroll_pad)
}

/// [`scroll_view_stateful`] with an explicit content inset. The table
/// builders pass `0.0`: the table container pads header and body by the
/// same token itself, keeping columns aligned (Phase 4, C5).
#[must_use]
pub(super) fn scroll_view_stateful_padded(
    theme: &Theme,
    height: f32,
    state: &ScrollState,
    content: El,
    pad: f32,
) -> El {
    let mut view = crate::col()
        .h(height)
        .overflow(Overflow::Hidden)
        .bg(theme.input_bg)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .child(
            crate::col()
                .p(pad)
                .scroll_offset(-state.offset())
                .child(content),
        );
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
#[track_caller]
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

    // Translucent thumb: a solid border_strong bar glares against
    // dark surfaces (and Q1 strengthened that token); at rest the
    // thumb should recede and let content carry the edge.
    let strong = theme.border_strong;
    let thumb_color = Color::rgba(strong.r, strong.g, strong.b, 90);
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
                .bg(thumb_color)
                .radius(theme.radius_full),
        ])
}

/// Modal dialog layer: a darkened scrim plus an elevated card with a title,
/// body, and right-aligned actions.
#[must_use]
#[track_caller]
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
                .role(SemanticRole::Heading)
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

/// Bottom-corner toast pill (non-blocking wrapper; clicking the pill dismisses it).
/// Phase 5 (D3): anchored to the bottom-end corner at a `space_xl`
/// safe-area inset with `shadow_lg` elevation, so it never sits in the
/// middle of the page over its primary content.
#[must_use]
#[track_caller]
pub fn toast(theme: &Theme, message: &str) -> El {
    toast_styled(theme, message, InteractionState::IDLE)
}

/// [`toast`] with an interaction state, so the dismiss pill can paint its
/// focus ring (the plain form is always unfocused).
#[must_use]
#[track_caller]
pub fn toast_styled(theme: &Theme, message: &str, state: InteractionState) -> El {
    toast_core(theme, message, super::PaintMode::Baked(state))
}

/// Shared toast body (ADR 0011).
#[track_caller]
pub(crate) fn toast_core(theme: &Theme, message: &str, mode: super::PaintMode) -> El {
    let enabled = mode.enabled();
    let mut pill = crate::row()
        .role(SemanticRole::Button)
        .live(zelo_core::Live::Polite)
        .focusable(enabled)
        .disabled(!enabled)
        .label("Dismiss toast")
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .px(theme.space_lg, theme.space_sm)
        .h(theme.toast_h)
        .bg(theme.surface_elevated)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_full);
    match mode.baked() {
        Some(state) if state.is_focused() => {
            pill = pill
                .focus_ring_width(theme.border_thick)
                .focus_ring_gap(theme.focus_gap)
                .focus_ring_color(theme.focus_ring)
                .paint_focus_ring(true);
        }
        Some(_) => {}
        None => {
            pill = pill
                .focus_ring_width(theme.border_thick)
                .focus_ring_gap(theme.focus_gap)
                .focus_ring_color(theme.focus_ring);
        }
    }
    crate::col()
        .overlay()
        .pointer_events(false)
        .justify(JustifyContent::End)
        .align(AlignItems::End)
        .p(theme.space_xl)
        .children([pill.shadow(theme.shadow_lg).children([
            El::new()
                .w(TOAST_DOT)
                .h(TOAST_DOT)
                .bg(theme.accent)
                .radius(theme.radius_full),
            crate::text(message)
                .font_size(theme.font_md)
                .fg(theme.text)
                .text_align(TextAlign::Center),
            El::new()
                .w(TOAST_DOT * 2.0)
                .h(TOAST_DOT * 2.0)
                .fg(theme.text_muted)
                .icon(IconKind::Close),
        ])])
}

/// State-free [`toast`]: the dismiss pill paints its focus ring
/// declaratively. Matches [`toast_styled`]'s palette exactly.
#[must_use]
#[track_caller]
pub fn toast_auto(theme: &Theme, message: &str, enabled: bool) -> El {
    toast_core(theme, message, super::PaintMode::Auto(enabled))
}

/// Crisp 1px horizontal hairline separating groups of content.
///
/// It never shrinks, so a hairline stays exactly one pixel inside a squeezed
/// column instead of collapsing to nothing.
#[must_use]
#[track_caller]
pub fn divider(theme: &Theme) -> El {
    El::new()
        .h(theme.border_hairline)
        .flex_shrink(0.0)
        .bg(theme.border)
        .pointer_events(false)
}

/// Crisp 1px vertical hairline for toolbars and split headers.
#[must_use]
#[track_caller]
pub fn divider_vertical(theme: &Theme) -> El {
    El::new()
        .w(theme.border_hairline)
        .flex_shrink(0.0)
        .align_self(AlignSelf::Stretch)
        .bg(theme.border)
        .pointer_events(false)
}

/// State-free tab strip: each tab paints hover/press/focus declaratively.
/// `enabled` applies to every tab (the styled [`tabs`] resolves it per
/// tab through its state closure). Matches [`tabs`]' palette.
#[must_use]
#[track_caller]
pub fn tabs_auto(theme: &Theme, labels: &[&str], selected: usize, enabled: bool) -> El {
    tabs_core(theme, labels, selected, TabsPaint::Auto(enabled))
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
