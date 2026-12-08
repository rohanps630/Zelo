//! Thread-safe worker wakeup channel that wakes a sleeping event loop without polling.

use std::any::Any;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use zelo_platform::WakeCallback;

/// Type-erased message sent from a background thread or async task to `App::on_message`.
pub type WorkerMessage = Box<dyn Any + Send>;

#[derive(Default)]
struct SharedWakeup {
    queue: Mutex<VecDeque<WorkerMessage>>,
    waker: Mutex<Option<WakeCallback>>,
}

/// Cloneable, `Send + Sync` handle for pushing messages from background threads
/// into [`Runtime`] and waking the sleeping OS event loop immediately.
///
/// [`Runtime`]: crate::app::Runtime
#[derive(Clone)]
pub struct WakeupSender {
    shared: Arc<SharedWakeup>,
}

impl std::fmt::Debug for WakeupSender {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let pending = self.shared.queue.lock().map_or(0, |queue| queue.len());
        f.debug_struct("WakeupSender")
            .field("pending", &pending)
            .finish()
    }
}

impl WakeupSender {
    /// Queues a typed message for [`App::on_message`] and wakes the window loop.
    ///
    /// [`App::on_message`]: crate::app::App::on_message
    pub fn send<T: Send + 'static>(&self, message: T) {
        if let Ok(mut queue) = self.shared.queue.lock() {
            queue.push_back(Box::new(message));
        }
        self.wake();
    }

    /// Wakes the sleeping platform event loop without queuing a message.
    pub fn wake(&self) {
        let callback = self
            .shared
            .waker
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().cloned());
        if let Some(callback) = callback {
            callback();
        }
    }
}

/// Runtime-owned side of the worker wakeup channel.
#[derive(Default)]
pub(super) struct WakeupQueue {
    shared: Arc<SharedWakeup>,
}

impl std::fmt::Debug for WakeupQueue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let pending = self.shared.queue.lock().map_or(0, |queue| queue.len());
        f.debug_struct("WakeupQueue")
            .field("pending", &pending)
            .finish()
    }
}

impl WakeupQueue {
    #[must_use]
    pub(super) fn new() -> Self {
        Self {
            shared: Arc::new(SharedWakeup::default()),
        }
    }

    #[must_use]
    pub(super) fn sender(&self) -> WakeupSender {
        WakeupSender {
            shared: Arc::clone(&self.shared),
        }
    }

    /// Installs the platform's event-loop waker (`EventLoopProxy::send_event`).
    pub(super) fn set_waker(&self, waker: WakeCallback) {
        let has_pending = self
            .shared
            .queue
            .lock()
            .is_ok_and(|queue| !queue.is_empty());
        if let Ok(mut slot) = self.shared.waker.lock() {
            *slot = Some(Arc::clone(&waker));
        }
        // If a worker already queued messages before the window loop started,
        // wake immediately so nothing sits unread.
        if has_pending {
            waker();
        }
    }

    /// Drains all queued worker messages in FIFO order.
    pub(super) fn drain(&self) -> Vec<WorkerMessage> {
        self.shared
            .queue
            .lock()
            .map_or_else(|_| Vec::new(), |mut queue| queue.drain(..).collect())
    }
}
