//! Command palette (`Primary+K`): fuzzy page search over the whole
//! catalog, recent pages first, arrows + Enter, Escape closes.
//!
//! Ranking is a pure function of the query and the recents list so it
//! unit-tests without a runtime. The panel itself is built in the shell's
//! top layer; rows paint hover declaratively and are not tab stops (the
//! filter field keeps focus while the palette is open).

use zelo_core::{AlignItems, FontWeight, Overflow, SemanticRole, TextAlign};
use zelo_kit::{El, Theme, col, row, text};

use super::Catalog;
use super::labels;
use super::metrics::Metrics;
use super::page::PageId;
use crate::app::Cx;

/// Prefix of a palette row's label, so rows never collide with sidebar
/// rows (which carry the bare page title) in `state_of`/harness lookups.
pub(super) const ROW_PREFIX: &str = "Palette: ";
/// Maximum rows the palette shows at once.
const MAX_ROWS: usize = 8;
/// Height of one palette row.
const ROW_H: f32 = 36.0;

impl Catalog {
    /// Ranked pages for the current palette query (see module docs).
    pub(super) fn palette_ranked(&self) -> Vec<PageId> {
        rank_pages(self.palette_query.text(), &self.recent_pages)
    }

    /// Page the palette's active row points at, if the palette is open.
    #[must_use]
    pub fn palette_active(&self) -> Option<PageId> {
        self.palette_open
            .then(|| self.palette_ranked().get(self.palette_active).copied())
            .flatten()
    }

    /// True while the command palette is open.
    #[must_use]
    pub fn palette_is_open(&self) -> bool {
        self.palette_open
    }

    /// The centred palette panel: filter field over ranked rows.
    pub(super) fn palette_panel(&self, theme: &Theme, _cx: &Cx<'_>, m: &Metrics) -> El {
        let ranked = self.palette_ranked();
        let shown: Vec<PageId> = ranked.iter().take(MAX_ROWS).copied().collect();
        let rows: Vec<El> = shown
            .iter()
            .enumerate()
            .map(|(index, page)| self.palette_row(theme, *page, index == self.palette_active))
            .collect();
        let header = self.palette_query.view_auto(theme, true);
        let body = if shown.is_empty() {
            col().gap(theme.space_xs).child(header).child(
                text(format!("No page matches “{}”", self.palette_query.text()))
                    .font_size(theme.font_sm)
                    .fg(theme.text_muted)
                    .h(ROW_H),
            )
        } else {
            col().gap(theme.space_xs).child(header).children(rows)
        };
        let width = (560.0_f32).min((m.width - theme.space_lg * 2.0).max(120.0));
        let height = theme.space_md * 2.0
            + theme.control_h
            + theme.space_xs
            + (shown.len().max(1) as f32) * ROW_H
            + (shown.len().saturating_sub(1) as f32) * theme.space_xs;
        let left = ((m.width - width) * 0.5).max(theme.space_md);
        let top = (m.header_h + theme.space_md).min((m.height - height).max(theme.space_md));
        col()
            .w(width)
            .h(height)
            .p(theme.space_md)
            .gap(0.0)
            .bg(theme.surface_elevated)
            .border(theme.border_hairline, theme.border)
            .radius(theme.radius_lg)
            .overflow(Overflow::Hidden)
            .child(body)
            .at(top, left)
    }

    /// One palette row: page title, its category, active-row fill.
    fn palette_row(&self, theme: &Theme, page: PageId, active: bool) -> El {
        let bg = if active {
            theme.accent_subtle
        } else {
            theme.surface_elevated
        };
        row()
            .role(SemanticRole::Button)
            .label(format!("{ROW_PREFIX}{}", page.title()))
            .h(ROW_H)
            .px(theme.space_md, 0.0)
            .gap(theme.space_md)
            .align(AlignItems::Center)
            .bg(bg)
            .hover_bg(theme.surface_hover)
            .radius(theme.radius_sm)
            .overflow(Overflow::Hidden)
            .child(
                text(page.title())
                    .font_size(theme.font_md)
                    .fg(theme.text)
                    .text_wrap(false)
                    .flex_grow(1.0)
                    .min_w(0.0),
            )
            .child(
                text(page.category().title())
                    .font_size(theme.font_xs)
                    .fg(theme.text_secondary)
                    .text_wrap(false),
            )
    }

    /// Moves the palette's active row by `delta`, clamped to the list.
    pub(super) fn palette_move(&mut self, delta: i32) -> bool {
        let len = self.palette_ranked().len();
        if len == 0 {
            return false;
        }
        let next = if delta < 0 {
            self.palette_active.saturating_sub(1)
        } else {
            (self.palette_active + 1).min(len - 1)
        };
        let changed = next != self.palette_active;
        self.palette_active = next;
        changed
    }
}

