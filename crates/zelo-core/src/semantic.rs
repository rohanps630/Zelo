//! Semantic roles and the accessibility state a retained node carries.
//!
//! A role names what a node *is* — a checkbox, a tab, a dialog — so
//! hit-testing, keyboard traversal, AccessKit, and the headless harness all
//! describe the same control. The checked, numeric, and expanded flags are the
//! state assistive technology announces for it.

use serde::{Deserialize, Serialize};

/// Semantic role shared by hit-testing, AccessKit, and the headless agent harness.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SemanticRole {
    #[default]
    Container,
    Text,
    Button,
    Checkbox,
    Radio,
    Switch,
    Slider,
    /// One selectable tab inside a tab strip.
    Tab,
    /// A floating command panel that groups [`SemanticRole::MenuItem`] rows.
    Menu,
    /// One command inside a [`SemanticRole::Menu`].
    MenuItem,
    TextInput,
    ScrollView,
    Dialog,
    /// A heading (page/section title) assistive technology can navigate by.
    Heading,
    /// One row inside a tree hierarchy (tree widget rows).
    TreeItem,
    /// One data row inside a table; selection rides the `checked` flag.
    TableRow,
    /// A determinate progress indicator; value rides `numeric` (0.0..=1.0).
    ProgressBar,
    /// A combo-box field (text value plus a popup list); open state rides `expanded`.
    ComboBox,
    /// A group of mutually exclusive [`SemanticRole::Radio`] choices.
    RadioGroup,
    /// A list container (roving options ride [`SemanticRole::ListItem`]).
    List,
    /// One selectable option row inside a [`SemanticRole::List`].
    ListItem,
    /// A data table container.
    Table,
    /// One cell inside a [`SemanticRole::TableRow`].
    Cell,
    /// A table column header cell.
    ColumnHeader,
    /// A non-modal grouping container.
    Group,
    /// A floating popover panel; unlike `Dialog` it never traps focus
    /// or announces modal (T28g).
    Popover,
}

/// Declarative paint overrides for interaction states, resolved at emission
/// against the arena's current hovered/pressed/focused node — so a hover or
/// focus transition repaints two nodes instead of rebuilding the whole view.
/// Every slot is optional; unset slots fall back to the node's base paint and
/// then to less-specific states. Fills resolve active > hover > focus > base;
/// borders resolve focus > active > hover (Phase 3/B3), so a focused control
/// under the pointer or a press keeps its focus-ring colour instead of
/// washing out to the hover grey. The `focus_ring_*` slots are the outer
/// ring (see [`InteractionStyles::focus_ring_width`]), painted outside the
/// node's bounds with a clear gap, so focus reads on filled accents too.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct InteractionStyles {
    /// Fill while hovered.
    pub hover_bg: Option<crate::geometry::Color>,
    /// Text/icon colour while hovered.
    pub hover_fg: Option<crate::geometry::Color>,
    /// Border width while hovered.
    pub hover_border_width: Option<f32>,
    /// Border colour while hovered.
    pub hover_border_color: Option<crate::geometry::Color>,
    /// Fill while pressed (pointer down on the node).
    pub active_bg: Option<crate::geometry::Color>,
    /// Text/icon colour while pressed.
    pub active_fg: Option<crate::geometry::Color>,
    /// Border width while pressed.
    pub active_border_width: Option<f32>,
    /// Border colour while pressed.
    pub active_border_color: Option<crate::geometry::Color>,
    /// Fill while keyboard-focused.
    pub focus_bg: Option<crate::geometry::Color>,
    /// Text/icon colour while keyboard-focused.
    pub focus_fg: Option<crate::geometry::Color>,
    /// Border width while keyboard-focused (the classic inset focus ring).
    pub focus_border_width: Option<f32>,
    /// Border colour while keyboard-focused.
    pub focus_border_color: Option<crate::geometry::Color>,
    /// Width of the outer focus ring painted while keyboard-focused: a
    /// stroked rounded rect expanded past the node's bounds by
    /// `focus_ring_gap + focus_ring_width`, so the ring never touches the
    /// fill (Phase 3/B1: one ring system, visible on filled accents).
    /// Painted only when [`InteractionStyles::focus_ring_color`] is also set.
    pub focus_ring_width: Option<f32>,
    /// Colour of the outer focus ring.
    pub focus_ring_color: Option<crate::geometry::Color>,
    /// Clear space between the node's edge and the outer ring, in logical
    /// pixels (`None` = the paint layer's 2px default).
    pub focus_ring_gap: Option<f32>,
}

