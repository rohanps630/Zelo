//! Stateful disclosure and numeric controls: accordion sections, number
//! inputs, and ranged sliders whose value lives in an app-owned state struct
//! next to the view instead of being re-derived from labels each frame.

use zelo_core::{AlignItems, FontWeight, IconKind, Point, Rect, SemanticRole};

use super::controls::{ButtonVariant, button_styled, slider};
use crate::{El, InteractionState, TextEdit, Theme};

/// Height of an accordion header row.
const HEADER_HEIGHT: f32 = 34.0;
/// Width of a number-input stepper button.
const STEPPER_WIDTH: f32 = 34.0;
/// Height of a number-input row.
const NUMBER_HEIGHT: f32 = 34.0;
/// Diameter of an accordion disclosure icon.
const DISCLOSURE_SIZE: f32 = 16.0;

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
/// with the body mounted only while open.
#[must_use]
pub fn collapsible(
    theme: &Theme,
    title: &str,
    body: El,
    state: CollapsibleState,
    interaction: InteractionState,
) -> El {
    let mut column = crate::col()
        .role(SemanticRole::Container)
        .gap(theme.space_sm)
        .child(accordion_header(theme, title, state.is_open(), interaction));
    if state.is_open() {
        column = column.child(body);
    }
    column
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
pub fn accordion(
    theme: &Theme,
    sections: Vec<(String, El)>,
    state: &AccordionState,
    interaction: impl Fn(usize) -> InteractionState,
) -> El {
    let mut column = crate::col()
        .role(SemanticRole::Container)
        .gap(theme.space_sm);
    for (index, (title, body)) in sections.into_iter().enumerate() {
        let open = state.is_open(index);
        column = column.child(
            crate::col().gap(theme.space_sm).children(
                [
                    Some(accordion_header(theme, &title, open, interaction(index))),
                    open.then_some(body),
                ]
                .into_iter()
                .flatten(),
            ),
        );
    }
    column
}

fn accordion_header(theme: &Theme, title: &str, open: bool, interaction: InteractionState) -> El {
    let fill = if interaction.is_pressed() && interaction.is_enabled() {
        theme.surface_active
    } else if interaction.is_hovered() {
        theme.surface_hover
    } else {
        theme.surface
    };
    crate::row()
        .role(SemanticRole::Button)
        .label(format!("Section {title}"))
        .expanded(open)
        .focusable(interaction.is_enabled())
        .disabled(!interaction.is_enabled())
        .align(AlignItems::Center)
        .gap(theme.space_sm)
        .h(HEADER_HEIGHT)
        .px(theme.space_md, 0.0)
        .bg(fill)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_sm)
        .children([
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
        let (min, max) = if max < min { (max, min) } else { (min, max) };
        Self {
            value: value.clamp(min, max),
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
        let clamped = value.clamp(self.min, self.max);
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
pub fn number_input(
    theme: &Theme,
    label: &str,
    state: &NumberInputState,
    edit: &TextEdit,
    interaction: InteractionState,
) -> El {
    let minus_label = format!("{label} decrease");
    let plus_label = format!("{label} increase");
    crate::row()
        .role(SemanticRole::Container)
        .label(label)
        .gap(theme.space_sm)
        .align(AlignItems::Center)
        .h(NUMBER_HEIGHT)
        .children([
            button_styled(theme, "-", ButtonVariant::Secondary, interaction)
                .w(STEPPER_WIDTH)
                .label(minus_label)
                .numeric(
                    f64::from(state.value),
                    f64::from(state.min),
                    f64::from(state.max),
                ),
            edit.view_state(theme, interaction).flex_grow(1.0),
            button_styled(theme, "+", ButtonVariant::Secondary, interaction)
                .w(STEPPER_WIDTH)
                .label(plus_label)
                .numeric(
                    f64::from(state.value),
                    f64::from(state.min),
                    f64::from(state.max),
                ),
        ])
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
        let (min, max) = if max < min { (max, min) } else { (min, max) };
        Self {
            value: value.clamp(min, max),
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
        let clamped = value.clamp(self.min, self.max);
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
pub fn range_slider(
    theme: &Theme,
    label: &str,
    state: &RangeSliderState,
    width: f32,
    interaction: InteractionState,
) -> El {
    slider(theme, label, state.normalized(), width, interaction).numeric(
        f64::from(state.value),
        f64::from(state.min),
        f64::from(state.max),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::col;
    use zelo_core::{Arena, FramePhase, Size, compute_layout};

    fn mount(el: El) -> Result<Arena, zelo_core::PhaseError> {
        let mut arena = Arena::new();
        let root = el.w(400.0).h(400.0).mount(&mut arena)?;
        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(400.0, 400.0))?;
        Ok(arena)
    }

    #[test]
    fn accordion_state_toggles_and_opens_exclusively() {
        let mut state = AccordionState::new(3);
        assert!(state.is_open(0) && !state.is_open(1));
        assert!(state.toggle(1));
        assert!(state.is_open(1));
        assert!(state.open_exclusive(2));
        assert!(!state.is_open(0) && !state.is_open(1) && state.is_open(2));
        assert!(!state.toggle(99), "out of range is a no-op");
    }

    #[test]
    fn number_and_range_states_clamp_and_snap() {
        let mut number = NumberInputState::new(5.0, 0.0, 10.0, 2.0);
        assert!(number.increment());
        assert_eq!(number.value(), 7.0);
        assert!(number.set_from_text("99"));
        assert_eq!(number.value(), 10.0);
        assert!(!number.increment(), "already at max");
        assert!(!number.set_from_text("abc"));

        let mut range = RangeSliderState::new(0.0, 0.0, 100.0, 5.0);
        assert!(range.set_from_pointer(Rect::new(0.0, 0.0, 200.0, 20.0), Point::new(103.0, 10.0)));
        assert_eq!(range.value(), 50.0);
        assert_eq!(range.normalized(), 0.5);
        assert!(range.step_by(-1));
        assert_eq!(range.value(), 45.0);
    }

    #[test]
    fn stateful_widgets_mount_cleanly() -> Result<(), zelo_core::PhaseError> {
        let theme = Theme::dark();
        let edit = TextEdit::single_line().with_text("42");
        let arena = mount(col().gap(8.0).children([
            collapsible(
                &theme,
                "Details",
                crate::text("Body"),
                CollapsibleState::new(true),
                InteractionState::IDLE,
            ),
            accordion(
                &theme,
                vec![
                    ("One".to_owned(), crate::text("First")),
                    ("Two".to_owned(), crate::text("Second")),
                ],
                &AccordionState::new(2),
                |_| InteractionState::IDLE,
            ),
            number_input(
                &theme,
                "Amount",
                &NumberInputState::new(42.0, 0.0, 100.0, 1.0),
                &edit,
                InteractionState::IDLE,
            ),
            range_slider(
                &theme,
                "Volume",
                &RangeSliderState::new(50.0, 0.0, 100.0, 5.0),
                200.0,
                InteractionState::IDLE,
            ),
        ]))?;
        assert!(arena.len() > 10, "every widget mounted: {}", arena.len());
        Ok(())
    }
}
