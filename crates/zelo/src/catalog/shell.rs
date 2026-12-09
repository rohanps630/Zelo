//! The catalog shell: top bar, resizable sidebar, scrollable stage, and the
//! top-layer overlays every page can open.
//!
//! The shell is the only place that knows the window's geometry. It derives the
//! sidebar, the split divider, and the stage from [`Metrics`], so a 320px window
//! collapses to one column with no clipped controls and no one-frame lag while a
//! scrollable region measures itself.

use zelo_core::{AlignItems, Color, FontWeight, Overflow, Rect, SemanticRole, TextAlign};
use zelo_kit::{
    ButtonVariant, El, MenuItem, SplitOrientation, Theme, badge, button_auto, button_styled, col,
    dialog, menu, row, scrollbar_interactive, select_menu, split_pane, text, toast_styled, tooltip,
};

use super::metrics::Metrics;
use super::page::{Category, PageId};
use super::{
    Catalog, MENU_ITEMS, MENU_ROW_H, OVERLAY_GAP, PANEL_GAP, PANEL_PAD, SELECT_OPTION_H, labels,
};
use crate::app::Cx;

/// Height of one sidebar page row.
const NAV_ITEM_H: f32 = 30.0;
/// Height of a sidebar category heading.
const NAV_GROUP_H: f32 = 20.0;
/// Gap between two page rows inside a category.
const NAV_GAP: f32 = 2.0;
/// Gap between two categories.
const NAV_GROUP_GAP: f32 = 10.0;
/// Width of the command menu panel, matching `zelo_kit`'s own menu width.
const MENU_W: f32 = 200.0;
/// Shortest select panel, wide enough for a comfortable option row.
const SELECT_MIN_W: f32 = 160.0;
/// Widest select panel, so it never spans the whole stage.
const SELECT_MAX_W: f32 = 260.0;
/// Assumed tooltip width when it is clamped against the right edge.
const TOOLTIP_W: f32 = 190.0;
/// Margin an anchored overlay keeps from the window edge.
const OVERLAY_MARGIN: f32 = 8.0;

impl Catalog {
    /// Desktop or compact top bar: brand, version badge, shortcut hint, and the
    /// live theme toggle (plus the page-list toggle on a compact window).
    pub(super) fn top_bar(&mut self, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
        let mode = self.theme_label();
        // Declarative: hovering the top bar must not rebuild the view.
        let theme_button = button_auto(theme, mode, ButtonVariant::Primary).flex_grow(1.0);
        if m.compact {
            let list_button = button_styled(
                theme,
                labels::COMPONENTS,
                ButtonVariant::Secondary,
                cx.state_of(labels::COMPONENTS),
            )
            .flex_grow(1.0)
            .expanded(self.sidebar_open);
            return col()
                .w(m.width)
                .h(m.header_h)
                .p(theme.space_md)
                .gap(6.0)
                .overflow(Overflow::Hidden)
                .child(
                    row()
                        .h(24.0)
                        .gap(theme.space_sm)
                        .align(AlignItems::Center)
                        .overflow(Overflow::Hidden)
                        .child(
                            text("Zelo Catalog")
                                .font_size(theme.font_lg)
                                .font_weight(FontWeight::SemiBold)
                                .fg(theme.text)
                                .text_wrap(false)
                                .flex_grow(1.0)
                                .flex_shrink(1.0)
                                .min_w(0.0),
                        )
                        .child(badge(theme, concat!("v", env!("CARGO_PKG_VERSION")), true)),
                )
                .child(
                    row()
                        .h(34.0)
                        .gap(theme.space_sm)
                        .align(AlignItems::Center)
                        .overflow(Overflow::Hidden)
                        .child(theme_button)
                        .child(list_button),
                );
        }

        col()
            .w(m.width)
            .h(m.header_h)
            .px(m.page_pad, 0.0)
            .gap(0.0)
            .overflow(Overflow::Hidden)
            .child(
                row()
                    .h(m.header_h)
                    .gap(theme.space_md)
                    .align(AlignItems::Center)
                    .overflow(Overflow::Hidden)
                    .child(
                        col()
                            .gap(2.0)
                            .flex_grow(1.0)
                            .flex_shrink(1.0)
                            .min_w(0.0)
                            .overflow(Overflow::Hidden)
                            .child(
                                text("Zelo Catalog")
                                    .font_size(theme.font_heading)
                                    .font_weight(FontWeight::Bold)
                                    .fg(theme.text)
                                    .text_wrap(false),
                            )
                            .child(
                                text("Every Zelo component, live")
                                    .font_size(theme.font_sm)
                                    .fg(theme.text_muted)
                                    .text_wrap(false),
                            ),
                    )
                    .child(
                        button_auto(theme, labels::BACK, ButtonVariant::Ghost)
                            .disabled(!self.can_back())
                            .flex_shrink(0.0),
                    )
                    .child(
                        button_auto(theme, labels::FORWARD, ButtonVariant::Ghost)
                            .disabled(!self.can_forward())
                            .flex_shrink(0.0),
                    )
                    .child(keycap(theme, &shortcut_hint()))
                    .child(badge(theme, concat!("v", env!("CARGO_PKG_VERSION")), true))
                    .child(button_auto(theme, mode, ButtonVariant::Primary).flex_shrink(0.0)),
            )
    }

