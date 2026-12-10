//! Accessibility-state builders for `El`: the form/live semantics assistive
//! technology announces beyond label and role.

use zelo_core::{Live, NumericValue};

use super::El;

impl El {
    /// Checked state announced for a checkbox, switch, radio option, or tab.
    #[must_use]
    pub fn checked(mut self, checked: bool) -> Self {
        self.node.checked = Some(checked);
        self
    }

    /// Value and bounds of a range control, announced as a numeric value.
    #[must_use]
    pub fn numeric(mut self, value: f64, min: f64, max: f64) -> Self {
        self.node.numeric = Some(NumericValue::between(value, min, max));
        self
    }

    /// Expanded state of a disclosure or menu trigger.
    #[must_use]
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.node.expanded = Some(expanded);
        self
    }

    /// Hierarchical level of this node within a structure — a tree
    /// row's zero-based depth (roots are level 0), announced to
    /// assistive technology as `aria-level` (T28e).
    #[must_use]
    pub fn level(mut self, level: u32) -> Self {
        self.node.level = Some(level);
        self
    }

    /// Marks the control invalid (WCAG 3.3.1): its value failed validation.
    #[must_use]
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.node.invalid = invalid;
        self
    }

    /// Marks the field required: it must be filled before submit.
    #[must_use]
    pub fn required(mut self, required: bool) -> Self {
        self.node.required = required;
        self
    }

    /// Sets the accessible description linked to this control (typically its
    /// helper or error text, announced with the control's name).
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.node.description = Some(description.into());
        self
    }

    /// Marks this node a live region with the given politeness, so changes
    /// to its text are announced without moving focus (toasts, inline errors).
    #[must_use]
    pub fn live(mut self, live: Live) -> Self {
        self.node.live = Some(live);
        self
    }
}
