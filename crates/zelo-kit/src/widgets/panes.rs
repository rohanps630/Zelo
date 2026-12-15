//! Resizable split pane: two panes around a draggable divider handle
//! (pure-move extraction from `data.rs` for the per-file LOC ratchet).

use zelo_core::{AlignItems, FlexDirection, Overflow, Point, Rect, SemanticRole};

use crate::{El, InteractionState, Theme};

/// Hit thickness of a draggable split-pane handle in logical pixels
/// (Phase 4, C4): the painted divider is a 1px hairline
/// (`theme.border_hairline`) centred in this strip; the strip is the
/// slider's hit and focus target, so dragging and keyboard stepping
/// keep a generous target while the visual stays a hairline.
pub(super) const HANDLE_HIT_THICKNESS: f32 = 12.0;
// Table heights come from the shared metric scale (Phase 4, H11):
// `theme.header_h` for the header row, `theme.row_h` for body rows.

/// Split axis of a [`split_pane`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SplitOrientation {
    /// Left and right panes separated by a vertical divider.
    #[default]
    Horizontal,
    /// Top and bottom panes separated by a horizontal divider.
    Vertical,
}

/// Interactive split ratio and drag state for [`split_pane`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitState {
    ratio: f32,
    min_ratio: f32,
    max_ratio: f32,
    dragging: bool,
}

impl Default for SplitState {
    fn default() -> Self {
        Self::new(0.5)
    }
}

impl SplitState {
    #[must_use]
    pub fn new(ratio: f32) -> Self {
        Self {
            ratio: ratio.clamp(0.15, 0.85),
            min_ratio: 0.15,
            max_ratio: 0.85,
            dragging: false,
        }
    }

    #[must_use]
    pub fn with_bounds(mut self, min_ratio: f32, max_ratio: f32) -> Self {
        let min = min_ratio.clamp(0.05, 0.9);
        let max = max_ratio.clamp(min, 0.95);
        self.min_ratio = min;
        self.max_ratio = max;
        self.ratio = self.ratio.clamp(min, max);
        self
    }

    #[must_use]
    pub const fn ratio(&self) -> f32 {
        self.ratio
    }

    #[must_use]
    pub const fn is_dragging(&self) -> bool {
        self.dragging
    }

    pub fn set_ratio(&mut self, ratio: f32) -> bool {
        if !ratio.is_finite() {
            return false;
        }
        let next = ratio.clamp(self.min_ratio, self.max_ratio);
        if (next - self.ratio).abs() <= f32::EPSILON {
            return false;
        }
        self.ratio = next;
        true
    }

    /// Starts dragging when the pointer presses the split handle.
    pub fn pointer_down(&mut self) {
        self.dragging = true;
    }

    /// Updates the split ratio from `point` inside the split container's `bounds`.
    pub fn pointer_move(
        &mut self,
        orientation: SplitOrientation,
        bounds: Rect,
        point: Point,
    ) -> bool {
        if !self.dragging || bounds.is_empty() {
            return false;
        }
        let ratio = match orientation {
            SplitOrientation::Horizontal => (point.x - bounds.x) / bounds.width.max(1.0),
            SplitOrientation::Vertical => (point.y - bounds.y) / bounds.height.max(1.0),
        };
        self.set_ratio(ratio)
    }

    pub fn pointer_up(&mut self) -> bool {
        let was = self.dragging;
        self.dragging = false;
        was
    }
}

/// Resizable two-pane container with a draggable divider handle.
///
/// `label` names the handle for assistive technology and for the app's
/// `state_of(..)`, so nested splits keep distinct handles.
#[must_use]
#[track_caller]
pub fn split_pane(
    theme: &Theme,
    orientation: SplitOrientation,
    label: &str,
    state: &SplitState,
    first: El,
    second: El,
    handle_state: InteractionState,
) -> El {
    split_pane_core(
        theme,
        orientation,
        label,
        state,
        first,
        second,
        super::PaintMode::Baked(handle_state),
    )
}

