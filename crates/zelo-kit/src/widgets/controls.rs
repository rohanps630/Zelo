//! Compact, theme-aware control widgets with hover, press, focus, and disabled
//! states resolved from an [`InteractionState`] the app builds while it renders.

use zelo_core::{BoxShadow, Color, Edges, FontWeight, LinearGradient, SemanticRole};

use crate::{ControlSize, El, InteractionState, Theme};

// Row heights come from the shared metric scale (Phase 4, H11):
// the toggle pill is `theme.row_h`; checkbox/radio/switch rows and
// the slider lane are `theme.row_h_compact`.
/// Side of a checkbox box and of a radio ring.
pub(super) const BOX_SIZE: f32 = 18.0;
/// Corner of a checkbox box, one pixel tighter than a small radius.
pub(super) const BOX_RADIUS: f32 = 5.0;
/// Diameter of the dot inside a selected radio.
pub(super) const DOT_SIZE: f32 = 8.0;
/// Width and height of a switch track.
pub(super) const SWITCH_WIDTH: f32 = 42.0;
/// Diameter of a switch knob.
pub(super) const KNOB_SIZE: f32 = 18.0;
/// Inset of a switch knob from its track edge.
pub(super) const KNOB_INSET: f32 = 3.0;
/// Diameter of a slider thumb.
pub(super) const THUMB_SIZE: f32 = 16.0;
/// Thickness of a slider track and of a progress bar.
pub(super) const TRACK_THICKNESS: f32 = 5.0;
/// Vertical padding that keeps a button's content box taller than its text
/// line box, so glyphs are centred instead of clamped to the content top.
const BUTTON_PAD_Y: f32 = 6.0;

/// Visual weight of a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Ghost,
    /// Tinted, low-emphasis action (accent wash rather than a solid fill).
    Tonal,
    /// Destructive action (danger fill).
    Destructive,
}

/// Mixes `color` toward white by `amount` (0.06 for a 6% lift).
fn lift(color: Color, amount: f32) -> Color {
    let t = amount.clamp(0.0, 1.0);
    let mix = |channel: u8| (f32::from(channel) + (255.0 - f32::from(channel)) * t).round() as u8;
    Color::rgb(mix(color.r), mix(color.g), mix(color.b))
}

/// Knob colour that stays crisp on its track in both themes.
pub(super) fn knob(theme: &Theme, on: bool) -> Color {
    if on {
        theme.accent_text
    } else if theme.dark {
        theme.text
    } else {
        theme.surface
    }
}

/// Button with a theme-aware variant plus hover, press, focus, and disabled states.
#[must_use]
#[track_caller]
pub fn button_styled(
    theme: &Theme,
    label: impl Into<String>,
    variant: ButtonVariant,
    state: InteractionState,
) -> El {
    button_core(theme, label, variant, super::PaintMode::Baked(state))
}

/// State-free button: hover/press/focus paint through declarative interaction
/// styles resolved at emission, so transitions repaint this node only —
/// no `view()` rebuild — provided the app's view never reads interaction
/// state (see `Cx::state_of`). Matches `button_styled`'s palette exactly,
/// including the disabled form when `enabled` is false.
#[must_use]
#[track_caller]
pub fn button_auto(
    theme: &Theme,
    label: impl Into<String>,
    variant: ButtonVariant,
    enabled: bool,
) -> El {
    button_core(theme, label, variant, super::PaintMode::Auto(enabled))
}