/// All pages matching `query`, ranked: recents first, then title substring
/// matches, then fuzzy (subsequence) title matches, then category matches.
/// An empty query lists recents first, then every page in `PageId` order.
fn rank_pages(query: &str, recents: &[PageId]) -> Vec<PageId> {
    let lowered = query.to_lowercase();
    let mut out: Vec<PageId> = Vec::new();
    let push = |page: PageId, out: &mut Vec<PageId>| {
        if !out.contains(&page) {
            out.push(page);
        }
    };
    for page in recents {
        if page.matches(&lowered) {
            push(*page, &mut out);
        }
    }
    if lowered.is_empty() {
        for page in PageId::ALL {
            push(page, &mut out);
        }
        return out;
    }
    for page in PageId::ALL {
        if page.title().to_lowercase().contains(&lowered) {
            push(page, &mut out);
        }
    }
    for page in PageId::ALL {
        if is_subsequence(&lowered, &page.title().to_lowercase()) {
            push(page, &mut out);
        }
    }
    for page in PageId::ALL {
        if page.category().title().to_lowercase().contains(&lowered) {
            push(page, &mut out);
        }
    }
    out
}

/// True when every char of `needle` appears in `haystack` in order.
fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut chars = haystack.chars();
    needle
        .chars()
        .all(|want| chars.by_ref().any(|got| got == want))
}

/// Brand block: accent mark + wordmark and strapline.
pub(super) fn brand(theme: &Theme) -> El {
    row()
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .child(brand_mark(theme))
        .child(
            col()
                // Phase 5 (F1): breathing room under the title — the
                // subtitle used to sit 2px below it across every shell.
                .gap(theme.space_xs)
                .overflow(Overflow::Hidden)
                .child(
                    text("Zelo Catalog")
                        .font_size(theme.font_lg)
                        .font_weight(FontWeight::SemiBold)
                        .fg(theme.text)
                        .text_wrap(false),
                )
                .child(
                    text("Every Zelo component, live")
                        .font_size(theme.font_xs)
                        .fg(theme.text_muted)
                        .text_wrap(false),
                ),
        )
}

/// The accent app mark: a rounded square with a bold Z.
pub(super) fn brand_mark(theme: &Theme) -> El {
    text("Z")
        .w(30.0)
        .h(30.0)
        .font_size(theme.font_lg)
        .font_weight(FontWeight::Bold)
        .fg(theme.accent_text)
        .text_align(zelo_core::TextAlign::Center)
        .center_vertical(true)
        .text_wrap(false)
        .bg(theme.accent)
        .radius(theme.radius_sm)
        .flex_shrink(0.0)
}

/// Top-bar search trigger: an input-shaped button that opens the command
/// palette, with the platform shortcut keycap at its right edge.
pub(super) fn search_trigger(theme: &Theme, window_w: f32, mac_primary: bool) -> El {
    let width = (window_w * 0.3).clamp(180.0, 320.0);
    row()
        .role(SemanticRole::Button)
        .focusable(true)
        .label(labels::OPEN_PALETTE)
        .w(width)
        .h(34.0)
        .px(theme.space_md, 0.0)
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .bg(theme.input_bg)
        .border(theme.border_hairline, theme.border_strong)
        .radius(theme.radius_md)
        .hover_bg(theme.surface_hover)
        .focus_ring_width(theme.border_thick)
        .focus_ring_gap(theme.focus_gap)
        .focus_ring_color(theme.focus_ring)
        .overflow(Overflow::Hidden)
        .child(
            text(labels::PALETTE_FIELD)
                .font_size(theme.font_sm)
                .fg(theme.text_muted)
                .text_wrap(false)
                .flex_grow(1.0)
                .flex_shrink(1.0)
                .min_w(0.0),
        )
        .child(keycap(theme, &shortcut_hint(mac_primary)))
}

/// Keycap pill hinting the keyboard shortcut that focuses the filter.
/// Fixed width: `Ctrl+K` is wider than `⌘K`, and a content-sized pill
/// would shift its neighbours between platforms (golden pixels differ).
pub(super) fn keycap(theme: &Theme, hint: &str) -> El {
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
pub(super) fn shortcut_hint(mac_primary: bool) -> String {
    super::platform::shortcut_hint("K", mac_primary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranking_puts_recents_first_then_substring_then_fuzzy() {
        let recents = [PageId::Table, PageId::Button];
        let ranked = rank_pages("tab", &recents);
        assert_eq!(ranked.first(), Some(&PageId::Table));
        assert!(
            ranked.contains(&PageId::Cards),
            "fuzzy t-a-b matches Card & Tabs"
        );
        assert!(!ranked.contains(&PageId::Image));
    }

    #[test]
    fn empty_query_lists_recents_then_everything() {
        let ranked = rank_pages("", &[PageId::Slider]);
        assert_eq!(ranked.first(), Some(&PageId::Slider));
        assert_eq!(ranked.len(), PageId::ALL.len());
    }

    #[test]
    fn subsequence_is_case_insensitive_and_ordered() {
        assert!(is_subsequence("btn", "button"));
        assert!(!is_subsequence("tnb", "button"));
        assert!(is_subsequence("", "anything"));
    }
}