/// Shared split-pane body (ADR 0011).
#[track_caller]
pub(crate) fn split_pane_core(
    theme: &Theme,
    orientation: SplitOrientation,
    label: &str,
    state: &SplitState,
    first: El,
    second: El,
    mode: super::PaintMode,
) -> El {
    let ratio = state.ratio();
    // Phase 4 (C4): the visible divider is a 1px hairline in a strong
    // tone (the old `border` tone vanished at 1px); hover/focus/drag
    // deepen it. Focus also draws the inset ring on the hit strip —
    // an outer ring would be painted over by the following pane.
    let (line_color, hover_line, active_line, focus_line) = match mode.baked() {
        Some(handle_state) => {
            let active = state.is_dragging() || handle_state.is_pressed();
            let fill = if active {
                theme.accent
            } else if handle_state.is_focused() {
                theme.focus_ring
            } else if handle_state.is_hovered() {
                theme.text_secondary
            } else {
                theme.border_strong
            };
            (fill, fill, fill, fill)
        }
        None => {
            let rest = if state.is_dragging() {
                theme.accent
            } else {
                theme.border_strong
            };
            (rest, theme.text_secondary, theme.accent, theme.focus_ring)
        }
    };
    let pane_a = crate::col()
        .flex_grow(ratio)
        .flex_basis(0.0)
        .min_w(0.0)
        .min_h(0.0)
        .overflow(Overflow::Hidden)
        .child(first);
    let pane_b = crate::col()
        .flex_grow((1.0 - ratio).max(0.01))
        .flex_basis(0.0)
        .min_w(0.0)
        .min_h(0.0)
        .overflow(Overflow::Hidden)
        .child(second);
    let line = match orientation {
        SplitOrientation::Horizontal => El::new()
            .w(theme.border_hairline)
            .flex_grow(1.0)
            .flex_basis(0.0)
            .min_h(0.0)
            .bg(line_color)
            .hover_bg(hover_line)
            .active_bg(active_line)
            .focus_bg(focus_line)
            .pointer_events(false),
        SplitOrientation::Vertical => El::new()
            .h(theme.border_hairline)
            .flex_grow(1.0)
            .flex_basis(0.0)
            .min_w(0.0)
            .bg(line_color)
            .hover_bg(hover_line)
            .active_bg(active_line)
            .focus_bg(focus_line)
            .pointer_events(false),
    };
    let mut handle = match orientation {
        SplitOrientation::Horizontal => El::new()
            .role(SemanticRole::Slider)
            .focusable(true)
            .label(label)
            .numeric(f64::from(ratio), 0.0, 1.0)
            .w(HANDLE_HIT_THICKNESS)
            .flex_shrink(0.0)
            .align(AlignItems::Center)
            .child(line),
        SplitOrientation::Vertical => El::new()
            .role(SemanticRole::Slider)
            .focusable(true)
            .label(label)
            .numeric(f64::from(ratio), 0.0, 1.0)
            .direction(FlexDirection::Row)
            .h(HANDLE_HIT_THICKNESS)
            .flex_shrink(0.0)
            .align(AlignItems::Center)
            .child(line),
    };
    match mode.baked() {
        Some(state) if state.is_focused() => {
            handle = handle.border(theme.border_thick, theme.focus_ring);
        }
        Some(_) => {}
        None => {
            handle = handle
                .focus_border_width(theme.border_thick)
                .focus_border_color(theme.focus_ring);
        }
    }
    let direction = match orientation {
        SplitOrientation::Horizontal => FlexDirection::Row,
        SplitOrientation::Vertical => FlexDirection::Column,
    };
    El::new()
        .direction(direction)
        .align(AlignItems::Stretch)
        .overflow(Overflow::Hidden)
        .children([pane_a, handle, pane_b])
}