/// Shared button body (ADR 0011): one palette, paint-mode decides whether
/// hover/press/focus are baked from a snapshot or resolved declaratively.
#[track_caller]
pub(crate) fn button_core(
    theme: &Theme,
    label: impl Into<String>,
    variant: ButtonVariant,
    mode: super::PaintMode,
) -> El {
    let (rest, hover, active, rest_fg) = match variant {
        ButtonVariant::Primary => (
            theme.accent,
            theme.accent_hover,
            theme.accent_active,
            theme.accent_text,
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
        ),
        ButtonVariant::Ghost => (
            Color::TRANSPARENT,
            theme.surface_hover,
            theme.surface_active,
            theme.text_secondary,
        ),
        ButtonVariant::Tonal => (
            theme.accent_subtle,
            theme.accent_subtle.over(theme.surface_hover),
            theme.accent_subtle.over(theme.surface_active),
            theme.accent_on_subtle(),
        ),
        ButtonVariant::Destructive => (
            theme.danger,
            theme.danger_hover,
            theme.danger,
            theme.accent_text,
        ),
    };
    let live_fg = if matches!(variant, ButtonVariant::Ghost) {
        theme.text
    } else {
        rest_fg
    };
    // Phase 3 state system (docs/INTERACTION.md): hover and press are
    // fill-only — no thick border, so neither can be mistaken for focus.
    // Focus is the outer ring in `focus_ring` past a `focus_gap` of page,
    // on every variant including primary (the gap separates the ring from
    // the accent fill it would otherwise match). Ghost now rests as plain
    // text on the canvas — its hover/press fill and focus ring carry the
    // affordance, with no wireframe border at rest.
    let enabled = mode.enabled();
    // A disabled Ghost keeps a faint, borderless pill so it still reads as a
    // button next to enabled ones; only its ink dims. Other variants keep the
    // recessed disabled fill and hairline.
    let (disabled_bg, disabled_border) = if matches!(variant, ButtonVariant::Ghost) {
        (theme.surface_hover, None)
    } else {
        (theme.surface, Some((theme.border_hairline, theme.border)))
    };
    let (bg, fg) = match mode.baked() {
        Some(state) if !state.is_enabled() => (disabled_bg, theme.text_muted),
        Some(state) if state.is_pressed() => (active, live_fg),
        Some(state) if state.is_hovered() => (hover, live_fg),
        Some(_) => (rest, rest_fg),
        None if enabled => (rest, rest_fg),
        None => (disabled_bg, theme.text_muted),
    };
    let border = match mode.baked() {
        Some(state) if !state.is_enabled() => disabled_border,
        Some(_) => match variant {
            ButtonVariant::Secondary => Some((theme.border_hairline, theme.border_strong)),
            _ => None,
        },
        None if !enabled => disabled_border,
        None => match variant {
            ButtonVariant::Secondary => Some((theme.border_hairline, theme.border_strong)),
            _ => None,
        },
    };

    let mut el = crate::button(label)
        .px(theme.space_lg, BUTTON_PAD_Y)
        .h(theme.control_h)
        .bg(bg)
        .fg(fg)
        .font_size(theme.control_font_size(ControlSize::Md))
        .font_weight(FontWeight::SemiBold)
        .radius(theme.radius_sm)
        .focusable(enabled)
        .pointer_events(enabled)
        .disabled(!enabled);
    if let Some(state) = mode.baked() {
        if state.is_focused() {
            el = el
                .focus_ring_width(theme.border_thick)
                .focus_ring_gap(theme.focus_gap)
                .focus_ring_color(theme.focus_ring)
                .paint_focus_ring(true);
        }
    } else {
        el = el
            .hover_bg(hover)
            .hover_fg(live_fg)
            .active_bg(active)
            .active_fg(live_fg)
            .focus_ring_width(theme.border_thick)
            .focus_ring_gap(theme.focus_gap)
            .focus_ring_color(theme.focus_ring);
    }
    if let Some((width, color)) = border {
        el = el.border(width, color);
    }
    if enabled {
        match variant {
            // Solid actions get a two-stop vertical wash, soft elevation,
            // and a hairline top highlight so they read as raised surfaces.
            ButtonVariant::Primary | ButtonVariant::Destructive => {
                el = el
                    .gradient(LinearGradient::two_stop(90.0, lift(bg, 0.06), bg))
                    .shadow(theme.shadow_sm)
                    .shadow_secondary(BoxShadow::inset(
                        0.0,
                        1.0,
                        0.6,
                        0.0,
                        Color::rgba(255, 255, 255, 36),
                    ));
            }
            ButtonVariant::Secondary => el = el.shadow(theme.shadow_sm),
            ButtonVariant::Tonal | ButtonVariant::Ghost => {}
        }
    }
    el
}

/// Size-aware convenience wrapper: `Md` matches `button_auto` exactly.
#[must_use]
#[track_caller]
pub fn button_sized(
    theme: &Theme,
    label: impl Into<String>,
    variant: ButtonVariant,
    size: ControlSize,
    enabled: bool,
) -> El {
    // Keep the content box at least as tall as the text line box: otherwise
    // vertical centering clamps to zero and the label sits ~2px low.
    let vertical_pad = match size {
        ControlSize::Xs => 4.0,
        ControlSize::Sm => 5.0,
        ControlSize::Md | ControlSize::Lg => BUTTON_PAD_Y,
    };
    button_auto(theme, label, variant, enabled)
        .h(theme.control_height(size))
        .padding(Edges::xy(theme.space_lg, vertical_pad))
        .font_size(theme.control_font_size(size))
}

