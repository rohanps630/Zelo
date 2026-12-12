//! Deterministic shell geometry: every region is derived from the viewport, so a
//! pointer handler and the view it is reacting to agree on exact rectangles.
//!
//! The catalog never guesses at a scrollable height. The header, the body, the
//! sidebar column, and the stage viewport are all computed here from the viewport
//! size and the split ratio, which keeps the layout free of one-frame measurement
//! lag and keeps `320px` rendering with no invariant violations.

use zelo_core::{Rect, Size};
use zelo_kit::Theme;

/// Width below which the catalog collapses to a single column.
pub(super) const COMPACT_WIDTH: f32 = 640.0;
/// Height of the desktop top bar.
const HEADER_H: f32 = 64.0;
/// Height of the compact top bar, which stacks the brand and the two buttons.
const COMPACT_HEADER_H: f32 = 88.0;
/// Width of a scrollbar lane, matching `scrollbar_interactive`.
pub(super) const SCROLLBAR_W: f32 = 12.0;
/// Hit thickness of the `split_pane` divider handle (Phase 4, C4): the
/// 12px strip matches the kit handle exactly — the painted line is 1px
/// centred in it.
const SPLIT_HANDLE_W: f32 = 12.0;
/// Horizontal padding of the sidebar column.
const SIDEBAR_PAD: f32 = 12.0;
/// Height of the sidebar's search field.
pub(super) const SEARCH_H: f32 = 34.0;

/// Screen regions of the catalog shell for one frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Metrics {
    pub width: f32,
    pub height: f32,
    pub compact: bool,
    pub header_h: f32,
    /// Height left for the body (sidebar, stage, or both).
    pub body_h: f32,
    /// Width of the sidebar column.
    pub sidebar_w: f32,
    /// Left edge of the stage column.
    pub stage_x: f32,
    /// Width of the stage column, scrollbar lane included.
    pub stage_w: f32,
    /// Width of the stage content column (the stage minus its scrollbar lane).
    pub page_w: f32,
    /// Width available to a page's cards (the page minus its own padding).
    pub content_w: f32,
    /// Padding between the stage edge and a page's cards.
    pub page_pad: f32,
    /// Scrollable rectangle of the sidebar's page list.
    pub sidebar_view: Rect,
    /// Scrollable rectangle of the stage.
    pub stage_view: Rect,
}

impl Metrics {
    /// Computes the shell geometry for `viewport` at a `ratio` split.
    #[must_use]
    pub(super) fn compute(viewport: Size, ratio: f32, theme: &Theme) -> Self {
        let width = viewport.width.max(1.0);
        let height = viewport.height.max(1.0);
        let compact = width < COMPACT_WIDTH;
        let header_h = if compact { COMPACT_HEADER_H } else { HEADER_H };
        let body_h = (height - header_h).max(1.0);
        let page_pad = if compact { 12.0 } else { theme.space_xl };
        let (sidebar_w, stage_x, stage_w) = if compact {
            (width, 0.0, width)
        } else {
            let usable = (width - SPLIT_HANDLE_W).max(1.0);
            let sidebar = usable * ratio.clamp(0.0, 1.0);
            (
                sidebar,
                sidebar + SPLIT_HANDLE_W,
                (usable - sidebar).max(1.0),
            )
        };
        let page_w = (stage_w - SCROLLBAR_W).max(1.0);
        let content_w = (page_w - page_pad * 2.0).max(1.0);
        let nav_h = (body_h - SIDEBAR_PAD * 2.0 - SEARCH_H - theme.space_sm).max(1.0);
        let sidebar_view = Rect::new(
            SIDEBAR_PAD,
            header_h + SIDEBAR_PAD + SEARCH_H + theme.space_sm,
            (sidebar_w - SIDEBAR_PAD * 2.0 - SCROLLBAR_W).max(1.0),
            nav_h,
        );
        let stage_view = Rect::new(stage_x, header_h, page_w, body_h);
        Self {
            width,
            height,
            compact,
            header_h,
            body_h,
            sidebar_w,
            stage_x,
            stage_w,
            page_w,
            content_w,
            page_pad,
            sidebar_view,
            stage_view,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_width_keeps_the_body_inside_the_viewport() {
        let theme = Theme::dark();
        for width in [320.0_f32, 800.0, 1280.0] {
            let metrics = Metrics::compute(Size::new(width, 800.0), 0.32, &theme);
            assert!(metrics.header_h + metrics.body_h <= 800.0 + f32::EPSILON);
            if metrics.compact {
                assert_eq!(metrics.stage_x, 0.0);
                assert!((metrics.stage_w - width).abs() < f32::EPSILON);
            } else {
                assert!(
                    (metrics.sidebar_w + metrics.stage_w + SPLIT_HANDLE_W - width).abs() < 0.01
                );
                assert!(metrics.sidebar_w > 0.0 && metrics.stage_w > 0.0);
            }
            assert!(metrics.sidebar_view.right() <= width);
            assert!(metrics.stage_view.right() <= width + f32::EPSILON);
            assert!(metrics.content_w > 0.0);
        }
    }
}
