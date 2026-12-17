//! Everyday desktop chrome primitives: icon buttons, keycaps, segmented
//! controls, empty states, callouts, and a deterministic spinner.
//!
//! All are pure `El` builders: hover/press/focus stay declarative so moving
//! the pointer never rebuilds the view.

use zelo_core::{
    AlignItems, Color, FontFamily, FontWeight, IconKind, JustifyContent, SemanticRole, TextAlign,
};

use crate::{ButtonVariant, ControlSize, El, Theme, text};

/// Tone of a [`callout`]: picks the tint, bar, and leading glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalloutTone {
    /// Neutral informational tint.
    Info,
    /// Amber caution tint.
    Warning,
    /// Red error tint.
    Danger,
    /// Green confirmation tint.
    Success,
}

/// Square icon button: a `control_height(size)` hit target with a centred
/// 14–16px glyph and the same declarative states as a labelled button.
#[must_use]
#[track_caller]
pub fn icon_button(
    theme: &Theme,
    icon: IconKind,
    label: &str,
    variant: ButtonVariant,
    size: ControlSize,
    enabled: bool,
) -> El {
    let side = theme.control_height(size);
    let glyph = if size == ControlSize::Xs { 14.0 } else { 16.0 };
    let (rest, hover, active, fg, border) = match variant {
        ButtonVariant::Primary => (
            theme.accent,
            theme.accent_hover,
            theme.accent_active,
            theme.accent_text,
            Color::TRANSPARENT,
        ),
        ButtonVariant::Secondary => (
            if theme.dark {
                theme.surface_elevated
            } else {
                theme.surface
            },
            theme.surface_hover,
            theme.surface_active,
            theme.text,
            theme.border_strong,
        ),
        ButtonVariant::Destructive => (
            theme.danger,
            theme.danger_hover,
            theme.danger,
            theme.accent_text,
            Color::TRANSPARENT,
        ),
        ButtonVariant::Tonal | ButtonVariant::Ghost => (
            Color::TRANSPARENT,
            theme.surface_hover,
            theme.surface_active,
            theme.text_secondary,
            Color::TRANSPARENT,
        ),
    };
    let (bg, ink) = if enabled {
        (rest, fg)
    } else {
        (theme.surface, theme.text_muted)
    };
    let mut el = El::new()
        .role(SemanticRole::Button)
        .label(label)
        .focusable(enabled)
        .disabled(!enabled)
        .w(side)
        .h(side)
        .bg(bg)
        .fg(ink)
        .border(theme.border_hairline, border)
        .radius(theme.radius_sm)
        .align(AlignItems::Center)
        .justify(JustifyContent::Center)
        // `fg` does not inherit: paint the icon's ink on the glyph node itself.
        .child(
            El::new()
                .w(glyph)
                .h(glyph)
                .fg(ink)
                .icon(icon)
                .flex_shrink(0.0),
        );
    if enabled {
        el = el
            .hover_bg(hover)
            .active_bg(active)
            .focus_ring_width(theme.border_thick)
            .focus_ring_gap(theme.focus_gap)
            .focus_ring_color(theme.focus_ring);
    }
    el
}

/// Keycap chip for a shortcut hint (e.g. `⌘K`): 20px tall, monospace.
#[must_use]
#[track_caller]
pub fn kbd(theme: &Theme, keys: &str) -> El {
    text(keys.to_owned())
        .h(20.0)
        .px(theme.space_xs, 0.0)
        .font_size(theme.font_xs)
        .font_family(FontFamily::Monospace)
        .fg(theme.text_secondary)
        .bg(theme.surface_elevated)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_sm)
        .shadow(theme.shadow_sm)
        .text_align(TextAlign::Center)
        .center_vertical(true)
        .text_wrap(false)
}

