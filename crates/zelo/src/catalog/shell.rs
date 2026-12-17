//! The catalog shell: top bar, resizable sidebar, scrollable stage, and the
//! top-layer overlays every page can open.
//!
//! The shell is the only place that knows the window's geometry. It derives the
//! sidebar, the split divider, and the stage from [`Metrics`], so a 320px window
//! collapses to one column with no clipped controls and no one-frame lag while a
//! scrollable region measures itself.

use zelo_core::{AlignItems, Color, Edges, FontWeight, Overflow, SemanticRole, Size};
use zelo_kit::{
    ButtonVariant, ControlSize, El, SplitOrientation, Theme, badge, button_auto, button_sized, col,
    dialog, dropdown_panel_width, menu_auto, menu_size, popover_in_viewport, row,
    scrollbar_interactive_auto, select_menu_auto, split_pane_auto, text, toast_auto,
    tooltip_in_viewport,
};

use super::metrics::Metrics;
use super::page::{Category, PageId};
use super::{Catalog, MENU_ITEMS, OVERLAY_GAP, labels};
use crate::app::Cx;

// Sidebar page rows use `theme.row_h` (Phase 4, H11).
/// Height of a sidebar category heading.
const NAV_GROUP_H: f32 = 20.0;
/// Gap between two page rows inside a category.
const NAV_GAP: f32 = 2.0;
/// Gap between two categories.
const NAV_GROUP_GAP: f32 = 10.0;
/// Expected size of the shell popover panel, for viewport placement:
/// its content column is fixed 240px wide (+ `space_md` padding =
/// 264) and the wrapped caption plus button stack to roughly 104px
/// tall at builtin-theme padding. Placement only — the panel still
/// sizes to its content.
const POPOVER_SIZE: Size = Size::new(264.0, 104.0);
/// Assumed tooltip width when it is clamped against the right edge.
const TOOLTIP_W: f32 = 190.0;
/// Margin an anchored overlay keeps from the window edge.
const OVERLAY_MARGIN: f32 = 8.0;

impl Catalog {
    /// Desktop or compact top bar: brand, version badge, shortcut hint, and the
    /// live theme toggle (plus the page-list toggle on a compact window).
    pub(super) fn top_bar(&mut self, theme: &Theme, _cx: &Cx<'_>, m: &Metrics) -> El {
        let mode = self.theme_label();
        // Declarative: hovering the top bar must not rebuild the view.
        let theme_button = button_auto(theme, mode, ButtonVariant::Primary, true).flex_grow(1.0);
        if m.compact {
            let list_button =
                button_auto(theme, labels::COMPONENTS, ButtonVariant::Secondary, true)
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
                        .child(super::palette::brand_mark(theme))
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
                    .child(super::palette::brand(theme))
                    .child(super::palette::search_trigger(
                        theme,
                        m.width,
                        self.mac_primary,
                    ))
                    .child(row().flex_grow(1.0).min_w(0.0))
                    .child(
                        button_sized(
                            theme,
                            labels::BACK,
                            ButtonVariant::Ghost,
                            ControlSize::Sm,
                            self.can_back(),
                        )
                        .flex_shrink(0.0),
                    )
                    .child(
                        button_sized(
                            theme,
                            labels::FORWARD,
                            ButtonVariant::Ghost,
                            ControlSize::Sm,
                            self.can_forward(),
                        )
                        .flex_shrink(0.0),
                    )
                    .child(badge(theme, concat!("v", env!("CARGO_PKG_VERSION")), true))
                    .child(
                        button_sized(theme, mode, ButtonVariant::Primary, ControlSize::Sm, true)
                            .flex_shrink(0.0),
                    ),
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
                split_pane_auto(
                    theme,
                    SplitOrientation::Horizontal,
                    labels::SIDEBAR_DIVIDER,
                    &self.split,
                    sidebar,
                    stage,
                )
                .w(m.width)
                .h(m.body_h),
            )
    }

