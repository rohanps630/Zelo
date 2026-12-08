//! Page dispatch: one builder per category, chosen by the open page.
//!
//! Each builder returns the whole stage for its pages — header, live preview, and
//! the controls that drive it — so a page never assembles itself anywhere else.

mod data;
mod display;
mod fields;
mod inputs;
mod layout;
mod overlays;
mod overview;
pub(super) mod stateful;

use zelo_kit::{El, Theme};

use super::Catalog;
use super::metrics::Metrics;
use super::page::PageId;
use crate::app::Cx;

/// Builds the live stage for the page the catalog has open.
pub(super) fn page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    match catalog.page() {
        PageId::Overview => overview::build(catalog, theme, cx, m),
        PageId::Text | PageId::Badge | PageId::Progress | PageId::Image | PageId::Divider => {
            display::build(catalog, theme, cx, m)
        }
        PageId::Button | PageId::Toggles | PageId::Selection => {
            inputs::build(catalog, theme, cx, m)
        }
        PageId::Slider | PageId::TextFields | PageId::Select => {
            fields::build(catalog, theme, cx, m)
        }
        PageId::Table | PageId::VirtualList => data::build(catalog, theme, cx, m),
        PageId::Dialog | PageId::Toast | PageId::Menu | PageId::Tooltip => {
            overlays::build(catalog, theme, cx, m)
        }
        PageId::Cards | PageId::ScrollView | PageId::SplitPane | PageId::Worker => {
            layout::build(catalog, theme, cx, m)
        }
        PageId::Stateful => stateful::build(catalog, theme, cx, m),
    }
}