pub use super::selection::{checkbox, radio};
pub(crate) use super::selection::{checkbox_core, radio_core};

/// Switch: `thumb` is the 0..=1 spring position of the knob on a 42x24 pill.
#[must_use]
#[track_caller]
pub fn switch(theme: &Theme, label: &str, on: bool, thumb: f32, state: InteractionState) -> El {
    switch_core(theme, label, on, thumb, super::PaintMode::Baked(state))
}

/// Shared switch body (ADR 0011).
#[track_caller]
pub(crate) fn switch_core(
    theme: &Theme,
    label: &str,
    on: bool,
    thumb: f32,
    mode: super::PaintMode,
) -> El {
    let position = crate::el::finite_or_zero(thumb).clamp(0.0, 1.0);
    let enabled = mode.enabled();
    // B4: off is a mid-grey track (`switch_off`, ≥3:1 on the surface and
    // under its knob in both themes), never the near-white input well.
    // Disabled keeps a muted track in both states (B5).
    let (track, hover, active) = match mode.baked() {
        Some(state) => {
            let track = if !state.is_enabled() {
                if on {
                    theme.text_muted
                } else {
                    theme.surface_active
                }
            } else if on {
                if state.is_pressed() {
                    theme.accent_active
                } else if state.is_hovered() {
                    theme.accent_hover
                } else {
                    theme.accent
                }
            } else if state.is_pressed() || state.is_hovered() {
                theme.switch_off_hover
            } else {
                theme.switch_off
            };
            (track, track, track)
        }
        None => {
            let track = if !enabled {
                if on {
                    theme.text_muted
                } else {
                    theme.surface_active
                }
            } else if on {
                theme.accent
            } else {
                theme.switch_off
            };
            // Disabled: no interaction fills (same G10 pattern as toggle_auto).
            let (hover, active) = if !enabled {
                (track, track)
            } else if on {
                (theme.accent_hover, theme.accent_active)
            } else {
                (theme.switch_off_hover, theme.switch_off_hover)
            };
            (track, hover, active)
        }
    };
    let border = if on && enabled {
        (theme.border_hairline, theme.accent)
    } else {
        (theme.border_hairline, theme.border_strong)
    };
    // Disabled knob: surface on the muted on-track, muted on the off
    // track — visible in both themes, unlike the enabled knob colours.
    let knob_color = if enabled {
        knob(theme, on)
    } else if on {
        theme.surface
    } else {
        theme.text_muted
    };
    let travel = SWITCH_WIDTH - KNOB_SIZE - KNOB_INSET * 2.0;

    let mut el = El::new()
        .role(SemanticRole::Switch)
        .focusable(enabled)
        .disabled(!enabled)
        .checked(on)
        .label(label)
        .w(SWITCH_WIDTH)
        .h(theme.row_h_compact)
        .bg(track)
        .border(border.0, border.1)
        .radius(theme.radius_full)
        .child(
            El::new()
                .w(KNOB_SIZE)
                .h(KNOB_SIZE)
                .at(KNOB_INSET, KNOB_INSET + position * travel)
                .bg(knob_color)
                .radius(theme.radius_full)
                .shadow(theme.shadow_sm),
        );
    match mode.baked() {
        Some(state) if state.is_focused() => {
            el = el
                .focus_ring_width(theme.border_thick)
                .focus_ring_gap(theme.focus_gap)
                .focus_ring_color(theme.focus_ring)
                .paint_focus_ring(true);
        }
        Some(_) => {}
        None => {
            el = el
                .hover_bg(hover)
                .active_bg(active)
                .focus_ring_width(theme.border_thick)
                .focus_ring_gap(theme.focus_gap)
                .focus_ring_color(theme.focus_ring);
        }
    }
    el
}