    /// Filterable page list: a search field over a scrolling, grouped index.
    fn sidebar(&mut self, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
        self.refresh_nav_cache();
        let content_h = nav_height(&self.nav_cache, theme.row_h);
        self.sidebar_scroll
            .set_viewport_height(m.sidebar_view.height);
        self.sidebar_scroll.set_content_height(content_h);
        let offset = self.sidebar_scroll.offset();
        let list = self.nav_list(theme, cx, &self.nav_cache);
        let mut nav_row = row()
            .w((m.sidebar_w - theme.space_md * 2.0).max(1.0))
            .h(m.sidebar_view.height)
            // Keep the scrollbar thumb clear of the active nav pill's edge.
            .gap(theme.space_xs)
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
            nav_row = nav_row.child(scrollbar_interactive_auto(
                theme,
                m.sidebar_view.height,
                &self.sidebar_scroll,
                labels::SIDEBAR_SCROLLBAR,
            ));
        }
        col()
            .w(m.sidebar_w)
            .h(m.body_h)
            .p(theme.space_md)
            .gap(theme.space_sm)
            // Phase 5: the sidebar is a surface panel on the canvas
            // (its hover fill then steps >= 1.08 from its own host).
            .bg(theme.surface)
            .overflow(Overflow::Hidden)
            .child(self.filter.view_auto(theme, true))
            .child(nav_row)
    }

    /// Grouped page index, filtered by the search field's query.
    ///
    /// Phase 6 (J2): one flat `List` named "Pages" — category headings
    /// are `Heading` nodes interleaved with the `ListItem` page rows in
    /// visual order, so assistive tech navigates a list with a selected
    /// page instead of 32 toggle buttons. Geometry is unchanged: the
    /// flat column's uniform `NAV_GAP` plus a heading top margin of
    /// `NAV_GROUP_GAP - NAV_GAP` (except the first heading) reproduces
    /// the old per-section columns exactly, which `nav_height` already
    /// accounts for.
    fn nav_list(&self, theme: &Theme, cx: &Cx<'_>, groups: &[(Category, Vec<PageId>)]) -> El {
        if groups.is_empty() {
            return col().gap(NAV_GAP).child(
                text(format!("No component matches “{}”", self.filter.text()))
                    .font_size(theme.font_sm)
                    .fg(theme.text_muted)
                    .h(theme.row_h * 2.0),
            );
        }
        let mut children: Vec<El> = Vec::new();
        for (index, (category, pages)) in groups.iter().enumerate() {
            let mut heading = text(category.title().to_uppercase())
                .role(SemanticRole::Heading)
                .level(0)
                .font_size(theme.font_xs)
                .font_weight(FontWeight::SemiBold)
                .fg(theme.text_muted)
                .h(NAV_GROUP_H)
                .center_vertical(true)
                .text_wrap(false);
            if index > 0 {
                heading = heading.margin(Edges {
                    top: NAV_GROUP_GAP - NAV_GAP,
                    right: 0.0,
                    bottom: 0.0,
                    left: 0.0,
                });
            }
            children.push(heading);
            children.extend(pages.iter().map(|page| self.nav_item(theme, cx, *page)));
        }
        col()
            .role(SemanticRole::List)
            .label(labels::PAGE_LIST)
            .gap(NAV_GAP)
            .children(children)
    }

    /// One page row in the "Pages" list, selected when it is the open
    /// page (the `checked` flag publishes as selected for `ListItem`).
    /// Fully declarative: hover/press/focus paint through interaction
    /// styles, so hovering the sidebar never rebuilds the view. As a
    /// roving list the rows share one Tab stop (the selected row) with
    /// Up/Down/Home/End/typeahead moving focus, in visual order.
    fn nav_item(&self, theme: &Theme, _cx: &Cx<'_>, page: PageId) -> El {
        let current = self.page == page;
        let fill = if current {
            theme.accent_subtle
        } else {
            Color::TRANSPARENT
        };
        let fg = if current {
            theme.text
        } else {
            theme.text_secondary
        };
        row()
            .role(SemanticRole::ListItem)
            .focusable(true)
            .checked(current)
            .label(page.title())
            .h(theme.row_h)
            .px(theme.space_sm, 0.0)
            .gap(theme.space_sm)
            .align(AlignItems::Center)
            .bg(fill)
            .hover_bg(theme.surface_hover)
            .active_bg(theme.surface_active)
            .focus_border_width(theme.border_thick)
            .focus_border_color(theme.focus_ring)
            .radius(theme.radius_sm)
            .overflow(Overflow::Hidden)
            .child(
                El::new()
                    .w(3.0)
                    .h(16.0)
                    .bg(if current {
                        theme.accent
                    } else {
                        Color::TRANSPARENT
                    })
                    .radius(theme.radius_full),
            )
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
            )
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
            layout = layout.child(scrollbar_interactive_auto(
                theme,
                m.body_h,
                &self.stage_scroll,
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
                col().gap(theme.space_sm).child(
                    text("Drawer body: navigation that stays out of the way until summoned.")
                        .font_size(theme.font_sm)
                        .fg(theme.text_secondary),
                ),
            ));
        }
        if self.popover.is_open() {
            root = root.child(popover_in_viewport(
                theme,
                self.popover_anchor,
                POPOVER_SIZE,
                Size::new(m.width, m.height),
                &self.popover,
                col()
                    .w(240.0)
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
                        true,
                    )),
            ));
        }
        if self.context_menu.is_open() {
            root = root.child(zelo_kit::context_menu_auto_in_viewport(
                theme,
                &MENU_ITEMS,
                &self.context_menu,
                Size::new(m.width, m.height),
            ));
        }
        if self.select_open {
            let selected = self
                .selected_option
                .map(|index| labels::SELECT_OPTIONS[index]);
            let anchor = self.select_anchor;
            // Phase 4 (C2): the panel is exactly the trigger's width,
            // clamped inside the window — never an independent width.
            let width = dropdown_panel_width(anchor.width, m.width);
            let height = theme.space_xs * 2.0
                + labels::SELECT_OPTIONS.len() as f32 * theme.option_h
                + (labels::SELECT_OPTIONS.len().saturating_sub(1)) as f32 * theme.space_xs * 0.5;
            let left = clamp_left(anchor.x, width, m.width);
            let top = clamp_top(anchor.bottom() + OVERLAY_GAP, height, m.height);
            root = root.child(
                select_menu_auto(theme, &labels::SELECT_OPTIONS, selected, width).at(top, left),
            );
        }
        if self.menu_open {
            let panel = menu_size(theme, &MENU_ITEMS);
            let anchor = self.menu_anchor;
            let left = clamp_left(anchor.x, panel.width, m.width);
            let top = clamp_top(anchor.bottom() + OVERLAY_GAP, panel.height, m.height);
            root = root.child(menu_auto(theme, &MENU_ITEMS).at(top, left));
        }
        if self.tooltip && !self.dialog_open {
            let anchor = self.tooltip_anchor;
            root = root.child(tooltip_in_viewport(
                theme,
                &self.tooltip_hint_text,
                anchor,
                TOOLTIP_W,
                Size::new(m.width, m.height),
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
                    button_auto(theme, labels::CANCEL, ButtonVariant::Secondary, true),
                    button_auto(theme, labels::CONFIRM, ButtonVariant::Primary, true),
                ]),
            ));
        } else if let Some(message) = self.toast.clone() {
            root = root.child(toast_auto(theme, &message, true));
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

/// Full height of the sidebar list for `groups`.
fn nav_height(groups: &[(Category, Vec<PageId>)], row_h: f32) -> f32 {
    let mut height = 0.0;
    for (index, (_, pages)) in groups.iter().enumerate() {
        if index > 0 {
            height += NAV_GROUP_GAP;
        }
        height += NAV_GROUP_H;
        height += pages.len() as f32 * row_h;
        // Each group column has 1 heading + pages.len() items, so pages.len() gaps.
        height += pages.len() as f32 * NAV_GAP;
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
