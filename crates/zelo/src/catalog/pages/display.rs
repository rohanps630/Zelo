//! Display pages: Text, Badge, Progress, Image, and Divider, each on the
//! shared template with a live preview and a prop-driving playground.

use zelo_core::{
    AlignItems, FlexWrap, FontStyle, FontWeight, IconKind, ImageFit, Overflow, TextAlign,
};
use zelo_kit::{
    ButtonVariant, CalloutTone, ControlSize, El, Theme, badge, button_auto, button_styled, callout,
    checkbox_auto, col, divider, divider_vertical, empty_state, icon_button, image, kbd, progress,
    row, segmented_control, spinner, text,
};

use super::super::Catalog;
use super::super::metrics::Metrics;
use super::super::page::PageId;
use super::super::stage;
use super::super::template::{self, PageSpec};
use crate::app::Cx;

pub(super) fn build(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, m: &Metrics) -> El {
    match catalog.page() {
        PageId::Text => text_page(catalog, theme, cx),
        PageId::Badge => badge_page(catalog, theme, cx),
        PageId::Progress => progress_page(catalog, theme, cx, m),
        PageId::Image => image_page(catalog, theme, cx, m),
        PageId::Divider => divider_page(catalog, theme, cx),
        other => stage::header(theme, other),
    }
}

