//! Painted input element: recessed well, focus ring, and IME caret geometry.

use zelo_core::{
    Arena, Color, Edges, NodeId, Overflow, PhaseError, Rect, SemanticRole, TextAlign, caret_rect,
};

use crate::{El, InteractionState, Theme};

use super::TextEdit;

/// Padding of the input well, in logical pixels.
const PADDING: Edges = Edges::xy(10.0, 8.0);

impl TextEdit {
    /// Approximate IME/caret rect in logical pixels, relative to `bounds`.
    #[must_use]
    pub fn ime_caret_rect(&self, bounds: Rect) -> Rect {
        caret_rect(&self.text, self.cursor, bounds, self.font_size, PADDING)
    }

    /// Builds the input element with an accent focus ring.
    #[must_use]
    pub fn view_focused(&self, theme: &Theme, focused: bool) -> El {
        let state = if focused {
            InteractionState::IDLE.focus()
        } else {
            InteractionState::IDLE
        };
        self.view_state(theme, state)
    }

    /// Builds the input element in `state`: recessed well, hairline border, and a
    /// crisp 2px accent ring while focused.
    ///
    /// The well clips its own text, so a long value or a wide composition is
    /// scrolled out of sight instead of painting over the surrounding card.
    #[must_use]
    pub fn view_state(&self, theme: &Theme, state: InteractionState) -> El {
        let placeholder = self.is_placeholder();
        let color: Color = if placeholder {
            theme.text_muted
        } else {
            theme.text
        };
        let height = if self.multiline {
            self.view_height
        } else {
            theme.control_h
        };
        let (border_w, border_color) = if state.is_focused() {
            (theme.border_thick, theme.focus_ring)
        } else if state.is_hovered() {
            (theme.border_hairline, theme.border_strong)
        } else {
            (theme.border_hairline, theme.border)
        };
        let fill = if !state.is_enabled() {
            theme.surface
        } else {
            theme.input_bg
        };
        let focused = state.is_focused();
        let selection_or_caret = self.paint_selection().or_else(|| {
            focused.then(|| {
                let pos = if placeholder {
                    0
                } else {
                    self.display_cursor()
                };
                (pos, pos)
            })
        });
        El::new()
            .role(SemanticRole::TextInput)
            .focusable(state.is_enabled())
            .disabled(!state.is_enabled())
            .focused(focused)
            .label(
                self.label
                    .clone()
                    .unwrap_or_else(|| self.placeholder.clone()),
            )
            .text_align(TextAlign::Start)
            .text_wrap(self.multiline)
            .center_vertical(!self.multiline)
            .font_size(self.font_size)
            .bg(fill)
            .fg(color)
            .border(border_w, border_color)
            .radius(theme.radius_sm)
            .overflow(Overflow::Hidden)
            .padding(Edges {
                left: PADDING.left - self.scroll_x,
                right: PADDING.right + self.scroll_x,
                top: PADDING.top - self.scroll_y,
                bottom: PADDING.bottom + self.scroll_y,
            })
            .h(height)
            .selection(selection_or_caret)
            .selection_color(theme.selection)
            .caret_color(theme.caret)
            .text_display(&self.display_text())
    }

    /// Builds the input element state-free: hover/press/focus borders
    /// paint declaratively, so focus moves never rebuild the view. The
    /// caret (a collapsed selection at the cursor) is set unconditionally
    /// and gated on effective focus at emission, matching [`Self::view_state`]
    /// in every other respect.
    #[must_use]
    pub fn view_auto(&self, theme: &Theme, enabled: bool) -> El {
        let placeholder = self.is_placeholder();
        let color: Color = if placeholder {
            theme.text_muted
        } else {
            theme.text
        };
        let height = if self.multiline {
            self.view_height
        } else {
            theme.control_h
        };
        let fill = if enabled {
            theme.input_bg
        } else {
            theme.surface
        };
        let caret_pos = if placeholder {
            0
        } else {
            self.display_cursor()
        };
        let selection_or_caret = self.paint_selection().or(Some((caret_pos, caret_pos)));
        El::new()
            .role(SemanticRole::TextInput)
            .focusable(enabled)
            .disabled(!enabled)
            .focused(false)
            .label(
                self.label
                    .clone()
                    .unwrap_or_else(|| self.placeholder.clone()),
            )
            .text_align(TextAlign::Start)
            .text_wrap(self.multiline)
            .center_vertical(!self.multiline)
            .font_size(self.font_size)
            .bg(fill)
            .fg(color)
            .hover_border_color(theme.border_strong)
            .active_border_color(theme.border_strong)
            .focus_border_width(theme.border_thick)
            .focus_border_color(theme.focus_ring)
            .border(theme.border_hairline, theme.border)
            .radius(theme.radius_sm)
            .overflow(Overflow::Hidden)
            .padding(Edges {
                left: PADDING.left - self.scroll_x,
                right: PADDING.right + self.scroll_x,
                top: PADDING.top - self.scroll_y,
                bottom: PADDING.bottom + self.scroll_y,
            })
            .h(height)
            .selection(selection_or_caret)
            .selection_color(theme.selection)
            .caret_color(theme.caret)
            .text_display(&self.display_text())
    }

    /// Mounts the input element into `arena`, returning its node id.
    pub fn mount(&self, arena: &mut Arena, theme: &Theme) -> Result<NodeId, PhaseError> {
        self.view_focused(theme, false).mount(arena)
    }
}
