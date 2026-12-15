//! Typed element messages: `El::on_press`.
//!
//! An element message is the data-carrying form of an action. A per-row delete
//! button says `on_press(RowMsg::Delete(row_id))` and the app's
//! `on_message` downcasts, instead of encoding the row into a `&'static str`
//! action id and matching key strings in `AppEvent::Activate`.

use zelo_core::{ElMessage, SemanticRole};

use super::El;

impl El {
    /// Delivers `msg` to `App::on_message` every time this element activates.
    ///
    /// Activation is the same event `El::action` responds to: pointer release
    /// on the control, Enter/Space while it is focused, or an assistive
    /// technology click. Every activation delivers a fresh clone, so the
    /// handler may mutate its copy freely.
    ///
    /// The element becomes focusable (so Tab reaches it) and gets
    /// [`SemanticRole::Button`] unless it already has a role, which is what
    /// makes it announced as clickable. A disabled or invisible element never
    /// delivers.
    ///
    /// ```
    /// use zelo_core::SemanticRole;
    /// use zelo_kit::button;
    ///
    /// #[derive(Clone, Debug, PartialEq)]
    /// enum Msg {
    ///     Delete(u64),
    /// }
    ///
    /// let el = button("Delete").on_press(Msg::Delete(37));
    /// assert_eq!(el.node().role, SemanticRole::Button);
    /// assert!(el.node().focusable);
    ///
    /// // Activation hands `App::on_message` a fresh clone of this value.
    /// let delivered = el
    ///     .node()
    ///     .message
    ///     .as_ref()
    ///     .map(zelo_core::ElMessage::instantiate);
    /// assert_eq!(
    ///     delivered.and_then(|message| message.downcast_ref::<Msg>().cloned()),
    ///     Some(Msg::Delete(37))
    /// );
    /// ```
    ///
    /// `El::action` and `El::on_press` are mutually exclusive on one control:
    /// a control that sets both delivers the message and the runtime reports
    /// the conflict once (`ZELO-015`).
    #[must_use]
    pub fn on_press<M: Clone + Send + Sync + 'static>(mut self, msg: M) -> Self {
        self.node.set_message(Some(ElMessage::new(msg)));
        self.node.focusable = true;
        if self.node.role == SemanticRole::Container {
            self.node.role = SemanticRole::Button;
        }
        self
    }
}