    /// Body of the window: a split pane on a desktop, one column when compact.
    pub(super) fn body(&mut self, theme: &Theme, cx: &Cx<'_>, page: El, m: &Metrics) -> El {
        if m.compact {
            let panel = if self.sidebar_open {
                self.sidebar(theme, cx, m)
            } else {
                self.stage(theme, cx, page, m)
            };
            return col()
                .w(m.width)
                .h(m.body_h)
                .overflow(Overflow::Hidden)
                .child(panel);
        }
        let sidebar = self.sidebar(theme, cx, m);
        let stage = self.stage(theme, cx, page, m);
        col()
            .w(m.width)
            .h(m.body_h)
            .overflow(Overflow::Hidden)
            .child(
                split_pane(
                    theme,
                    SplitOrientation::Horizontal,
                    labels::SIDEBAR_DIVIDER,
                    &self.split,
                    sidebar,
                    stage,
                    cx.state_of(labels::SIDEBAR_DIVIDER),
                )
                .w(m.width)
                .h(m.body_h),
            )
    }

    /// Filterable page list: a search field over a scrolling, grouped index.
    fn sidebar(&mut self, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
        self.refresh_nav_cache();
        let content_h = nav_height(&self.nav_cache);
        self.sidebar_scroll
            .set_viewport_height(m.sidebar_view.height);
        self.sidebar_scroll.set_content_height(content_h);
        let offset = self.sidebar_scroll.offset();
        let list = self.nav_list(theme, cx, &self.nav_cache);
        let mut nav_row = row()
            .w((m.sidebar_w - theme.space_md * 2.0).max(1.0))
            .h(m.sidebar_view.height)
            .gap(0.0)
            .overflow(Overflow::Hidden)
            .child(
                col()
                    .h(m.sidebar_view.height)
                    .flex_grow(1.0)
                    .min_w(0.0)
                    .overflow(Overflow::Hidden)
                    .child(list.scroll_offset(-offset)),
            );
        if self.sidebar_scroll.is_scrollable() {
            nav_row = nav_row.child(scrollbar_interactive(
                theme,
                m.sidebar_view.height,
                &self.sidebar_scroll,
                cx.state_of(labels::SIDEBAR_SCROLLBAR),
                labels::SIDEBAR_SCROLLBAR,
            ));
        }
        col()
            .w(m.sidebar_w)
            .h(m.body_h)
            .p(theme.space_md)
            .gap(theme.space_sm)
            .bg(theme.bg)
            .overflow(Overflow::Hidden)
            .child(self.filter.view_state(theme, cx.state_of(labels::FILTER)))
            .child(nav_row)
    }

    /// Grouped page index, filtered by the search field's query.
    fn nav_list(&self, theme: &Theme, cx: &Cx<'_>, groups: &[(Category, Vec<PageId>)]) -> El {
        let sections: Vec<El> = groups
            .iter()
            .map(|(category, pages)| {
                let items: Vec<El> = pages
                    .iter()
                    .map(|page| self.nav_item(theme, cx, *page))
                    .collect();
                col()
                    .gap(NAV_GAP)
                    .overflow(Overflow::Hidden)
                    .child(
                        text(category.title())
                            .font_size(theme.font_xs)
                            .font_weight(FontWeight::SemiBold)
                            .fg(theme.text_muted)
                            .h(NAV_GROUP_H)
                            .center_vertical(true)
                            .text_wrap(false),
                    )
                    .children(items)
            })
            .collect();
        if sections.is_empty() {
            return col().gap(NAV_GAP).child(
                text(format!("No component matches “{}”", self.filter.text()))
                    .font_size(theme.font_sm)
                    .fg(theme.text_muted)
                    .h(NAV_ITEM_H * 2.0),
            );
        }
        col().gap(NAV_GROUP_GAP).children(sections)
    }

