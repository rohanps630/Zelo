//! Number input: a clamped state, a text field, and two stepper
//! buttons (pure-move extraction from `stateful.rs` for the per-file
//! LOC ratchet).

use zelo_core::{AlignItems, IconKind, SemanticRole};

use super::controls::{ButtonVariant, button_auto, button_styled};
use crate::{El, InteractionState, TextEdit, Theme};

/// Width of a number-input stepper button.
pub(super) const STEPPER_WIDTH: f32 = 34.0;

/// Finite, ordered bounds for numeric states (NaN bounds would panic `clamp`).
pub(super) fn sane_bounds(min: f32, max: f32) -> (f32, f32) {
    let min = if min.is_finite() { min } else { 0.0 };
    let max = if max.is_finite() { max } else { min };
    if max < min { (max, min) } else { (min, max) }
}

/// Numeric input state: a clamped value with a fixed step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumberInputState {
    value: f32,
    min: f32,
    max: f32,
    step: f32,
}

impl NumberInputState {
    #[must_use]
    pub fn new(value: f32, min: f32, max: f32, step: f32) -> Self {
        let (min, max) = sane_bounds(min, max);
        Self {
            value: if value.is_finite() {
                crate::el::finite_or_zero(value).clamp(min, max)
            } else {
                min
            },
            min,
            max,
            step: step.max(f32::EPSILON),
        }
    }

    #[must_use]
    pub const fn value(&self) -> f32 {
        self.value
    }

    #[must_use]
    pub const fn min(&self) -> f32 {
        self.min
    }

    #[must_use]
    pub const fn max(&self) -> f32 {
        self.max
    }

    /// Sets the value, clamped to range; `true` when it changed.
    pub fn set(&mut self, value: f32) -> bool {
        if !value.is_finite() {
            return false;
        }
        let clamped = crate::el::finite_or_zero(value).clamp(self.min, self.max);
        let changed = clamped != self.value;
        self.value = clamped;
        changed
    }

    /// Steps by `direction` steps (sign only matters), clamped to range.
    pub fn step_by(&mut self, direction: i32) -> bool {
        self.set(self.value + direction.signum() as f32 * self.step)
    }

    pub fn increment(&mut self) -> bool {
        self.step_by(1)
    }

    pub fn decrement(&mut self) -> bool {
        self.step_by(-1)
    }

    /// Parses `text` into the value, returning `true` on success.
    pub fn set_from_text(&mut self, text: &str) -> bool {
        text.trim()
            .parse::<f32>()
            .is_ok_and(|value| self.set(value))
    }
}

/// Number input: a stepper-down button, the text field, and a stepper-up
/// button, announcing the value numerically for assistive technology.
#[must_use]
#[track_caller]
pub fn number_input(
    theme: &Theme,
    label: &str,
    state: &NumberInputState,
    edit: &TextEdit,
    interaction: InteractionState,
) -> El {
    number_input_styled(
        theme,
        label,
        state,
        edit,
        interaction,
        interaction,
        interaction,
    )
}

/// [`number_input`] with independent interaction states for the decrease
/// button, the field, and the increase button (the one-state form paints
/// both steppers hovered when either is). Steppers auto-disable at the
/// value bounds regardless of the passed states.
#[must_use]
#[track_caller]
pub fn number_input_styled(
    theme: &Theme,
    label: &str,
    state: &NumberInputState,
    edit: &TextEdit,
    field_interaction: InteractionState,
    minus_interaction: InteractionState,
    plus_interaction: InteractionState,
) -> El {
    let minus = if state.value <= state.min {
        minus_interaction.disable()
    } else {
        minus_interaction
    };
    let plus = if state.value >= state.max {
        plus_interaction.disable()
    } else {
        plus_interaction
    };
    number_input_core(
        theme,
        label,
        state,
        edit,
        super::PaintMode::Baked(field_interaction),
        super::PaintMode::Baked(minus),
        super::PaintMode::Baked(plus),
    )
}

/// Shared number-input body (ADR 0011): steppers and field paint per mode.
#[track_caller]
pub(crate) fn number_input_core(
    theme: &Theme,
    label: &str,
    state: &NumberInputState,
    edit: &TextEdit,
    field_mode: super::PaintMode,
    minus_mode: super::PaintMode,
    plus_mode: super::PaintMode,
) -> El {
    let minus_label = format!("{label} decrease");
    let plus_label = format!("{label} increase");
    let field = match field_mode {
        super::PaintMode::Baked(state) => edit.view_state(theme, state),
        super::PaintMode::Auto(enabled) => edit.view_auto(theme, enabled),
    };
    crate::row()
        .role(SemanticRole::Container)
        .label(label)
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .h(theme.control_h)
        .children([
            stepper_button_core(theme, IconKind::Minus, minus_mode)
                .w(STEPPER_WIDTH)
                .label(minus_label)
                .numeric(
                    f64::from(state.value),
                    f64::from(state.min),
                    f64::from(state.max),
                ),
            field.flex_grow(1.0),
            stepper_button_core(theme, IconKind::Plus, plus_mode)
                .w(STEPPER_WIDTH)
                .label(plus_label)
                .numeric(
                    f64::from(state.value),
                    f64::from(state.min),
                    f64::from(state.max),
                ),
        ])
}

/// Icon-only secondary stepper button (B8): a true `Minus`/`Plus` glyph
/// at 16px inside the unchanged 34px hit target, instead of the ASCII
/// `-`/`+` text glyphs. The accessible name rides `.label(..)` at the
/// call site; the button itself carries no text.
#[track_caller]
fn stepper_button_core(theme: &Theme, kind: IconKind, mode: super::PaintMode) -> El {
    let enabled = mode.enabled();
    let glyph = if enabled {
        theme.text
    } else {
        theme.text_muted
    };
    let base = match mode {
        super::PaintMode::Baked(state) => button_styled(theme, "", ButtonVariant::Secondary, state),
        super::PaintMode::Auto(enabled) => {
            button_auto(theme, "", ButtonVariant::Secondary, enabled)
        }
    };
    base.px(0.0, 0.0).child(
        El::new()
            .w(16.0)
            .h(16.0)
            .flex_shrink(0.0)
            .fg(glyph)
            .icon(kind),
    )
}