/// The type scale, the four weights, alignment, and wrapping. The sample
/// copy is a playground prop: typing rewrites every row live.
fn text_page(catalog: &mut Catalog, theme: &Theme, _cx: &Cx<'_>) -> El {
    let sample = {
        let text = catalog.pg_sample.text().trim();
        if text.is_empty() {
            "Zelo paints every glyph on the CPU".to_owned()
        } else {
            text.to_owned()
        }
    };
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
                    text(sample.clone())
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

    // T33d: upright vs italic at the same size/weight. Bundled-font
    // builds synthesize the slant; native builds use a real italic face.
    let styles = stage::chip_row(
        [("Normal", FontStyle::Normal), ("Italic", FontStyle::Italic)]
            .into_iter()
            .map(|(name, style)| {
                text(name)
                    .font_size(theme.font_md)
                    .font_style(style)
                    .fg(theme.text)
            })
            .collect(),
    );

    let alignments = col()
        .gap(theme.space_xs)
        .p(theme.space_sm)
        .bg(if theme.dark { theme.input_bg } else { theme.bg })
        .border(theme.border_hairline, theme.border)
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

    let preview = col()
        .gap(theme.space_md)
        .children(scale_rows)
        .child(weights)
        .child(styles)
        .child(alignments)
        .child(
            text(
                "A paragraph wraps at the content box it is given, so the same copy reflows \
                 from a 320px window to a 1280px one without re-measuring anything by hand. \
                 The CPU engine shapes once per layout flush and reuses the run while only \
                 paint changes.",
            )
            .font_size(theme.font_md)
            .fg(theme.text_secondary),
        );
    let playground = col()
        .gap(theme.space_sm)
        .child(catalog.pg_sample.view_auto(theme, true))
        .child(stage::caption(
            theme,
            "The sample copy above is this field's text, at every step of the type scale.",
        ));
    template::page(
        theme,
        PageId::Text,
        PageSpec::new(
            preview,
            sample.clone(),
            playground,
            format!(
                "text(\"{sample}\")\n    .font_size(theme.font_md)\n    .font_weight(FontWeight::Regular)"
            ),
            &[
                "Tab — reach the sample field",
                "Type — rewrites every scale row live",
            ],
        ),
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// Accent and neutral status pills; label and accent are playground props.
fn badge_page(catalog: &mut Catalog, theme: &Theme, _cx: &Cx<'_>) -> El {
    let label = {
        let text = catalog.pg_badge.text().trim();
        if text.is_empty() {
            "new".to_owned()
        } else {
            text.to_owned()
        }
    };
    let preview = col()
        .gap(theme.space_sm)
        .child(stage::chip_row(vec![
            badge(theme, &label, catalog.badge_accent),
            badge(theme, "stable", false),
            badge(theme, "beta", true),
            badge(theme, "deprecated", false),
            badge(theme, "12", false),
        ]))
        .child(stage::caption(
            theme,
            "Badges are text nodes with a pill radius, so they inherit the type scale.",
        ));
    let playground = col()
        .gap(theme.space_sm)
        .child(catalog.pg_badge.view_auto(theme, true))
        .child(checkbox_auto(
            theme,
            "Accent badge",
            catalog.badge_accent,
            true,
        ));
    template::page(
        theme,
        PageId::Badge,
        PageSpec::new(
            preview,
            label.clone(),
            playground,
            format!("badge(theme, \"{label}\", {})", catalog.badge_accent),
            &["Tab — reach the label field and accent checkbox"],
        ),
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// A determinate bar driven by the playground's Less/More/Reset buttons.
fn progress_page(catalog: &mut Catalog, theme: &Theme, _cx: &Cx<'_>, m: &Metrics) -> El {
    let width = (m.content_w - theme.space_lg * 2.0).max(80.0);
    let percent = format!("{:.0}%", catalog.progress * 100.0);
    let preview = col()
        .gap(theme.space_md)
        .child(progress(theme, catalog.progress, width))
        .child(stage::prop(theme, "Value", &percent));
    let playground = stage::chip_row(vec![
        button_auto(theme, "Less", ButtonVariant::Secondary, true),
        button_auto(theme, "More", ButtonVariant::Secondary, true),
        button_auto(theme, "Reset", ButtonVariant::Secondary, true),
    ]);
    template::page(
        theme,
        PageId::Progress,
        PageSpec::new(
            preview,
            percent,
            playground,
            format!("progress(theme, {:.2}, width)", catalog.progress),
            &["Enter / Space on Less, More, or Reset steps the value"],
        ),
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// A decoded PNG and a raw RGBA8 texture; the fit mode is a playground prop.
fn image_page(catalog: &mut Catalog, theme: &Theme, cx: &Cx<'_>, _m: &Metrics) -> El {
    // Phase 5 (E1): the decoded mark is a 48x48 source; show it at its
    // native 48px instead of a 2.5x bilinear upscale (the raw 8x8
    // gradient texture stretches smoothly by construction).
    let side = 48.0;
    let fit_name = match catalog.image_fit {
        ImageFit::Contain => "Contain",
        ImageFit::Cover => "Cover",
        ImageFit::Fill => "Fill",
    };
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

    let preview = col()
        .gap(theme.space_md)
        .child(previews)
        .child(stage::prop(theme, "Fit", fit_name))
        .child(stage::caption(
            theme,
            "Both images are clipped to their corner radius by the CPU blitter at any DPR.",
        ));
    template::page(
        theme,
        PageId::Image,
        PageSpec::new(
            preview,
            "PNG decoded at startup".to_owned(),
            fits,
            format!("image(id)\n    .image_fit(ImageFit::{fit_name})\n    .w(side).h(side)"),
            &["Enter / Space on a fit chip switches Contain / Cover / Fill"],
        ),
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}

/// Hairlines that stay one physical pixel wide; orientation is a prop.
/// Desktop chrome primitives shown together: icon buttons, keycaps,
/// segmented control, spinner, callout, and empty state.
fn chrome_gallery(theme: &Theme) -> El {
    col()
        .gap(theme.space_md)
        .child(stage::label(theme, "Desktop chrome"))
        .child(
            row()
                .gap(theme.space_sm)
                .align(AlignItems::Center)
                .wrap(FlexWrap::Wrap)
                .children([
                    icon_button(
                        theme,
                        IconKind::Settings,
                        "Settings",
                        ButtonVariant::Secondary,
                        ControlSize::Md,
                        true,
                    ),
                    kbd(theme, "⌘K"),
                    spinner(theme, 0.25, 16.0),
                ]),
        )
        .child(segmented_control(
            theme,
            &["D", "W", "M"],
            1,
            ControlSize::Sm,
        ))
        .child(callout(
            theme,
            CalloutTone::Info,
            "Tip",
            "Hover and focus stay paint-only.",
        ))
        .child(empty_state(
            theme,
            IconKind::Info,
            "Nothing here",
            "Add an item to begin.",
            None,
        ))
}

fn divider_page(catalog: &mut Catalog, theme: &Theme, _cx: &Cx<'_>) -> El {
    let (preview, preview_label, snippet) = if catalog.divider_vertical {
        (
            row()
                .h(56.0)
                .gap(theme.space_md)
                .align(AlignItems::Center)
                .child(text("Left").font_size(theme.font_sm).fg(theme.text))
                .child(divider_vertical(theme))
                .child(
                    text("Right")
                        .font_size(theme.font_sm)
                        .fg(theme.text_secondary),
                ),
            "Left",
            "divider_vertical(theme)",
        )
    } else {
        (
            col()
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
                ),
            "Above the line",
            "divider(theme)",
        )
    };
    let mut horizontal = button_auto(theme, "Horizontal", ButtonVariant::Secondary, true);
    if !catalog.divider_vertical {
        horizontal = horizontal.border(theme.border_thick, theme.focus_ring);
    }
    let mut vertical = button_auto(theme, "Vertical", ButtonVariant::Secondary, true);
    if catalog.divider_vertical {
        vertical = vertical.border(theme.border_thick, theme.focus_ring);
    }
    let playground = col()
        .gap(theme.space_md)
        .child(stage::chip_row(vec![horizontal, vertical]))
        .child(chrome_gallery(theme));
    template::page(
        theme,
        PageId::Divider,
        PageSpec::new(
            preview,
            preview_label.to_owned(),
            playground,
            snippet.to_owned(),
            &["Tab — reach the orientation chips (dividers are not focusable)"],
        ),
        &mut catalog.a11y,
        &mut catalog.copy_snippet,
        &mut catalog.code_panel,
    )
}
