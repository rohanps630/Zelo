//! Thread-safe worker wakeup channel that wakes a sleeping event loop without polling.

use std::any::Any;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use zelo_platform::WakeCallback;

use super::tasks::{TaggedMessage, TaskToken};

/// Type-erased message sent from a background thread or async task to `App::on_message`.
pub type WorkerMessage = Box<dyn Any + Send>;

/// Maximum queued worker messages (mirrors the timer queue's cap): a chatty
/// or buggy worker must not OOM the UI process while the loop is busy.
/// Excess messages are dropped newest-first and counted; the loop still wakes.
pub const MAX_PENDING_MESSAGES: usize = 1024;

#[derive(Default)]
struct SharedWakeup {
    queue: Mutex<VecDeque<WorkerMessage>>,
    waker: Mutex<Option<WakeCallback>>,
    dropped: std::sync::atomic::AtomicUsize,
    /// Set by shutdown (P2-08): the queue is closed, the waker detached,
    /// and a late sender neither queues (no growth) nor wakes.
    closed: std::sync::atomic::AtomicBool,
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
            // Check under the same lock close() uses to drain. A sender
            // paused before lock acquisition must not outlive the drain.
            if self.shared.closed.load(std::sync::atomic::Ordering::SeqCst) {
                return;
            }
            if queue.len() >= MAX_PENDING_MESSAGES {
                self.shared
                    .dropped
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            } else {
                queue.push_back(Box::new(message));
            }
        }
        self.wake();
    }

    /// Queues a typed message tagged with `token` and wakes the loop.
    ///
    /// The runtime drops the message at delivery time when the token is
    /// no longer current (owner cancelled, superseded, dropped, or the
    /// runtime shut down), so a late worker result can never reach a
    /// dead owner. Sending with an already-stale token is a no-op (the
    /// message is not queued and does not count against the cap); a
    /// token cancelled *after* sending is caught at delivery.
    pub fn send_tagged<T: Send + 'static>(&self, token: &TaskToken, message: T) {
        if !token.is_current() {
            return;
        }
        self.send(TaggedMessage::new(token.clone(), Box::new(message)));
    }

    /// Number of messages dropped because the queue hit its cap
    /// (`MAX_PENDING_MESSAGES`, a chatty-worker smoke alarm).
    #[must_use]
    pub fn dropped(&self) -> usize {
        self.shared
            .dropped
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Wakes the sleeping platform event loop without queuing a message.
    pub fn wake(&self) {
        if self.shared.closed.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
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

    /// Number of messages dropped at the cap so far (monotonic).
    #[must_use]
    pub(super) fn dropped(&self) -> usize {
        self.shared
            .dropped
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Installs the platform's event-loop waker (`EventLoopProxy::send_event`).
    pub(super) fn set_waker(&self, waker: WakeCallback) {
        if let Ok(mut slot) = self.shared.waker.lock() {
            if self.shared.closed.load(std::sync::atomic::Ordering::SeqCst) {
                return;
            }
            *slot = Some(Arc::clone(&waker));
        }
        // Install first so a concurrent send cannot miss both paths.
        let has_pending = self
            .shared
            .queue
            .lock()
            .is_ok_and(|queue| !queue.is_empty());
        // If a worker already queued messages before the window loop started,
        // wake immediately so nothing sits unread.
        if has_pending {
            waker();
        }
    }

    /// Drops every queued worker message without delivery.
    pub(super) fn clear(&self) {
        let _ = self.drain();
    }

    /// Closes the channel (shutdown, P2-08): the queue is emptied, the
    /// runner's waker is detached, and a sender holding its handle after
    /// shutdown neither queues (no retained growth) nor wakes the loop.
    pub(super) fn close(&self) {
        self.shared
            .closed
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = self.drain();
        if let Ok(mut slot) = self.shared.waker.lock() {
            *slot = None;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wakeup_queue_caps_pending_messages_and_counts_drops() {
        let queue = WakeupQueue::new();
        let sender = queue.sender();
        for _ in 0..(MAX_PENDING_MESSAGES + 5) {
            sender.send(1_u32);
        }
        assert_eq!(sender.dropped(), 5);
        assert_eq!(queue.drain().len(), MAX_PENDING_MESSAGES);
        assert_eq!(sender.dropped(), 5, "draining does not reset the counter");
    }
}

#[cfg(test)]
mod shutdown_tests;
