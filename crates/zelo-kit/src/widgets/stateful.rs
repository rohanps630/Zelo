//! Stateful disclosure and numeric controls: accordion sections, number
//! inputs, and ranged sliders whose value lives in an app-owned state struct
//! next to the view instead of being re-derived from labels each frame.

use zelo_core::{AlignItems, Edges, FontWeight, IconKind, Point, Rect, SemanticRole};

use super::controls::slider;
use super::controls_auto::slider_auto;
use crate::{El, InteractionState, Theme, divider};

/// Height of an accordion header row.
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
pub(crate) enum AccordionPaint<'a> {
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

pub(crate) use super::number_input::number_input_core;
use super::number_input::sane_bounds;
pub use super::number_input::{NumberInputState, number_input, number_input_styled};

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

    /// Sets from a pointer position inside `track`, snapped to the same
    /// `step` lattice the keyboard uses (P2-09): quantized from `min`,
    /// so pointer and keyboard steps produce identical values (the old
    /// absolute zero anchor put a nonzero `min` off the keyboard's grid).
    pub fn set_from_pointer(&mut self, track: Rect, point: Point) -> bool {
        if track.width <= 0.0 || !point.x.is_finite() {
            return false;
        }
        let fraction = ((point.x - track.x) / track.width).clamp(0.0, 1.0);
        let raw = self.min + fraction * (self.max - self.min);
        let snapped = if self.step > 0.0 {
            let steps = ((raw - self.min) / self.step).round();
            self.min + steps * self.step
        } else {
            raw
        };
        // The endpoints stay reachable: a pointer at either end lands on
        // `min`/`max` exactly, the same value keyboard stepping clamps
        // to (P2-09).
        let snapped = if raw <= self.min {
            self.min
        } else if raw >= self.max {
            self.max
        } else {
            snapped
        };
        self.set(snapped)
    }

    /// Keyboard stepping by `direction` steps, clamped to range.
    ///
    /// Steps onto the same `min`-anchored lattice the pointer snaps to
    /// (P2-09): an off-lattice value (including a clamped endpoint)
    /// moves to the next lattice point in the requested direction
    /// instead of drifting beside the grid.
    pub fn step_by(&mut self, direction: i32) -> bool {
        if self.step <= 0.0 || direction == 0 {
            return false;
        }
        // F14: locate the nearest lattice index with a small epsilon so
        // imprecise quotients (e.g. 1.3 at min 1.0, step 0.1) do not get
        // stuck; then move one lattice point in the requested direction.
        let current = (self.value - self.min) / self.step;
        let nearest = current.round();
        let on_lattice = (current - nearest).abs() <= 1e-3;
        let steps = if direction > 0 {
            if on_lattice {
                nearest + 1.0
            } else {
                current.floor() + 1.0
            }
        } else if on_lattice {
            nearest - 1.0
        } else {
            current.ceil() - 1.0
        };
        let target = self.min + steps * self.step;
        // Guarantee progress in the requested direction even when the
        // computed target rounds back to the current value.
        let target = if direction > 0 && target <= self.value {
            self.value + self.step * 0.5
        } else if direction < 0 && target >= self.value {
            self.value - self.step * 0.5
        } else {
            target
        };
        self.set(target)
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

#[cfg(test)]
mod slider_tests;
