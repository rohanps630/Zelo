//! Display pages: Text, Badge, Progress, Image, and Divider.

use zelo_core::{AlignItems, FlexWrap, FontWeight, ImageFit, Overflow, TextAlign};
use zelo_kit::{
    ButtonVariant, El, Theme, badge, button_styled, card, col, divider, divider_vertical, image,
    progress, row, text,
};

use super::super::Catalog;
use super::super::metrics::Metrics;
use super::super::page::PageId;
use super::super::stage;
use crate::app::Cx;

pub(super) fn build(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    match catalog.page() {
        PageId::Text => text_page(theme),
        PageId::Badge => badge_page(theme),
        PageId::Progress => progress_page(catalog, theme, cx, m),
        PageId::Image => image_page(catalog, theme, cx, m),
        PageId::Divider => divider_page(theme),
        other => stage::header(theme, other),
    }
}

/// The type scale, the four weights, alignment, and wrapping.
fn text_page(theme: &Theme) -> El {
    let scale = [
        ("font_xs", theme.font_xs, FontWeight::Regular),
        ("font_sm", theme.font_sm, FontWeight::Regular),
        ("font_md", theme.font_md, FontWeight::Regular),
        ("font_lg", theme.font_lg, FontWeight::SemiBold),
        ("font_title", theme.font_title, FontWeight::SemiBold),
        ("font_heading", theme.font_heading, FontWeight::Bold),
    ];
    let scale_rows: Vec<El> = scale
        .iter()
        .map(|(name, size, weight)| {
            row()
                .gap(theme.space_sm)
                .align(AlignItems::Center)
                .overflow(Overflow::Hidden)
                .child(
                    text(*name)
                        .font_size(theme.font_xs)
                        .fg(theme.text_muted)
                        .w(84.0)
                        .text_wrap(false),
                )
                .child(
                    text("Zelo paints every glyph on the CPU")
                        .font_size(*size)
                        .font_weight(*weight)
                        .fg(theme.text)
                        .flex_grow(1.0)
                        .flex_shrink(1.0)
                        .min_w(0.0),
                )
        })
        .collect();

    let weights = stage::chip_row(
        [
            ("Regular", FontWeight::Regular),
            ("Medium", FontWeight::Medium),
            ("SemiBold", FontWeight::SemiBold),
            ("Bold", FontWeight::Bold),
        ]
        .into_iter()
        .map(|(name, weight)| {
            text(name)
                .font_size(theme.font_md)
                .font_weight(weight)
                .fg(theme.text)
        })
        .collect(),
    );

    let alignments = col()
        .gap(theme.space_xs)
        .p(theme.space_sm)
        .bg(theme.input_bg)
        .radius(theme.radius_sm)
        .children([
            text("Start aligned")
                .font_size(theme.font_sm)
                .fg(theme.text_secondary)
                .text_align(TextAlign::Start),
            text("Centered")
                .font_size(theme.font_sm)
                .fg(theme.text_secondary)
                .text_align(TextAlign::Center),
            text("End aligned")
                .font_size(theme.font_sm)
                .fg(theme.text_secondary)
                .text_align(TextAlign::End),
        ]);

    stage::page(
        theme,
        PageId::Text,
        [
            card(theme, "Type scale", col().gap(theme.space_xs).children(scale_rows)),
            card(
                theme,
                "Weights",
                col()
                    .gap(theme.space_sm)
                    .child(weights)
                    .child(stage::caption(
                        theme,
                        "Weights resolve through the same shaping engine that measures the run.",
                    )),
            ),
            card(
                theme,
                "Alignment",
                col()
                    .gap(theme.space_sm)
                    .child(alignments)
                    .child(stage::caption(
                        theme,
                        "Alignment positions glyphs inside the measured run; layout stays logical f32.",
                    )),
            ),
            card(
                theme,
                "Wrapping",
                col().gap(theme.space_sm).child(
                    text(
                        "A paragraph wraps at the content box it is given, so the same copy reflows \
                         from a 320px window to a 1280px one without re-measuring anything by hand. \
                         The CPU engine shapes once per layout flush and reuses the run while only \
                         paint changes.",
                    )
                    .font_size(theme.font_md)
                    .fg(theme.text_secondary),
                ),
            ),
        ],
    )
}

/// Accent and neutral status pills.
fn badge_page(theme: &Theme) -> El {
    let pills = stage::chip_row(vec![
        badge(theme, "new", true),
        badge(theme, "stable", false),
        badge(theme, "beta", true),
        badge(theme, "deprecated", false),
        badge(theme, "12", false),
    ]);
    let body = col().gap(theme.space_sm).children([
        pills,
        row()
            .gap(theme.space_sm)
            .align(AlignItems::Center)
            .wrap(FlexWrap::Wrap)
            .children([
                badge(theme, "accent", true),
                text("announces information; the tint is an alpha fill over the card.")
                    .font_size(theme.font_sm)
                    .fg(theme.text_secondary)
                    .flex_grow(1.0)
                    .flex_shrink(1.0)
                    .min_w(0.0),
            ]),
    ]);
    stage::page(
        theme,
        PageId::Badge,
        [card(
            theme,
            "Status pills",
            col().gap(theme.space_md).child(body).child(stage::caption(
                theme,
                "Badges are text nodes with a pill radius, so they inherit the type scale.",
            )),
        )],
    )
}