/// Slider with a recessed 5px track, an accent fill, and a 16px thumb.
///
/// While the thumb is held it grows a soft accent halo, and a focused slider
/// draws the outer ring around the whole lane. `label` names
/// the control for assistive technology and for the app's own `state_of(..)`.
#[must_use]
#[track_caller]
pub fn slider(theme: &Theme, label: &str, value: f32, width: f32, state: InteractionState) -> El {
    slider_core(theme, label, value, width, super::PaintMode::Baked(state))
}

/// Shared slider body (ADR 0011).
#[track_caller]
pub(crate) fn slider_core(
    theme: &Theme,
    label: &str,
    value: f32,
    width: f32,
    mode: super::PaintMode,
) -> El {
    let value = crate::el::finite_or_zero(value).clamp(0.0, 1.0);
    let inner = (width - THUMB_SIZE).max(1.0);
    let thumb_left = (inner * value).clamp(0.0, inner);
    let enabled = mode.enabled();
    // Baked: snapshot picks the fill (and thumb edge). Auto: rest fill
    // plus declarative hover/active fills on the same segments.
    let (fill, hover_fill, active_fill) = match mode.baked() {
        Some(state) if !state.is_enabled() => {
            (theme.text_muted, theme.text_muted, theme.text_muted)
        }
        Some(state) if state.is_pressed() => (
            theme.accent_active,
            theme.accent_active,
            theme.accent_active,
        ),
        Some(state) if state.is_hovered() => {
            (theme.accent_hover, theme.accent_hover, theme.accent_hover)
        }
        Some(_) => (theme.accent, theme.accent, theme.accent),
        None => {
            let rest = if enabled {
                theme.accent
            } else {
                theme.text_muted
            };
            (rest, theme.accent_hover, theme.accent_active)
        }
    };
    let track = if enabled {
        theme.border
    } else {
        theme.surface_active
    };
    // Focus rings the whole lane (outer ring on the root), not the thumb
    // edge — one treatment for every control (Phase 3).
    let lane = theme.row_h_compact;
    let half = (lane - TRACK_THICKNESS) * 0.5;
    let halo = thumb_left - (lane - THUMB_SIZE) * 0.5;
    let mut el = El::new()
        .role(SemanticRole::Slider)
        .focusable(enabled)
        .disabled(!enabled)
        .numeric(f64::from(value), 0.0, 1.0)
        .label(label)
        .w(width)
        .h(theme.row_h_compact)
        .bg(Color::TRANSPARENT);
    match mode.baked() {
        Some(state) if state.is_focused() => {
            el = el
                .focus_ring_width(theme.border_thick)
                .focus_ring_gap(theme.focus_gap)
                .focus_ring_color(theme.focus_ring)
                .paint_focus_ring(true);
        }
        Some(_) => {}
        None => {
            el = el
                .focus_ring_width(theme.border_thick)
                .focus_ring_gap(theme.focus_gap)
                .focus_ring_color(theme.focus_ring);
        }
    }
    // The halo always exists in auto mode (transparent until pressed,
    // via active_bg); baked mode mounts it only when pressed.
    let halo_el = El::new()
        .w(lane)
        .h(lane)
        .at(0.0, halo.clamp(0.0, (width - lane).max(0.0)))
        .radius(theme.radius_full);
    let halo_el = match mode.baked() {
        Some(state) if state.is_pressed() => halo_el.bg(theme.accent_subtle),
        Some(_) => halo_el.w(0.0).h(0.0),
        None => halo_el.active_bg(theme.accent_subtle),
    };
    el.child(halo_el)
        .child(
            El::new()
                .h(TRACK_THICKNESS)
                .w(width)
                .at(half, 0.0)
                .bg(track)
                .radius(theme.radius_full),
        )
        .child(
            El::new()
                .h(TRACK_THICKNESS)
                .w((thumb_left + THUMB_SIZE * 0.5).min(width))
                .at(half, 0.0)
                .bg(fill)
                .hover_bg(hover_fill)
                .active_bg(active_fill)
                .radius(theme.radius_full),
        )
        .child(
            El::new()
                .w(THUMB_SIZE)
                .h(THUMB_SIZE)
                .at((lane - THUMB_SIZE) * 0.5, thumb_left)
                .bg(knob(theme, false))
                .border(theme.border_thick, fill)
                .hover_border_color(hover_fill)
                .active_border_color(active_fill)
                .radius(theme.radius_full)
                .shadow(theme.shadow_sm),
        )
}
