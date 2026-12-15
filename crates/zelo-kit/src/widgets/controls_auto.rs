//! Declarative (`*_auto`) variants of the controls in [`super::controls`]:
//! hover/press/focus paint through interaction styles resolved at
//! emission, so transitions repaint one node instead of rebuilding the
//! view. Palettes match the styled counterparts exactly (parity tests
//! below mount both shapes and compare).

use zelo_core::{AlignItems, Color, FontWeight, IconKind, SemanticRole};

use super::controls::{
    BOX_RADIUS, BOX_SIZE, DOT_SIZE, KNOB_INSET, KNOB_SIZE, SWITCH_WIDTH, THUMB_SIZE,
    TRACK_THICKNESS, knob,
};
use super::toggle::toggle_knob_el;
use crate::{El, Theme};

/// State-free pill toggle: hover/press/focus paint declaratively (see
/// [`super::controls::button_auto`]), so transitions never rebuild the view. Matches
/// [`super::toggle::toggle`]'s palette exactly, knob included (B6).
#[must_use]
#[track_caller]
pub fn toggle_auto(theme: &Theme, label: &str, on: bool, enabled: bool) -> El {
    super::toggle::toggle_core(theme, label, on, super::PaintMode::Auto(enabled))
}

/// State-free checkbox: the box (a part of the row control) carries the
/// declarative hover/press/focus styles and inherits the row's target
/// state at emission. Matches [`super::controls::checkbox`]'s palette exactly.
/// State-free checkbox: declarative hover/press/focus styles on the box.
#[must_use]
#[track_caller]
pub fn checkbox_auto(theme: &Theme, label: &str, checked: bool, enabled: bool) -> El {
    super::controls::checkbox_core(theme, label, checked, super::PaintMode::Auto(enabled))
}

/// State-free radio: the ring carries the declarative border styles and
/// inherits the row's target state at emission. Matches [`super::controls::radio`].
#[must_use]
#[track_caller]
pub fn radio_auto(theme: &Theme, label: &str, selected: bool, enabled: bool) -> El {
    super::controls::radio_core(theme, label, selected, super::PaintMode::Auto(enabled))
}

/// State-free switch: the track paints hover/press/focus declaratively;
/// `thumb` stays app state (typically a spring), so animating it still
/// rebuilds — only pointer transitions are free. Matches [`super::controls::switch`].
#[must_use]
#[track_caller]
pub fn switch_auto(theme: &Theme, label: &str, on: bool, thumb: f32, enabled: bool) -> El {
    super::controls::switch_core(theme, label, on, thumb, super::PaintMode::Auto(enabled))
}

/// State-free slider: fill, thumb edge, focus ring, and the pressed halo
/// are declarative parts inheriting the lane's target state. The halo
/// always exists (transparent until pressed). Matches [`super::controls::slider`].
#[must_use]
#[track_caller]
pub fn slider_auto(theme: &Theme, label: &str, value: f32, width: f32, enabled: bool) -> El {
    super::controls::slider_core(theme, label, value, width, super::PaintMode::Auto(enabled))
}

#[cfg(test)]
#[path = "controls_auto/tests.rs"]
mod tests;