/// Recessed segmented control; the selected segment lifts out of the track.
#[must_use]
#[track_caller]
pub fn segmented_control(
    theme: &Theme,
    options: &[&str],
    selected: usize,
    size: ControlSize,
) -> El {
    let height = theme.control_height(size);
    let children: Vec<El> = options
        .iter()
        .enumerate()
        .map(|(index, option)| {
            let active = index == selected;
            let mut segment = El::new()
                .role(SemanticRole::Radio)
                .label(*option)
                .checked(active)
                .focusable(true)
                .h(height - 4.0)
                .px(theme.space_sm, 0.0)
                .flex_grow(1.0)
                .flex_shrink(1.0)
                .min_w(0.0)
                .font_size(theme.control_font_size(size))
                .font_weight(if active {
                    FontWeight::Medium
                } else {
                    FontWeight::Regular
                })
                .text_align(TextAlign::Center)
                .fg(if active {
                    theme.text
                } else {
                    theme.text_secondary
                })
                .radius(theme.radius_sm)
                .center_vertical(true)
                .text_wrap(false)
                .text_display(option);
            if active {
                // Lift the active pill out of the recessed track in both themes.
                segment = segment
                    .bg(theme.surface_elevated)
                    .border(
                        theme.border_hairline,
                        if theme.dark {
                            theme.border_strong
                        } else {
                            theme.border
                        },
                    )
                    .shadow(theme.shadow_sm);
            }
            segment
        })
        .collect();
    crate::row()
        .role(SemanticRole::RadioGroup)
        .h(height)
        .w(240.0)
        .flex_shrink(1.0)
        .min_w(0.0)
        .p(2.0)
        .gap(2.0)
        // Light mode: a recessed grey track so the white active pill reads.
        .bg(if theme.dark {
            theme.input_bg
        } else {
            theme.surface_hover
        })
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_sm)
        .align(AlignItems::Center)
        .children(children)
}

/// Centered empty-state illustration, title, description, and optional CTA.
#[must_use]
#[track_caller]
pub fn empty_state(
    theme: &Theme,
    icon: IconKind,
    title: &str,
    description: &str,
    action: Option<El>,
) -> El {
    let mut children: Vec<El> = vec![
        El::new()
            .w(48.0)
            .h(48.0)
            .bg(theme.surface_hover)
            .fg(theme.text_muted)
            .icon(icon)
            .radius(theme.radius_full)
            .align(AlignItems::Center)
            .justify(JustifyContent::Center),
        text(title.to_owned())
            .font_size(theme.font_lg)
            .fg(theme.text)
            .text_align(TextAlign::Center),
        text(description.to_owned())
            .font_size(theme.font_sm)
            .fg(theme.text_muted)
            .text_align(TextAlign::Center),
    ];
    if let Some(action) = action {
        children.push(action);
    }
    El::new()
        .p(theme.space_xl)
        .gap(theme.space_md)
        .align(AlignItems::Center)
        .children(children)
}

/// Tinted status callout with a 3px accent bar and a leading tone glyph.
#[must_use]
#[track_caller]
pub fn callout(theme: &Theme, tone: CalloutTone, title: &str, body: &str) -> El {
    let (bar, fill, icon) = match tone {
        CalloutTone::Info => (theme.info, theme.accent_subtle, IconKind::Info),
        CalloutTone::Warning => (theme.warning, theme.surface_hover, IconKind::Warning),
        CalloutTone::Danger => (theme.danger, theme.accent_subtle, IconKind::AlertCircle),
        CalloutTone::Success => (theme.success, theme.accent_subtle, IconKind::CheckCircle),
    };
    // The glyph is text on a tinted fill: use the theme's readable ink on
    // `accent_subtle`, not the raw accent (4.32:1 over the canvas).
    let glyph = if fill == theme.accent_subtle {
        theme.accent_on_subtle()
    } else {
        bar
    };
    crate::row()
        .gap(theme.space_sm)
        .p(theme.space_md)
        .bg(fill)
        .border_left(3.0, bar)
        .radius(theme.radius_sm)
        .child(
            El::new()
                .w(18.0)
                .h(18.0)
                .fg(glyph)
                .icon(icon)
                .flex_shrink(0.0),
        )
        .child(
            crate::col()
                .gap(theme.space_xs)
                .child(
                    text(title.to_owned())
                        .font_size(theme.font_sm)
                        .font_weight(zelo_core::FontWeight::SemiBold)
                        .fg(theme.text),
                )
                .child(
                    text(body.to_owned())
                        .font_size(theme.font_sm)
                        .fg(theme.text_secondary),
                ),
        )
}