/// A determinate bar driven by the page's own buttons.
fn progress_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    let width = (m.content_w - theme.space_lg * 2.0).max(80.0);
    let bar = progress(theme, catalog.progress, width);
    let controls = stage::chip_row(vec![
        button_styled(theme, "Less", ButtonVariant::Secondary, cx.state_of("Less")),
        button_styled(theme, "More", ButtonVariant::Secondary, cx.state_of("More")),
        button_styled(
            theme,
            "Reset",
            ButtonVariant::Secondary,
            cx.state_of("Reset"),
        ),
    ]);
    let body = col()
        .gap(theme.space_md)
        .child(bar)
        .child(controls)
        .child(stage::prop(
            theme,
            "Value",
            &format!("{:.0}%", catalog.progress * 100.0),
        ))
        .child(stage::caption(
            theme,
            "The bar and its caption are the same value: one source of truth for paint and semantics.",
        ));
    stage::page(
        theme,
        PageId::Progress,
        [card(theme, "Live progress", body)],
    )
}

/// A decoded PNG and a raw RGBA8 texture, with the three fit modes.
fn image_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    let side = (m.content_w - theme.space_lg * 2.0).clamp(64.0, 120.0);
    let fits = stage::chip_row(
        [
            ("Contain", ImageFit::Contain),
            ("Cover", ImageFit::Cover),
            ("Fill", ImageFit::Fill),
        ]
        .into_iter()
        .map(|(label, fit)| {
            let variant = if catalog.image_fit == fit {
                ButtonVariant::Primary
            } else {
                ButtonVariant::Secondary
            };
            button_styled(theme, label, variant, cx.state_of(label))
        })
        .collect(),
    );

    let mut previews = row()
        .gap(theme.space_md)
        .align(AlignItems::Start)
        .wrap(FlexWrap::Wrap);
    if let Some(id) = catalog.image_png {
        previews = previews.child(
            col()
                .gap(theme.space_xs)
                .child(
                    image(id)
                        .image_fit(catalog.image_fit)
                        .w(side)
                        .h(side)
                        .radius(theme.radius_md),
                )
                .child(stage::caption(theme, "PNG decoded at startup")),
        );
    }
    if let Some(id) = catalog.image_rgba {
        previews = previews.child(
            col()
                .gap(theme.space_xs)
                .child(
                    image(id)
                        .image_fit(catalog.image_fit)
                        .w(side)
                        .h(side)
                        .radius(theme.radius_full),
                )
                .child(stage::caption(theme, "Raw RGBA8 texture")),
        );
    }
    if catalog.image_png.is_none() && catalog.image_rgba.is_none() {
        previews = previews.child(stage::caption(theme, "No texture was uploaded"));
    }

    let body = col()
        .gap(theme.space_md)
        .child(previews)
        .child(fits)
        .child(stage::prop(
            theme,
            "Fit",
            match catalog.image_fit {
                ImageFit::Contain => "Contain",
                ImageFit::Cover => "Cover",
                ImageFit::Fill => "Fill",
            },
        ))
        .child(stage::caption(
            theme,
            "Both images are clipped to their corner radius by the CPU blitter at any DPR.",
        ));
    stage::page(theme, PageId::Image, [card(theme, "Image", body)])
}

/// Hairlines that stay one physical pixel wide.
fn divider_page(theme: &Theme) -> El {
    let stacked = col()
        .gap(theme.space_sm)
        .child(
            text("Above the line")
                .font_size(theme.font_sm)
                .fg(theme.text),
        )
        .child(divider(theme))
        .child(
            text("Below the line")
                .font_size(theme.font_sm)
                .fg(theme.text_secondary),
        );
    let split = row()
        .h(56.0)
        .gap(theme.space_md)
        .align(AlignItems::Center)
        .child(text("Left").font_size(theme.font_sm).fg(theme.text))
        .child(divider_vertical(theme))
        .child(
            text("Right")
                .font_size(theme.font_sm)
                .fg(theme.text_secondary),
        );
    stage::page(
        theme,
        PageId::Divider,
        [
            card(theme, "Horizontal", stacked),
            card(
                theme,
                "Vertical",
                col()
                    .gap(theme.space_sm)
                    .child(split)
                    .child(stage::caption(
                        theme,
                        "A hairline keeps its single physical pixel and never shrinks in a squeezed row.",
                    )),
            ),
        ],
    )
}
