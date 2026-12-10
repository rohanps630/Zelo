//! Floating menu and tooltip layers positioned by the app around an anchor.
//!
//! Both are out-of-flow layers (`El::at`), so opening a menu or hinting a badge
//! never moves the layout underneath it.

use zelo_core::{AlignItems, Color, FontWeight, Overflow, Point, Rect, SemanticRole, Size};

use crate::{El, InteractionState, Theme};

/// Gap between a hint and the anchor it floats under.
const TOOLTIP_GAP: f32 = 6.0;
/// Height of a floating hint pill.
const TOOLTIP_HEIGHT: f32 = 22.0;
/// Width of a floating command menu.
const MENU_WIDTH: f32 = 200.0;
/// Height of one command row.
const MENU_ROW_HEIGHT: f32 = 28.0;
/// Horizontal padding of one command row.
const MENU_ROW_PAD: f32 = 10.0;

/// Compact floating hint anchored just below `anchor`.
///
/// The pill never takes input, so hovering the trigger keeps working while the
/// hint floats above the surrounding layout.
#[must_use]
pub fn tooltip(theme: &Theme, hint: &str, anchor: Rect) -> El {
    tooltip_panel(
        theme,
        hint,
        Point::new(anchor.x, anchor.bottom() + TOOLTIP_GAP),
    )
}

/// [`tooltip`] clamped inside `viewport` (T28g): the pill flips above
/// the anchor when there is no room below and never crosses the right
/// edge. The pill's height is fixed, so only its `width` — which view
/// code cannot measure — is caller-supplied; it steers placement only
/// and the pill still sizes to the hint text.
#[must_use]
pub fn tooltip_in_viewport(
    theme: &Theme,
    hint: &str,
    anchor: Rect,
    width: f32,
    viewport: Size,
) -> El {
    let size = Size::new(width.max(0.0), TOOLTIP_HEIGHT);
    let position = super::placement::place_overlay_with_gap(anchor, size, viewport, TOOLTIP_GAP);
    tooltip_panel(theme, hint, position)
}

fn tooltip_panel(theme: &Theme, hint: &str, position: Point) -> El {
    crate::text(hint)
        .at(position.y, position.x)
        .pointer_events(false)
        .font_size(theme.font_xs)
        .font_weight(FontWeight::Medium)
        .fg(theme.text)
        .center_vertical(true)
        .px(theme.space_sm, theme.space_xs * 0.5)
        .h(TOOLTIP_HEIGHT)
        .bg(theme.surface_elevated)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_sm)
        .shadow(theme.shadow_sm)
}

/// One command row inside a [`menu`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuItem<'a> {
    pub label: &'a str,
    /// Right-aligned hint such as `⌘K`, or [`None`] for no hint.
    pub shortcut: Option<&'a str>,
    /// Destructive commands paint in the danger colour.
    pub destructive: bool,
    /// Disabled commands are skipped by the pointer and by focus traversal.
    pub disabled: bool,
}

impl<'a> MenuItem<'a> {
    #[must_use]
    pub const fn new(label: &'a str) -> Self {
        Self {
            label,
            shortcut: None,
            destructive: false,
            disabled: false,
        }
    }

    #[must_use]
    pub const fn shortcut(mut self, shortcut: &'a str) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    #[must_use]
    pub const fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    #[must_use]
    pub const fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }

    /// Hairline separating two groups of commands (an item with no label).
    #[must_use]
    pub const fn divider() -> Self {
        Self::new("")
    }

    #[must_use]
    pub const fn is_divider(self) -> bool {
        self.label.is_empty()
    }
}

/// Exact laid-out size of the [`menu`] panel for `items` (T28g): the
/// fixed [`MENU_WIDTH`], plus padding, row heights, divider hairlines,
/// and inter-row gaps taken from the same constants the panel is built
/// with. Viewport-aware widgets use it to clamp the panel inside the
/// window; it is the single source of truth menus used to duplicate.
#[must_use]
pub fn menu_size(theme: &Theme, items: &[MenuItem<'_>]) -> Size {
    let gap = theme.space_xs * 0.5;
    let mut height = theme.space_xs * 2.0;
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            height += gap;
        }
        height += if item.is_divider() {
            theme.border_hairline
        } else {
            MENU_ROW_HEIGHT
        };
    }
    Size::new(MENU_WIDTH, height)
}

