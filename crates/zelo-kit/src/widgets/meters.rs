//! Meter widgets: the determinate progress bar and the status badge pill,
//! split out of `controls` to keep both files focused.

use zelo_core::{AlignSelf, FontWeight, SemanticRole, TextAlign};

use crate::{El, Theme};

use super::controls::TRACK_THICKNESS;

/// Vertical padding scale inside a badge pill.
const CAPTION_HEIGHT: f32 = 6.0;
/// Height of a status badge.
const BADGE_HEIGHT: f32 = 20.0;

/// Progress bar with a recessed track and a percentage caption flush
/// with the bar's start edge (Phase 4, C3): the caption's left edge is
/// the bar's left edge, never a full-width right-aligned node floating
/// under a shorter bar.
///
/// The bar itself carries no accessible name; use [`progress_labeled`]
/// (or `.label(..)` on the returned element's bar) so assistive
/// technology can announce what is progressing.
#[must_use]
#[track_caller]
pub fn progress(theme: &Theme, value: f32, width: f32) -> El {
    progress_labeled(theme, "", value, width)
}

/// [`progress`] with an accessible name on the progress bar node.
#[must_use]
#[track_caller]
pub fn progress_labeled(theme: &Theme, label: &str, value: f32, width: f32) -> El {
    let value = crate::el::finite_or_zero(value).clamp(0.0, 1.0);
    let percent = (value * 100.0).round() as i32;
    let caption = (TRACK_THICKNESS * 1.2).max(4.0);
    crate::col().gap(theme.space_sm).w(width).children([
        El::new()
            .role(SemanticRole::ProgressBar)
            .label(label)
            .numeric(f64::from(value), 0.0, 1.0)
            .h(caption)
            .w(width)
            .bg(theme.border)
            .radius(theme.radius_full)
            .child(
                El::new()
                    .h(caption)
                    .w(width * value)
                    .bg(theme.accent)
                    .radius(theme.radius_full),
            ),
        crate::text(format!("{percent}%"))
            .font_size(theme.font_xs)
            .fg(theme.text_secondary)
            .text_align(TextAlign::Start)
            .align_self(AlignSelf::Start),
    ])
}

/// Small status pill: accent reads as informational, neutral as idle.
/// The pill is fit-content in a row (its natural context). In a
/// stretch-aligned column the caller pins it with
/// `.align_self(AlignSelf::Start)` so the column cannot stretch it into
/// a wide centered pill (Phase 4, C3 — Overview does).
#[must_use]
#[track_caller]
pub fn badge(theme: &Theme, label: &str, accent: bool) -> El {
    let (bg, fg) = if accent {
        (theme.accent_subtle, theme.accent_on_subtle())
    } else {
        (theme.surface_hover, theme.text_secondary)
    };
    crate::text(label)
        .font_size(theme.font_xs)
        // Phase 5 (F1): badges read at Regular weight — the old Medium
        // pill (faux-bold before P1's real faces) shouted over the
        // 17px titles it sits beside.
        .font_weight(FontWeight::Regular)
        .fg(fg)
        .text_align(TextAlign::Center)
        .center_vertical(true)
        .px(theme.space_sm, CAPTION_HEIGHT * 0.5)
        .h(BADGE_HEIGHT)
        .bg(bg)
        .radius(theme.radius_full)
}
