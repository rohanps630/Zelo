//! Painted input element: recessed well, focus ring, and IME caret geometry.

use zelo_core::{
    Arena, BoxShadow, Color, Edges, NodeId, Overflow, PhaseError, Rect, SemanticRole, TextAlign,
    caret_rect,
};

use crate::{El, InteractionState, Theme};

use super::TextEdit;

/// Padding of the input well, in logical pixels.
const PADDING: Edges = Edges::xy(10.0, 8.0);

impl TextEdit {
    /// Approximate IME/caret rect in logical pixels, relative to `bounds`.
    #[must_use]
    pub fn ime_caret_rect(&self, bounds: Rect) -> Rect {
        // The painted text rides the scroll offsets (encoded into the
        // well padding), so the IME anchor must ride them too (H7).
        let bounds = Rect::new(
            bounds.x - self.scroll_x,
            bounds.y - self.scroll_y,
            bounds.width,
            bounds.height,
        );
        // Anchor to the painted composition, not the raw buffer: during IME
        // preedit the visible caret sits in the preedit, not at `cursor`.
        let display = self.display_text();
        caret_rect(
            display.as_ref(),
            self.display_cursor(),
            bounds,
            self.font_size,
            PADDING,
        )
    }

    /// Builds the input element with an accent focus ring.
    #[must_use]
    #[track_caller]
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
    #[track_caller]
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
        // Phase 3: hover lifts the well fill only; focus is the shared
        // outer ring (never a grey thick border, even under the pointer).
        // Phase 5 (A6): the resting field boundary is `border_strong`
        // (>= 3:1 against every host surface), not the hairline tone.
        let border = (theme.border_hairline, theme.border_strong);
        let fill = if !state.is_enabled() {
            theme.surface
        } else if state.is_hovered() {
            theme.surface_hover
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
        let mut el = El::new()
            .role(SemanticRole::TextInput)
            .field_id(self.id)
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
            .border(border.0, border.1)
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
            .selection_backward(self.cursor < self.anchor)
            .selection_color(theme.selection)
            .caret_color(theme.caret)
            .text_display(&self.display_text());
        if theme.dark {
            // A faint inner top shade gives dark wells a recessed read.
            el = el.shadow_secondary(BoxShadow::inset(
                0.0,
                1.0,
                1.0,
                0.0,
                Color::rgba(0, 0, 0, 50),
            ));
        }
        if focused {
            el = el
                .focus_ring_width(theme.border_thick)
                .focus_ring_gap(theme.focus_gap)
                .focus_ring_color(theme.focus_ring)
                .paint_focus_ring(true);
        }
        el
    }

    /// Builds the input element state-free: hover/press/focus borders
    /// paint declaratively, so focus moves never rebuild the view. The
    /// caret (a collapsed selection at the cursor) is set unconditionally
    /// and gated on effective focus at emission, matching [`Self::view_state`]
    /// in every other respect.
    ///
    /// The node carries this edit's [`id`](Self::id), so the runtime's
    /// `Cx::edit_field` routes editing to it while it holds focus — no
    /// `.key(..)` path is needed.
    #[must_use]
    #[track_caller]
    pub fn view_auto(&self, theme: &Theme, enabled: bool) -> El {
        self.view_auto_border(theme, enabled, theme.border_strong, false)
    }

    /// State-free view whose resting border turns `theme.danger` while the
    /// field fails validation, with matching `invalid` semantics.
    #[must_use]
    #[track_caller]
    pub fn view_auto_invalid(&self, theme: &Theme, enabled: bool, invalid: bool) -> El {
        let border = if invalid {
            theme.danger
        } else {
            theme.border_strong
        };
        self.view_auto_border(theme, enabled, border, invalid)
    }

    #[track_caller]
    fn view_auto_border(&self, theme: &Theme, enabled: bool, border: Color, invalid: bool) -> El {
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
        let mut el = El::new()
            .role(SemanticRole::TextInput)
            .field_id(self.id)
            .focusable(enabled)
            .disabled(!enabled)
            .invalid(invalid)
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
            .hover_bg(if enabled {
                theme.surface_hover
            } else {
                theme.surface
            })
            .focus_ring_width(theme.border_thick)
            .focus_ring_gap(theme.focus_gap)
            .focus_ring_color(theme.focus_ring)
            .border(theme.border_hairline, border)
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
            .selection_backward(self.cursor < self.anchor)
            .selection_color(theme.selection)
            .caret_color(theme.caret)
            .text_display(&self.display_text());
        if theme.dark {
            el = el.shadow_secondary(BoxShadow::inset(
                0.0,
                1.0,
                1.0,
                0.0,
                Color::rgba(0, 0, 0, 50),
            ));
        }
        el
    }

    /// Mounts the input element into `arena`, returning its node id.
    pub fn mount(&self, arena: &mut Arena, theme: &Theme) -> Result<NodeId, PhaseError> {
        self.view_focused(theme, false).mount(arena)
    }
}
