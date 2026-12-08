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
    #[must_use]
    pub fn between(value: f64, min: f64, max: f64) -> Self {
        Self {
            value: value.clamp(min, max),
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
        ] {
            assert!(role.is_control(), "{role:?} is a control");
        }
        for role in [
            SemanticRole::Container,
            SemanticRole::Text,
            SemanticRole::Menu,
            SemanticRole::ScrollView,
            SemanticRole::Dialog,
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
}