    /// One page row, highlighted when it is the open page.
    fn nav_item(&self, theme: &Theme, cx: &Cx<'_>, page: PageId) -> El {
        let current = self.page == page;
        let state = cx.state_of(page.title());
        let fill = if current {
            theme.accent_subtle
        } else if state.is_pressed() {
            theme.surface_active
        } else if state.is_hovered() {
            theme.surface_hover
        } else {
            Color::TRANSPARENT
        };
        let fg = if current || state.is_hovered() {
            theme.text
        } else {
            theme.text_secondary
        };
        let mut item = row()
            .role(SemanticRole::Button)
            .focusable(true)
            .checked(current)
            .label(page.title())
            .h(NAV_ITEM_H)
            .px(theme.space_sm, 0.0)
            .gap(theme.space_sm)
            .align(AlignItems::Center)
            .bg(fill)
            .radius(theme.radius_sm)
            .overflow(Overflow::Hidden)
            .child(
                text(page.title())
                    .font_size(theme.font_sm)
                    .font_weight(if current {
                        FontWeight::Medium
                    } else {
                        FontWeight::Regular
                    })
                    .fg(fg)
                    .text_wrap(false)
                    .flex_grow(1.0)
                    .flex_shrink(1.0)
                    .min_w(0.0),
            );
        if state.is_focused() {
            item = item.border(theme.border_thick, theme.focus_ring);
        }
        item
    }

    /// Scrolling component stage: the page rides a `ScrollState` offset.
    fn stage(&mut self, theme: &Theme, cx: &Cx<'_>, page: El, m: &Metrics) -> El {
        let content_h = cx
            .bounds_of(labels::PAGE_CONTENT)
            .map_or(0.0, |rect| rect.height);
        self.stage_scroll.set_content_height(content_h);
        self.stage_scroll.set_viewport_height(m.stage_view.height);
        let offset = self.stage_scroll.offset();
        let content = page
            .label(labels::PAGE_CONTENT)
            .w(m.page_w)
            .p(m.page_pad)
            .gap(theme.space_md)
            .scroll_offset(-offset);
        let mut layout = row()
            .w(m.stage_w)
            .h(m.body_h)
            .gap(0.0)
            .overflow(Overflow::Hidden)
            .child(
                col()
                    .h(m.body_h)
                    .flex_grow(1.0)
                    .min_w(0.0)
                    .min_h(0.0)
                    .overflow(Overflow::Hidden)
                    .child(content),
            );
        if self.stage_scroll.is_scrollable() {
            layout = layout.child(scrollbar_interactive(
                theme,
                m.body_h,
                &self.stage_scroll,
                cx.state_of(labels::PAGE_SCROLLBAR),
                labels::PAGE_SCROLLBAR,
            ));
        }
        layout
    }

    /// Mounts the open overlays above the base tree, clamped inside the window.
    pub(super) fn top_layers(
        &mut self,
        mut root: El,
        theme: &Theme,
        cx: &Cx<'_>,
        m: &Metrics,
    ) -> El {
        if self.palette_open {
            root = root.child(self.palette_panel(theme, cx, m));
        }
        if self.drawer.is_open() {
            root = root.child(zelo_kit::drawer(
                theme,
                &self.drawer,
                col()
                    .gap(theme.space_sm)
                    .child(
                        text("Drawer body: navigation that stays out of the way until summoned.")
                            .font_size(theme.font_sm)
                            .fg(theme.text_secondary),
                    )
                    .child(button_auto(
                        theme,
                        labels::CLOSE_DRAWER,
                        ButtonVariant::Secondary,
                    )),
            ));
        }
        if self.popover.is_open() {
            root = root.child(zelo_kit::popover(
                theme,
                self.popover_anchor,
                &self.popover,
                col()
                    .gap(theme.space_sm)
                    .child(
                        text("A small anchored panel: actions that belong to the trigger.")
                            .font_size(theme.font_sm)
                            .fg(theme.text_secondary),
                    )
                    .child(button_auto(
                        theme,
                        labels::CLOSE_POPOVER,
                        ButtonVariant::Secondary,
                    )),
            ));
        }
        if self.context_menu.is_open() {
            root = root.child(zelo_kit::context_menu(
                theme,
                &MENU_ITEMS,
                &self.context_menu,
                |label| cx.state_of(label),
            ));
        }
        if self.select_open {
            let selected = self
                .selected_option
                .map(|index| labels::SELECT_OPTIONS[index]);
            let width = (m.content_w * 0.55).clamp(SELECT_MIN_W, SELECT_MAX_W);
            let height = PANEL_PAD * 2.0
                + labels::SELECT_OPTIONS.len() as f32 * SELECT_OPTION_H
                + (labels::SELECT_OPTIONS.len().saturating_sub(1)) as f32 * PANEL_GAP;
            let anchor = self.select_anchor;
            let left = clamp_left(anchor.x, width, m.width);
            let top = clamp_top(anchor.bottom() + OVERLAY_GAP, height, m.height);
            root = root.child(
                select_menu(theme, &labels::SELECT_OPTIONS, selected, width, |option| {
                    cx.state_of(option)
                })
                .at(top, left),
            );
        }
        if self.menu_open {
            let height = menu_panel_height(&MENU_ITEMS);
            let anchor = self.menu_anchor;
            let left = clamp_left(anchor.x, MENU_W, m.width);
            let top = clamp_top(anchor.bottom() + OVERLAY_GAP, height, m.height);
            root = root.child(menu(theme, &MENU_ITEMS, |label| cx.state_of(label)).at(top, left));
        }
        if self.tooltip && !self.dialog_open {
            let anchor = self.tooltip_anchor;
            let left = clamp_left(anchor.x, TOOLTIP_W, m.width);
            root = root.child(tooltip(
                theme,
                &self.tooltip_hint_text,
                Rect::new(left, anchor.y, anchor.width, anchor.height),
            ));
        }
        if self.dialog_open {
            root = root.child(dialog(
                theme,
                "Delete 12 files?",
                text("The catalog dialog traps focus and closes on Escape, however narrow the window is.")
                    .font_size(theme.font_md)
                    .fg(theme.text_secondary),
                row().gap(theme.space_sm).children([
                    button_styled(
                        theme,
                        labels::CANCEL,
                        ButtonVariant::Secondary,
                        cx.state_of(labels::CANCEL),
                    ),
                    button_styled(
                        theme,
                        labels::CONFIRM,
                        ButtonVariant::Primary,
                        cx.state_of(labels::CONFIRM),
                    ),
                ]),
            ));
        } else if let Some(message) = self.toast.clone() {
            root = root.child(toast_styled(
                theme,
                &message,
                cx.state_of(labels::DISMISS_TOAST),
            ));
        }
        root
    }

