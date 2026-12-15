//! Stateful disclosure and numeric controls: accordion sections, number
//! inputs, and ranged sliders whose value lives in an app-owned state struct
//! next to the view instead of being re-derived from labels each frame.

use zelo_core::{AlignItems, Edges, FontWeight, IconKind, Point, Rect, SemanticRole};

use super::controls::{ButtonVariant, button_styled, slider};
use super::controls_auto::{button_auto, slider_auto};
use crate::{El, InteractionState, TextEdit, Theme, divider};

/// Height of an accordion header row.
/// Width of a number-input stepper button.
pub(super) const STEPPER_WIDTH: f32 = 34.0;
/// Height of a number-input row.
/// Diameter of an accordion disclosure icon.
pub(super) const DISCLOSURE_SIZE: f32 = 16.0;

/// Open/closed state of one collapsible section.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CollapsibleState {
    open: bool,
}

impl CollapsibleState {
    #[must_use]
    pub const fn new(open: bool) -> Self {
        Self { open }
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Flips the section, returning the new state.
    pub fn toggle(&mut self) -> bool {
        self.open = !self.open;
        self.open
    }

    pub fn set_open(&mut self, open: bool) -> bool {
        let changed = self.open != open;
        self.open = open;
        changed
    }
}

/// One disclosure section: a header button announcing its expanded state,
/// with the body mounted only while open, both inside one bordered
/// container (Phase 4, C7).
#[must_use]
#[track_caller]
pub fn collapsible(
    theme: &Theme,
    title: &str,
    body: El,
    state: CollapsibleState,
    interaction: InteractionState,
) -> El {
    collapsible_core(
        theme,
        title,
        body,
        state,
        super::PaintMode::Baked(interaction),
    )
}

/// Shared collapsible body (ADR 0011).
#[track_caller]
pub(crate) fn collapsible_core(
    theme: &Theme,
    title: &str,
    body: El,
    state: CollapsibleState,
    mode: super::PaintMode,
) -> El {
    let header = accordion_header_core(theme, title, state.is_open(), mode);
    disclosure_container(theme, header, state.is_open().then_some(body))
}

/// The one disclosure container (Phase 4, C7): header and expanded body
/// share a single rounded, bordered surface. The container pads by the
/// outer focus-ring reach so the header's ring paints inside the
/// border; the body indents to the header label's column
/// (`space_md` + chevron + gap), under a hairline divider. Collapsed,
/// the container is just the header row, complete on its own.
#[must_use]
pub(super) fn disclosure_container(theme: &Theme, header: El, body: Option<El>) -> El {
    let reach = theme.border_thick + theme.focus_gap;
    let mut container = crate::col()
        .role(SemanticRole::Container)
        .p(reach)
        .gap(theme.space_xs)
        .bg(theme.surface)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .child(header);
    if let Some(body) = body {
        let label_inset = theme.space_md + DISCLOSURE_SIZE + theme.space_sm;
        container = container.child(divider(theme)).child(
            crate::col()
                .padding(Edges {
                    left: label_inset,
                    right: theme.space_md,
                    top: theme.space_sm,
                    bottom: theme.space_sm,
                })
                .child(body),
        );
    }
    container
}

/// Multi-section accordion state: one open flag per section.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccordionState {
    open: Vec<bool>,
}

impl AccordionState {
    /// An accordion of `sections` sections, the first one open by default.
    #[must_use]
    pub fn new(sections: usize) -> Self {
        let mut open = vec![false; sections];
        if let Some(first) = open.first_mut() {
            *first = true;
        }
        Self { open }
    }

