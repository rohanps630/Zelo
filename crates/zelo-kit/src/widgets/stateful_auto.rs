//! Declarative (`*_auto`) variants of the stateful widgets in
//! [`super::stateful`], [`super::color`], and [`super::advanced`]:
//! hover/press/focus paint through interaction styles resolved at
//! emission. Palettes match the styled counterparts exactly (parity
//! tests in `tests/auto_variants.rs`).

use zelo_core::{AlignItems, FontWeight, IconKind, SemanticRole, Size};

use super::advanced::{ComboboxState, ContextMenuState};
use super::color::ColorPickerState;
use super::controls::{ButtonVariant, button_auto, button_styled};
use super::controls_auto::slider_auto;
use super::menus::{MenuItem, menu_auto};
use super::select::{select_auto, select_menu_auto};
use super::stateful::{
    AccordionState, CollapsibleState, DISCLOSURE_SIZE, NumberInputState, RangeSliderState,
    STEPPER_WIDTH, disclosure_container,
};
use crate::{El, InteractionState, TextEdit, Theme};

#[track_caller]
fn accordion_header_auto(theme: &Theme, title: &str, open: bool, enabled: bool) -> El {
    super::stateful::accordion_header_core(theme, title, open, super::PaintMode::Auto(enabled))
}

/// State-free [`super::stateful::collapsible`]: the header paints
/// hover/press/focus declaratively.
#[must_use]
#[track_caller]
pub fn collapsible_auto(
    theme: &Theme,
    title: &str,
    body: El,
    state: CollapsibleState,
    enabled: bool,
) -> El {
    super::stateful::collapsible_core(theme, title, body, state, super::PaintMode::Auto(enabled))
}

/// State-free [`super::stateful::accordion`]: section headers paint
/// hover/press/focus declaratively. `enabled` applies to every header.
#[must_use]
#[track_caller]
pub fn accordion_auto(
    theme: &Theme,
    sections: Vec<(String, El)>,
    state: &AccordionState,
    enabled: bool,
) -> El {
    super::stateful::accordion_core(
        theme,
        sections,
        state,
        super::stateful::AccordionPaint::Auto(enabled),
    )
}

/// State-free [`super::stateful::number_input`]: steppers are
/// `button_auto`s and the field is `view_auto`. Steppers still
/// auto-disable at the value bounds (a constant disabled styled
/// button, so no view ever reads interaction state for them).
#[must_use]
#[track_caller]
pub fn number_input_auto(
    theme: &Theme,
    label: &str,
    state: &NumberInputState,
    edit: &TextEdit,
    enabled: bool,
) -> El {
    super::stateful::number_input_core(
        theme,
        label,
        state,
        edit,
        super::PaintMode::Auto(enabled),
        super::PaintMode::Auto(state.value() > state.min()),
        super::PaintMode::Auto(state.value() < state.max()),
    )
}

/// State-free [`super::stateful::range_slider`]: the slider face is
/// `slider_auto`, announcing the real min/max/value range.
#[must_use]
#[track_caller]
pub fn range_slider_auto(
    theme: &Theme,
    label: &str,
    state: &RangeSliderState,
    width: f32,
    enabled: bool,
) -> El {
    super::stateful::range_slider_core(theme, label, state, width, super::PaintMode::Auto(enabled))
}

/// State-free [`super::color::color_picker`]: hue, saturation, and
/// value sliders are `slider_auto` (Phase 5, F3 — the auto form used
/// to ship hue only while the page claimed HSV editing).
#[must_use]
#[track_caller]
pub fn color_picker_auto(
    theme: &Theme,
    label: &str,
    state: &ColorPickerState,
    width: f32,
    enabled: bool,
) -> El {
    super::color::color_picker_core(theme, label, state, width, super::PaintMode::Auto(enabled))
}

/// State-free [`super::advanced::combobox`]: `select_auto` trigger and
/// `select_menu_auto` panel, both painting declaratively. `width` is
/// the trigger width and the panel width alike (Phase 4, C2).
#[must_use]
#[track_caller]
pub fn combobox_auto(
    theme: &Theme,
    placeholder: &str,
    options: &[&str],
    width: f32,
    state: &ComboboxState,
    enabled: bool,
) -> El {
    super::advanced::combobox_core(
        theme,
        placeholder,
        options,
        width,
        state,
        super::advanced::ComboPaint::Auto(enabled),
    )
}

/// State-free [`super::advanced::context_menu`]: `menu_auto` rows at
/// the position recorded in `state`.
#[must_use]
#[track_caller]
pub fn context_menu_auto(theme: &Theme, items: &[MenuItem<'_>], state: &ContextMenuState) -> El {
    super::advanced::context_menu_core(
        theme,
        items,
        state,
        None,
        super::advanced::ContextPaint::Auto,
    )
}

/// State-free [`super::advanced::context_menu_in_viewport`]: `menu_auto`
/// rows at the recorded position, clamped inside `viewport` by the
/// panel's exact size (T28g).
#[must_use]
#[track_caller]
pub fn context_menu_auto_in_viewport(
    theme: &Theme,
    items: &[MenuItem<'_>],
    state: &ContextMenuState,
    viewport: Size,
) -> El {
    super::advanced::context_menu_core(
        theme,
        items,
        state,
        Some(viewport),
        super::advanced::ContextPaint::Auto,
    )
}