/// Deterministic 8-dot spinner driven by the caller's phase in turns. When
/// unmounted it costs nothing; the caller owns the timer that advances phase.
#[must_use]
#[track_caller]
pub fn spinner(theme: &Theme, phase_turns: f32, size: f32) -> El {
    const DOTS: usize = 8;
    let phase = if phase_turns.is_finite() {
        phase_turns.rem_euclid(1.0)
    } else {
        0.0
    };
    let dot = (size * 0.2).max(2.5);
    let orbit = (size - dot) * 0.5;
    let center = orbit;
    let children: Vec<El> = (0..DOTS)
        .map(|index| {
            let offset = index as f32 / DOTS as f32;
            let distance = (phase - offset).rem_euclid(1.0).min(offset - phase + 1.0);
            let alpha =
                (u8::MAX as f32 * (0.25 + 0.75 * (1.0 - distance * 4.0).max(0.0))).round() as u8;
            let angle = std::f32::consts::TAU * offset - std::f32::consts::FRAC_PI_2;
            El::new()
                .w(dot)
                .h(dot)
                // Out-of-flow placement on the circle, not a flat flex row.
                .at(center + orbit * angle.sin(), center + orbit * angle.cos())
                .radius(theme.radius_full)
                .bg(Color::rgba(
                    theme.accent.r,
                    theme.accent.g,
                    theme.accent.b,
                    alpha,
                ))
        })
        .collect();
    El::new()
        .w(size)
        .h(size)
        .flex_shrink(0.0)
        .children(children)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zelo_core::{Arena, NodeId, PhaseError, Rect, Size, compute_layout};

    fn mounted(el: El) -> Result<(Arena, NodeId), PhaseError> {
        let mut arena = Arena::new();
        let root = el.mount(&mut arena)?;
        Ok((arena, root))
    }

    #[test]
    fn icon_button_paints_ink_on_the_glyph_child() -> Result<(), PhaseError> {
        for theme in [Theme::dark(), Theme::light()] {
            for (variant, enabled, expected) in [
                (ButtonVariant::Secondary, true, theme.text),
                (ButtonVariant::Primary, true, theme.accent_text),
                (ButtonVariant::Secondary, false, theme.text_muted),
            ] {
                let (arena, _) = mounted(icon_button(
                    &theme,
                    IconKind::Settings,
                    "Settings",
                    variant,
                    ControlSize::Md,
                    enabled,
                ))?;
                let glyph = arena
                    .iter()
                    .find(|(_, node)| node.icon == Some(IconKind::Settings))
                    .map(|(_, node)| node.clone())
                    .unwrap_or_default();
                assert_eq!(glyph.icon, Some(IconKind::Settings), "icon child present");
                assert_eq!(
                    glyph.fg_color,
                    Some(expected),
                    "glyph ink for {variant:?} enabled={enabled}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn spinner_dots_span_both_axes_inside_the_square() -> Result<(), PhaseError> {
        let theme = Theme::dark();
        let size = 24.0;
        let (mut arena, root) = mounted(spinner(&theme, 0.25, size))?;
        compute_layout(&mut arena, root, Size::new(size, size))?;
        let children = arena.get(root).map_or(Vec::new(), |node| {
            node.children
                .iter()
                .map(|id| arena.get(*id).map_or(Rect::ZERO, |child| child.bounds))
                .collect::<Vec<_>>()
        });
        assert_eq!(children.len(), 8, "eight dots");
        let centers = |axis: fn(&Rect) -> f32| -> Vec<f32> {
            children
                .iter()
                .map(|bounds| (axis(bounds) + 1.0).round())
                .collect()
        };
        let xs = centers(|b| b.x + b.width * 0.5);
        let ys = centers(|b| b.y + b.height * 0.5);
        let spread = |values: &[f32]| {
            values
                .iter()
                .copied()
                .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
        };
        let (x_lo, x_hi) = spread(&xs);
        let (y_lo, y_hi) = spread(&ys);
        assert!(
            x_hi - x_lo > size * 0.4,
            "dots must spread horizontally: {xs:?}"
        );
        assert!(
            y_hi - y_lo > size * 0.4,
            "dots must spread vertically: {ys:?}"
        );
        for bounds in &children {
            assert!(
                bounds.x >= -0.5
                    && bounds.y >= -0.5
                    && bounds.right() <= size + 0.5
                    && bounds.bottom() <= size + 0.5,
                "dot stays inside the size×size box: {bounds:?}"
            );
        }
        Ok(())
    }
}