    /// An accordion with every section closed.
    #[must_use]
    pub fn closed(sections: usize) -> Self {
        Self {
            open: vec![false; sections],
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.open.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    #[must_use]
    pub fn is_open(&self, index: usize) -> bool {
        self.open.get(index).copied().unwrap_or(false)
    }

    /// Toggles one section independently, returning the new state.
    pub fn toggle(&mut self, index: usize) -> bool {
        let Some(open) = self.open.get_mut(index) else {
            return false;
        };
        *open = !*open;
        *open
    }

    /// Opens `index` and closes every other section (classic accordion).
    pub fn open_exclusive(&mut self, index: usize) -> bool {
        let mut changed = false;
        for (position, open) in self.open.iter_mut().enumerate() {
            let target = position == index;
            changed |= *open != target;
            *open = target;
        }
        changed
    }
}

/// A stack of disclosure sections sharing one [`AccordionState`].
#[must_use]
#[track_caller]
pub fn accordion(
    theme: &Theme,
    sections: Vec<(String, El)>,
    state: &AccordionState,
    interaction: impl Fn(usize) -> InteractionState,
) -> El {
    accordion_core(theme, sections, state, AccordionPaint::Baked(&interaction))
}

/// Per-section paint source for accordions (ADR 0011).
pub(super) enum AccordionPaint<'a> {
    Baked(&'a dyn Fn(usize) -> InteractionState),
    Auto(bool),
}

/// Shared accordion body (ADR 0011).
#[track_caller]
pub(crate) fn accordion_core(
    theme: &Theme,
    sections: Vec<(String, El)>,
    state: &AccordionState,
    mode: AccordionPaint<'_>,
) -> El {
    let mut column = crate::col()
        .role(SemanticRole::Container)
        .gap(theme.space_sm);
    for (index, (title, body)) in sections.into_iter().enumerate() {
        let open = state.is_open(index);
        let header_mode = match &mode {
            AccordionPaint::Baked(resolve) => super::PaintMode::Baked(resolve(index)),
            AccordionPaint::Auto(enabled) => super::PaintMode::Auto(*enabled),
        };
        column = column.child(disclosure_container(
            theme,
            accordion_header_core(theme, &title, open, header_mode),
            open.then_some(body),
        ));
    }
    column
}

#[track_caller]
fn accordion_header(theme: &Theme, title: &str, open: bool, interaction: InteractionState) -> El {
    accordion_header_core(theme, title, open, super::PaintMode::Baked(interaction))
}

/// Shared accordion/disclosure header body (ADR 0011).
#[track_caller]
pub(crate) fn accordion_header_core(
    theme: &Theme,
    title: &str,
    open: bool,
    mode: super::PaintMode,
) -> El {
    let enabled = mode.enabled();
    let fill = match mode.baked() {
        Some(interaction) if interaction.is_pressed() && interaction.is_enabled() => {
            theme.surface_active
        }
        Some(interaction) if interaction.is_hovered() => theme.surface_hover,
        Some(_) => theme.surface,
        None => theme.surface,
    };
    let mut header = crate::row()
        .role(SemanticRole::Button)
        .label(format!("Section {title}"))
        .expanded(open)
        .focusable(enabled)
        .disabled(!enabled)
        .align(AlignItems::Center)
        .gap(theme.space_sm)
        .h(theme.control_h)
        .px(theme.space_md, 0.0)
        .bg(fill)
        // No border of its own (Phase 4, C7): the disclosure container
        // owns the outline; this row is its header strip.
        .radius(theme.radius_sm);
    match mode.baked() {
        Some(interaction) if interaction.is_focused() => {
            header = header
                .focus_ring_width(theme.border_thick)
                .focus_ring_gap(theme.focus_gap)
                .focus_ring_color(theme.focus_ring)
                .paint_focus_ring(true);
        }
        Some(_) => {}
        None => {
            header = header
                .hover_bg(theme.surface_hover)
                .active_bg(theme.surface_active)
                .focus_ring_width(theme.border_thick)
                .focus_ring_gap(theme.focus_gap)
                .focus_ring_color(theme.focus_ring);
        }
    }
    header.children([
        El::new()
            .w(DISCLOSURE_SIZE)
            .h(DISCLOSURE_SIZE)
            .flex_shrink(0.0)
            .fg(theme.text_secondary)
            .icon(if open {
                IconKind::ChevronDown
            } else {
                IconKind::ChevronRight
            }),
        crate::text(title.to_owned())
            .font_size(theme.font_md)
            .font_weight(FontWeight::Medium)
            .fg(theme.text)
            .flex_grow(1.0)
            .text_wrap(false),
    ])
}

/// Finite, ordered bounds for numeric states (NaN bounds would panic `clamp`).
fn sane_bounds(min: f32, max: f32) -> (f32, f32) {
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

/// Icon-only secondary stepper button (B8): a true `Minus`/`Plus` glyph
/// at 16px inside the unchanged 34px hit target, instead of the ASCII
/// `-`/`+` text glyphs. The accessible name rides `.label(..)` at the
/// call site; the button itself carries no text.
#[track_caller]
fn stepper_button(theme: &Theme, kind: IconKind, state: InteractionState) -> El {
    stepper_button_core(theme, kind, super::PaintMode::Baked(state))
}

/// Ranged slider state: a value clamped to `[min, max]` with pointer and
/// keyboard stepping instead of a bare normalized fraction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RangeSliderState {
    value: f32,
    min: f32,
    max: f32,
    step: f32,
}

impl RangeSliderState {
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

    /// Normalized `0.0..=1.0` position consumed by the slider face.
    #[must_use]
    pub fn normalized(&self) -> f32 {
        let span = self.max - self.min;
        if span <= 0.0 {
            0.0
        } else {
            ((self.value - self.min) / span).clamp(0.0, 1.0)
        }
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

    /// Sets from a pointer position inside `track` (snapped to `step`).
    pub fn set_from_pointer(&mut self, track: Rect, point: Point) -> bool {
        if track.width <= 0.0 || !point.x.is_finite() {
            return false;
        }
        let fraction = ((point.x - track.x) / track.width).clamp(0.0, 1.0);
        let raw = self.min + fraction * (self.max - self.min);
        let snapped = (raw / self.step).round() * self.step;
        self.set(snapped)
    }

    /// Keyboard stepping by `direction` steps, clamped to range.
    pub fn step_by(&mut self, direction: i32) -> bool {
        self.set(self.value + direction.signum() as f32 * self.step)
    }
}

/// Ranged slider face, announcing the real min/max/value range.
#[must_use]
#[track_caller]
pub fn range_slider(
    theme: &Theme,
    label: &str,
    state: &RangeSliderState,
    width: f32,
    interaction: InteractionState,
) -> El {
    range_slider_core(
        theme,
        label,
        state,
        width,
        super::PaintMode::Baked(interaction),
    )
}

/// Shared range-slider body (ADR 0011): the unified slider face with
/// the real numeric range re-announced.
#[track_caller]
pub(crate) fn range_slider_core(
    theme: &Theme,
    label: &str,
    state: &RangeSliderState,
    width: f32,
    mode: super::PaintMode,
) -> El {
    let base = match mode {
        super::PaintMode::Baked(interaction) => {
            slider(theme, label, state.normalized(), width, interaction)
        }
        super::PaintMode::Auto(enabled) => {
            slider_auto(theme, label, state.normalized(), width, enabled)
        }
    };
    base.numeric(
        f64::from(state.value),
        f64::from(state.min),
        f64::from(state.max),
    )
}

#[cfg(test)]
#[path = "stateful/tests.rs"]
mod tests;
