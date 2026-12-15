//! Field-instance stamping: `El::field_id`.

use zelo_core::FieldId;

use super::El;

impl El {
    /// Marks this element as the painted control for the text-edit instance
    /// `id` (D3), so the runtime's `Cx::edit_field` routes editing here while
    /// this node holds focus.
    ///
    /// `TextEdit::view_auto` stamps this itself; a hand-built input stamps it
    /// on the node that actually takes focus. Like `.on_press(..)`, the stamp
    /// is replaced on every rebuild, earns no dirty flags, and never reaches
    /// semantic JSON.
    #[must_use]
    pub fn field_id(mut self, id: FieldId) -> Self {
        self.node.set_field_id(Some(id));
        self
    }
}
