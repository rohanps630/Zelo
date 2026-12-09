//! Declarative interaction-state paint overrides for `El`.
//!
//! Setting these lets the runtime repaint a hover/press/focus transition by
//! re-emitting the two affected nodes only — no `view()` rebuild — as long
//! as the app's view does not itself read interaction state (see
//! `Cx::state_of` in the `zelo` facade). Widgets built on these (e.g.
//! `button_auto`) get the fast path automatically.

use zelo_core::{Color, InteractionStyles};

use super::El;

impl El {
    fn styles(&mut self) -> &mut InteractionStyles {
        self.node
            .interaction_styles
            .get_or_insert_with(|| Box::new(InteractionStyles::default()))
    }

    /// Fill painted while the pointer hovers this node.
    #[must_use]
    pub fn hover_bg(mut self, color: Color) -> Self {
        self.styles().hover_bg = Some(color);
        self
    }

    /// Text/icon colour painted while hovered.
    #[must_use]
    pub fn hover_fg(mut self, color: Color) -> Self {
        self.styles().hover_fg = Some(color);
        self
    }

    /// Border width painted while hovered.
    #[must_use]
    pub fn hover_border_width(mut self, width: f32) -> Self {
        self.styles().hover_border_width = Some(width);
        self
    }

    /// Border colour painted while hovered.
    #[must_use]
    pub fn hover_border_color(mut self, color: Color) -> Self {
        self.styles().hover_border_color = Some(color);
        self
    }

    /// Fill painted while pressed (pointer down on this node).
    #[must_use]
    pub fn active_bg(mut self, color: Color) -> Self {
        self.styles().active_bg = Some(color);
        self
    }

    /// Text/icon colour painted while pressed.
    #[must_use]
    pub fn active_fg(mut self, color: Color) -> Self {
        self.styles().active_fg = Some(color);
        self
    }

    /// Border width painted while pressed.
    #[must_use]
    pub fn active_border_width(mut self, width: f32) -> Self {
        self.styles().active_border_width = Some(width);
        self
    }

    /// Border colour painted while pressed.
    #[must_use]
    pub fn active_border_color(mut self, color: Color) -> Self {
        self.styles().active_border_color = Some(color);
        self
    }

    /// Fill painted while keyboard-focused.
    #[must_use]
    pub fn focus_bg(mut self, color: Color) -> Self {
        self.styles().focus_bg = Some(color);
        self
    }

    /// Text/icon colour painted while keyboard-focused.
    #[must_use]
    pub fn focus_fg(mut self, color: Color) -> Self {
        self.styles().focus_fg = Some(color);
        self
    }

    /// Border width painted while keyboard-focused (the focus ring).
    #[must_use]
    pub fn focus_border_width(mut self, width: f32) -> Self {
        self.styles().focus_border_width = Some(width);
        self
    }

    /// Border colour painted while keyboard-focused (the focus ring).
    #[must_use]
    pub fn focus_border_color(mut self, color: Color) -> Self {
        self.styles().focus_border_color = Some(color);
        self
    }
}
