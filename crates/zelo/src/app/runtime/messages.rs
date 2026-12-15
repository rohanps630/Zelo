//! Element-message delivery (D1/D2): a typed message from a control is a
//! worker message plus a guaranteed rebuild.
//!
//! Delivery shares `App::on_message` with background workers, so an app has one
//! handler and one downcast pattern. The difference is the source: a message
//! that came from an element always rebuilds, because a control's payload is
//! almost always a state change and forgetting `Update::Rebuild` there was the
//! most common silent bug.

use zelo_core::ElMessage;

use super::Runtime;
use crate::app::App;
use zelo_cpu::RenderBackend;

impl<A: App, R: RenderBackend> Runtime<A, R> {
    /// Delivers a fresh clone of `message` to `App::on_message` and schedules
    /// exactly one rebuild, whatever the handler returned (D2).
    ///
    /// Worker and timer messages keep their explicit `Update` semantics; only
    /// element-originated messages take this path.
    pub(crate) fn deliver_element_message(&mut self, message: ElMessage) -> bool {
        let payload = message.instantiate();
        let _ = self.with_cx(|app, cx| app.on_message(payload, cx));
        self.needs_rebuild = true;
        self.needs_redraw = true;
        true
    }
}