/// Floating command menu; `state` resolves the hover/press state of each row.
///
/// The panel is an out-of-flow layer the app positions with [`El::at`], so
/// opening a menu never moves the layout underneath it.
#[must_use]
pub fn menu(theme: &Theme, items: &[MenuItem<'_>], state: impl Fn(&str) -> InteractionState) -> El {
    let rows: Vec<El> = items
        .iter()
        .copied()
        .map(|item| {
            if item.is_divider() {
                crate::divider(theme)
            } else {
                menu_row(theme, item, state(item.label))
            }
        })
        .collect();

    crate::col()
        .role(SemanticRole::Menu)
        .w(MENU_WIDTH)
        .p(theme.space_xs)
        .gap(theme.space_xs * 0.5)
        .bg(theme.surface_elevated)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .shadow(theme.shadow_md)
        .overflow(Overflow::Hidden)
        .children(rows)
}

/// State-free floating command menu: rows paint hover/press/focus
/// declaratively. Matches [`menu`]'s palette exactly.
#[must_use]
pub fn menu_auto(theme: &Theme, items: &[MenuItem<'_>]) -> El {
    let rows: Vec<El> = items
        .iter()
        .copied()
        .map(|item| {
            if item.is_divider() {
                crate::divider(theme)
            } else {
                menu_row_auto(theme, item)
            }
        })
        .collect();

    crate::col()
        .role(SemanticRole::Menu)
        .w(MENU_WIDTH)
        .p(theme.space_xs)
        .gap(theme.space_xs * 0.5)
        .bg(theme.surface_elevated)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .shadow(theme.shadow_md)
        .overflow(Overflow::Hidden)
        .children(rows)
}

/// One command row, state-free: label, optional shortcut, declarative
/// hover/press/focus fills.
fn menu_row_auto(theme: &Theme, item: MenuItem<'_>) -> El {
    let enabled = !item.disabled;
    let fg = if !enabled {
        theme.text_muted
    } else if item.destructive {
        theme.danger
    } else {
        theme.text
    };

    let mut row = crate::row()
        .role(SemanticRole::MenuItem)
        .focusable(enabled)
        .pointer_events(enabled)
        .disabled(!enabled)
        .label(item.label)
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .h(MENU_ROW_HEIGHT)
        .px(MENU_ROW_PAD, 0.0)
        .bg(Color::TRANSPARENT)
        .hover_bg(theme.surface_hover)
        .active_bg(theme.surface_active)
        .focus_border_width(theme.border_thick)
        .focus_border_color(theme.focus_ring)
        .radius(theme.radius_sm)
        .child(
            crate::text(item.label)
                .font_size(theme.font_sm)
                .font_weight(FontWeight::Regular)
                .fg(fg)
                .flex_grow(1.0)
                .text_wrap(false),
        );
    if let Some(shortcut) = item.shortcut {
        row = row.child(
            crate::text(shortcut)
                .font_size(theme.font_xs)
                .font_weight(FontWeight::Regular)
                .fg(theme.text_muted)
                .text_wrap(false),
        );
    }
    row
}

/// One command row: label, optional right-aligned shortcut, and its states.
fn menu_row(theme: &Theme, item: MenuItem<'_>, state: InteractionState) -> El {
    let enabled = !item.disabled;
    let fill = if !enabled {
        Color::TRANSPARENT
    } else if state.is_pressed() {
        theme.surface_active
    } else if state.is_hovered() {
        theme.surface_hover
    } else {
        Color::TRANSPARENT
    };
    let fg = if !enabled {
        theme.text_muted
    } else if item.destructive {
        theme.danger
    } else {
        theme.text
    };

    let mut row = crate::row()
        .role(SemanticRole::MenuItem)
        .focusable(enabled)
        .pointer_events(enabled)
        .disabled(!enabled)
        .label(item.label)
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .h(MENU_ROW_HEIGHT)
        .px(MENU_ROW_PAD, 0.0)
        .bg(fill)
        .radius(theme.radius_sm)
        .child(
            crate::text(item.label)
                .font_size(theme.font_sm)
                .font_weight(FontWeight::Regular)
                .fg(fg)
                .flex_grow(1.0)
                .text_wrap(false),
        );
    if state.is_focused() {
        row = row.border(theme.border_thick, theme.focus_ring);
    }
    if let Some(shortcut) = item.shortcut {
        row = row.child(
            crate::text(shortcut)
                .font_size(theme.font_xs)
                .font_weight(FontWeight::Regular)
                .fg(theme.text_muted)
                .text_wrap(false),
        );
    }
    row
}
