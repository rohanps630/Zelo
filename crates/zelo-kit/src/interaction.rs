//! The interaction state every control widget renders itself from.
//!
//! Apps resolve one [`InteractionState`] per control while building their view,
//! so hover, press, focus, and disabled visuals stay a pure function of the
//! state instead of widget-internal bookkeeping.

/// Hover, press, focus, and disabled state of one control in a built view.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InteractionState {
    /// The pointer is over the control.
    pub hovered: bool,
    /// The pointer is pressed on the control.
    pub pressed: bool,
    /// The control holds keyboard focus.
    pub focused: bool,
    /// The control refuses input and renders low-emphasis.
    pub disabled: bool,
}

impl InteractionState {
    /// Resting, enabled, unfocused control.
    pub const IDLE: Self = Self {
        hovered: false,
        pressed: false,
        focused: false,
        disabled: false,
    };

    #[must_use]
    pub const fn new() -> Self {
        Self::IDLE
    }

    /// The same state, hovered.
    #[must_use]
    pub fn hover(mut self) -> Self {
        self.hovered = true;
        self
    }

    /// The same state, pressed.
    #[must_use]
    pub fn press(mut self) -> Self {
        self.pressed = true;
        self
    }

    /// The same state, keyboard-focused.
    #[must_use]
    pub fn focus(mut self) -> Self {
        self.focused = true;
        self
    }

    /// The same state, disabled.
    #[must_use]
    pub fn disable(mut self) -> Self {
        self.disabled = true;
        self
    }

    /// True when the control accepts pointer and keyboard input.
    #[must_use]
    pub const fn is_enabled(self) -> bool {
        !self.disabled
    }

    /// True while the control shows its pressed fill (never while disabled).
    #[must_use]
    pub const fn is_pressed(self) -> bool {
        self.pressed && !self.disabled
    }

    /// True while the control shows its hover fill (never while disabled).
    #[must_use]
    pub const fn is_hovered(self) -> bool {
        self.hovered && !self.disabled
    }

    /// True while the control draws its focus ring (never while disabled).
    #[must_use]
    pub const fn is_focused(self) -> bool {
        self.focused && !self.disabled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_controls_never_show_hover_press_or_focus() {
        let disabled = InteractionState::IDLE.hover().press().focus().disable();
        assert!(!disabled.is_enabled());
        assert!(!disabled.is_hovered());
        assert!(!disabled.is_pressed());
        assert!(!disabled.is_focused());

        let engaged = InteractionState::IDLE.hover().press().focus();
        assert!(engaged.is_enabled());
        assert!(engaged.is_hovered());
        assert!(engaged.is_pressed());
        assert!(engaged.is_focused());
        assert_eq!(InteractionState::new(), InteractionState::default());
    }
}
