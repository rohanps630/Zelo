//! Accessibility-state builders for `El`: the form/live semantics assistive
//! technology announces beyond label and role.

use zelo_core::Live;

use super::El;

impl El {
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