    /// Recomputes the sidebar groups only when the filter text changed.
    fn refresh_nav_cache(&mut self) {
        let query = self.filter.text();
        if self.nav_query.as_deref() != Some(query) {
            self.nav_query = Some(query.to_owned());
            let lowered = query.to_lowercase();
            self.nav_cache = Category::ALL
                .into_iter()
                .filter_map(|category| {
                    let pages: Vec<PageId> = PageId::ALL
                        .into_iter()
                        .filter(|page| page.in_category(category) && page.matches(&lowered))
                        .collect();
                    (!pages.is_empty()).then_some((category, pages))
                })
                .collect();
        }
    }
}

/// Keycap pill hinting the keyboard shortcut that focuses the filter.
/// Fixed width: `Ctrl+K` is wider than `⌘K`, and a content-sized pill
/// would shift its neighbours between platforms (golden pixels differ).
fn keycap(theme: &Theme, hint: &str) -> El {
    text(hint)
        .font_size(theme.font_xs)
        .font_weight(FontWeight::Medium)
        .fg(theme.text_secondary)
        .text_align(TextAlign::Center)
        .center_vertical(true)
        .text_wrap(false)
        .w(56.0)
        .h(22.0)
        .bg(theme.surface_hover)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_sm)
        .flex_shrink(0.0)
}

/// The platform's shortcut for focusing the sidebar filter.
pub(super) fn shortcut_hint() -> String {
    super::platform::shortcut_hint("K")
}

/// Full height of the sidebar list for `groups`.
fn nav_height(groups: &[(Category, Vec<PageId>)]) -> f32 {
    let mut height = 0.0;
    for (index, (_, pages)) in groups.iter().enumerate() {
        if index > 0 {
            height += NAV_GROUP_GAP;
        }
        height += NAV_GROUP_H;
        height += pages.len() as f32 * NAV_ITEM_H;
        // Each group column has 1 heading + pages.len() items, so pages.len() gaps.
        height += pages.len() as f32 * NAV_GAP;
    }
    height
}

/// Height of the command menu panel, used to clamp it above the window edge.
fn menu_panel_height(items: &[MenuItem<'_>]) -> f32 {
    let mut height = PANEL_PAD * 2.0;
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            height += PANEL_GAP;
        }
        height += if item.is_divider() { 1.0 } else { MENU_ROW_H };
    }
    height
}

/// Clamps an overlay's left edge inside the window.
fn clamp_left(x: f32, width: f32, window: f32) -> f32 {
    let max = (window - width - OVERLAY_MARGIN).max(OVERLAY_MARGIN);
    x.clamp(OVERLAY_MARGIN, max)
}

/// Clamps an overlay's top edge so its panel stays above the window edge.
fn clamp_top(y: f32, height: f32, window: f32) -> f32 {
    let max = (window - height - OVERLAY_MARGIN).max(OVERLAY_MARGIN);
    y.clamp(OVERLAY_MARGIN, max)
}
