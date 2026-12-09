//! Overview page: the whole catalog at a glance, with a chip for every page.

use zelo_kit::{ButtonVariant, El, Theme, button_styled, card, col, text};

use super::super::metrics::Metrics;
use super::super::page::{Category, PageId};
use super::super::stage;
use super::super::{Catalog, labels};
use crate::app::Cx;

pub(super) fn build(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    let groups: Vec<El> = Category::ALL
        .into_iter()
        .filter_map(|category| {
            let chips: Vec<El> = PageId::ALL
                .into_iter()
                .filter(|page| page.in_category(category))
                .map(|page| {
                    let label = format!("{}{}", labels::OPEN_PREFIX, page.title());
                    button_styled(theme, &label, ButtonVariant::Secondary, cx.state_of(&label))
                })
                .collect();
            (!chips.is_empty()).then(|| {
                col()
                    .gap(theme.space_xs)
                    .child(stage::label(theme, category.title()))
                    .child(stage::chip_row(chips))
            })
        })
        .collect();

    let grid = card(
        theme,
        "Every component",
        col().gap(theme.space_md).children(groups),
    );
    let layout = if m.compact {
        "Compact column"
    } else {
        "Split pane"
    };
    let metadata = card(
        theme,
        "Live state",
        col().gap(6.0).children([
            stage::prop(
                theme,
                "Theme",
                if catalog.is_dark() { "Dark" } else { "Light" },
            ),
            stage::prop(theme, "Scale", &format!("{:.1}x", cx.scale_factor)),
            stage::prop(
                theme,
                "Viewport",
                &format!("{:.0} × {:.0}", m.width, m.height),
            ),
            stage::prop(theme, "Mounted nodes", &format!("{}", cx.arena.len())),
            stage::prop(theme, "Pages", &format!("{}", PageId::ALL.len())),
            stage::prop(theme, "Layout", layout),
            stage::prop(theme, "Search", &super::super::shell::shortcut_hint()),
        ]),
    );
    let intro = text(
        "Every page is the real runtime: hover, press, focus, layout, and paint all go through \
         zelo::app::App, and each panel is a live control rather than a screenshot.",
    )
    .font_size(theme.font_sm)
    .fg(theme.text_secondary);
    stage::page(theme, PageId::Overview, [intro, grid, metadata])
}
