//! Field-instance routing: `Cx::edit_field` (D3).
//!
//! The focused node carries the `TextEdit` instance id stamped by
//! `view_auto`, so editing needs no key path at all: same-label fields stay
//! distinct, and a field nested under unkeyed containers still edits.

use zelo_core::FieldId;
use zelo_kit::{EditOutcome, TextEdit};

use super::{AppEvent, Cx};

impl Cx<'_> {
    /// Routes one event to `edit` only when it is the field that holds focus.
    ///
    /// `TextEdit::view_auto` stamps the edit's instance id on the painted
    /// node, so this needs no `.key(..)` and no ancestor key paths: two
    /// same-label fields stay distinct, and a field under unkeyed containers
    /// still edits. For any other field the event is a no-op
    /// (`handled == false`), so a handler can call `edit_field` for every
    /// field unconditionally.
    ///
    /// A dropped text edit means the frame never rebuilds; with `From` the
    /// call *is* the return value:
    ///
    /// ```
    /// # use zelo::prelude::*;
    /// # struct App2 { draft: TextEdit }
    /// # impl App2 {
    /// # fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
    /// cx.edit_field(&mut self.draft, &event).into()
    /// # }
    /// # }
    /// ```
    ///
    /// [`Cx::edit_text`] remains for apps that route by `focused_key`.
    pub fn edit_field(&mut self, edit: &mut TextEdit, event: &AppEvent) -> EditOutcome {
        if !self.focused_field_is(edit.id()) {
            return EditOutcome::default();
        }
        self.edit_text(edit, event)
    }

    fn focused_field_is(&self, id: FieldId) -> bool {
        let Some(focused) = self.arena.focused() else {
            return false;
        };
        zelo_core::is_effectively_visible(self.arena, focused)
            && self
                .arena
                .get(focused)
                .is_some_and(|node| node.field_id() == Some(id))
    }
}