/// Live-region politeness for transient/status content: assistive technology
/// announces changes to the node's text without moving focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Live {
    /// Announce at the next natural pause.
    Polite,
    /// Interrupt and announce immediately (assertive: errors, alerts).
    Assertive,
}

impl SemanticRole {
    /// True when a pointer or the keyboard can operate this role as a control.
    ///
    /// A [`SemanticRole::Menu`] container and a [`SemanticRole::Dialog`] group
    /// controls without being one, so only the leaf roles count here.
    #[must_use]
    pub const fn is_control(self) -> bool {
        matches!(
            self,
            Self::Button
                | Self::Checkbox
                | Self::Radio
                | Self::Switch
                | Self::Slider
                | Self::Tab
                | Self::MenuItem
                | Self::TextInput
                | Self::TreeItem
                | Self::TableRow
                | Self::ComboBox
                | Self::ListItem
        )
    }
}

/// Value and optional bounds of a range control, as assistive technology reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumericValue {
    /// Current position of the thumb or value.
    pub value: f64,
    /// Lower bound, when the control has one.
    pub min: Option<f64>,
    /// Upper bound, when the control has one.
    pub max: Option<f64>,
}

impl NumericValue {
    /// Unbounded value, such as a scroll position.
    #[must_use]
    pub const fn new(value: f64) -> Self {
        Self {
            value,
            min: None,
            max: None,
        }
    }

    /// Value clamped inside an explicit `min..=max` range, such as a slider.
    ///
    /// Bounds are sanitised first (`f64::clamp` *panics* on inverted or NaN
    /// bounds): non-finite `min` becomes `0.0`, non-finite `max` becomes the
    /// sanitised `min`, inverted bounds are swapped, and a non-finite
    /// `value` lands on the sanitised `min`.
    #[must_use]
    pub fn between(value: f64, min: f64, max: f64) -> Self {
        let min = if min.is_finite() { min } else { 0.0 };
        let max = if max.is_finite() { max } else { min };
        let (min, max) = if max < min { (max, min) } else { (min, max) };
        let value = if value.is_finite() {
            value.clamp(min, max)
        } else {
            min
        };
        Self {
            value,
            min: Some(min),
            max: Some(max),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_leaf_controls_are_interactive_roles() {
        for role in [
            SemanticRole::Button,
            SemanticRole::Checkbox,
            SemanticRole::Radio,
            SemanticRole::Switch,
            SemanticRole::Slider,
            SemanticRole::Tab,
            SemanticRole::MenuItem,
            SemanticRole::TextInput,
            SemanticRole::TreeItem,
            SemanticRole::TableRow,
            SemanticRole::ComboBox,
            SemanticRole::ListItem,
        ] {
            assert!(role.is_control(), "{role:?} is a control");
        }
        for role in [
            SemanticRole::Container,
            SemanticRole::Text,
            SemanticRole::Menu,
            SemanticRole::ScrollView,
            SemanticRole::Dialog,
            SemanticRole::Heading,
            SemanticRole::ProgressBar,
            SemanticRole::RadioGroup,
            SemanticRole::List,
            SemanticRole::Table,
            SemanticRole::Cell,
            SemanticRole::ColumnHeader,
            SemanticRole::Group,
            SemanticRole::Popover,
        ] {
            assert!(!role.is_control(), "{role:?} groups controls");
        }
        assert_eq!(SemanticRole::default(), SemanticRole::Container);
    }

    #[test]
    fn numeric_values_clamp_inside_their_range() {
        let clamped = NumericValue::between(1.4, 0.0, 1.0);
        assert_eq!(clamped.value, 1.0);
        assert_eq!(clamped.min, Some(0.0));
        assert_eq!(clamped.max, Some(1.0));

        let unbounded = NumericValue::new(-3.5);
        assert_eq!(unbounded.value, -3.5);
        assert_eq!(unbounded.min, None);
        assert_eq!(unbounded.max, None);
    }

    #[test]
    fn numeric_value_between_sanitises_inverted_and_non_finite_bounds() {
        // `f64::clamp` panics on inverted/NaN bounds; `between` must not.
        let inverted = NumericValue::between(0.5, 10.0, 0.0);
        assert_eq!(inverted.value, 0.5);
        assert_eq!(inverted.min, Some(0.0));
        assert_eq!(inverted.max, Some(10.0));

        let nan_bounds = NumericValue::between(5.0, f64::NAN, f64::INFINITY);
        assert_eq!(nan_bounds.min, Some(0.0));
        assert_eq!(nan_bounds.max, Some(0.0));
        assert_eq!(nan_bounds.value, 0.0);

        let nan_value = NumericValue::between(f64::NAN, 2.0, 4.0);
        assert_eq!(nan_value.value, 2.0);
    }
}
