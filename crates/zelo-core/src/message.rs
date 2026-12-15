//! A type-erased, cloneable message attached to an element.
//!
//! `El::on_press(msg)` stores one of these on the node. On activation the
//! runtime asks it for a fresh clone and delivers that to `App::on_message`,
//! which downcasts to the app's own message type. This keeps the payload typed
//! where it is written and read, without a generic on `El` or the widget suite.
//!
//! The closure is `Send + Sync` so the same node field is valid whatever thread
//! activation happens on (AccessKit requests may arrive from an assistive
//! technology thread).

use std::any::Any;
use std::fmt;
use std::sync::Arc;

type Factory = Arc<dyn Fn() -> Box<dyn Any + Send> + Send + Sync>;

/// A cloneable factory for one element's activation message.
///
/// The node stores the factory, not the value, so every activation delivers a
/// fresh clone and a handler can mutate the payload without affecting later
/// activations. `Debug` is manual: the closure cannot be inspected, and the
/// message must never leak into semantic JSON or goldens.
#[derive(Clone)]
pub struct ElMessage(Factory);

impl ElMessage {
    /// Wraps `message` in a factory that clones it on every activation.
    #[must_use]
    pub fn new<M: Clone + Send + Sync + 'static>(message: M) -> Self {
        Self(Arc::new(move || Box::new(message.clone())))
    }

    /// Produces a fresh message instance, type-erased exactly like a worker
    /// message so `App::on_message` has one signature for both.
    #[must_use]
    pub fn instantiate(&self) -> Box<dyn Any + Send> {
        (self.0)()
    }
}

impl fmt::Debug for ElMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ElMessage(..)")
    }
}
