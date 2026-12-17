//! Explicit task ownership: owner slots, generation tokens, and the
//! runtime-side stale-result drop (Phase 7a, `docs/APP_LIFECYCLE.md`).
//!
//! The model is deliberately small — there is no task runtime, no
//! scheduler, and no priority queue:
//!
//! - an app owns one [`TaskSlot`] per background-work owner (a screen, a
//!   panel, a search box) and calls [`TaskSlot::begin`] to start work,
//!   receiving a [`TaskToken`];
//! - work reports back through [`Cx::after_tagged`](super::Cx::after_tagged)
//!   (timers) or [`WakeupSender::send_tagged`](super::WakeupSender::send_tagged)
//!   (worker threads), carrying the token clone;
//! - cancelling is bumping the slot's generation: [`TaskSlot::cancel`],
//!   [`TaskSlot::begin`] again (supersede), or simply dropping the slot
//!   (owner unmount). The runtime checks the token at delivery time and
//!   drops stale results before [`App::on_message`](super::App::on_message)
//!   ever sees them, so a late result cannot mutate a dead owner.
//! - [`Runtime::shutdown`](super::Runtime::shutdown) is terminal: pending
//!   timers and queued worker messages are dropped and later deliveries
//!   are refused.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use zelo_cpu::RenderBackend;

use super::{App, Cx, ErrorCode, Runtime, WorkerMessage};

/// Owner-side handle for one logical background task (e.g. one screen's
/// export, one search box's query).
///
/// The slot is the *only* strong owner of the generation counter:
/// [`TaskToken`] clones given to timers and workers are weak references
/// that go stale the moment the slot is cancelled, superseded by a new
/// [`begin`](TaskSlot::begin), or dropped. Dropping the slot cancels, so
/// `panel = None` in a navigation reducer is a complete unmount story —
/// no separate teardown call to forget.
///
/// `TaskSlot` is intentionally not `Clone`: two owners sharing one slot
/// would make "drop cancels" ambiguous. Clone the *token*, not the slot.
#[derive(Debug)]
pub struct TaskSlot {
    generation: Arc<AtomicU64>,
}

impl TaskSlot {
    /// A fresh slot with no live task (generation 0; no token is current).
    #[must_use]
    pub fn new() -> Self {
        Self {
            generation: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Starts (or restarts) the owned task and returns its token.
    ///
    /// Beginning again supersedes the previous task: its token stops
    /// being current, so any of its queued or in-flight results are
    /// dropped at delivery.
    pub fn begin(&self) -> TaskToken {
        TaskToken {
            generation: Arc::clone(&self.generation),
            value: self.next_generation(),
        }
    }

    /// Cancels the current task, if any. Double-cancel is safe: it bumps
    /// the generation again, which keeps every outstanding token stale
    /// and never touches a future [`begin`](TaskSlot::begin).
    pub fn cancel(&self) {
        let _ = self.next_generation();
    }

    /// Drives `future` to completion and delivers its output to
    /// `App::on_message` tagged with the returned token (ADR 0009).
    ///
    /// Desktop: one worker thread per spawn with a minimal std-only
    /// `block_on`. wasm32: `spawn_local`. Delivery goes through the
    /// ordinary tagged path, so cancelling, superseding, dropping the
    /// slot, or shutting down drops a late result exactly like worker
    /// messages. A panic while polling on desktop is caught and
    /// delivered as [`SpawnPanic`] (the worker thread survives; the
    /// default panic hook still prints). Returns `ZELO-023` when no
    /// worker could be started.
    pub fn spawn<F, T>(&self, cx: &Cx<'_>, future: F) -> Result<TaskToken, ErrorCode>
    where
        F: std::future::Future<Output = T> + Send + 'static,
        T: Send + 'static,
    {
        let token = self.begin();
        let sender = cx.wakeup_sender();
        #[cfg(not(target_arch = "wasm32"))]
        {
            let tagged = token.clone();
            let started = std::thread::Builder::new()
                .name("zelo-spawn".to_owned())
                .spawn(move || {
                    let outcome =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| block_on(future)));
                    match outcome {
                        Ok(output) => sender.send_tagged(&tagged, output),
                        Err(_) => sender.send_tagged(&tagged, SpawnPanic),
                    }
                });
            if started.is_err() {
                self.cancel();
                return Err(ErrorCode::SpawnFailed);
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let tagged = token.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let output = future.await;
                sender.send_tagged(&tagged, output);
            });
        }
        Ok(token)
    }

    /// True when `token` was issued by this slot and is still the live one.
    #[must_use]
    pub fn is_current(&self, token: &TaskToken) -> bool {
        Arc::ptr_eq(&self.generation, &token.generation) && token.is_current()
    }

    /// Current generation counter. Diagnostics only; compare tokens
    /// with [`is_current`](TaskSlot::is_current), never raw numbers.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    fn next_generation(&self) -> u64 {
        loop {
            let current = self.generation.load(Ordering::SeqCst);
            // Generation 0 means "no task"; never issue it as a token.
            let next = if current == u64::MAX { 1 } else { current + 1 };
            if self
                .generation
                .compare_exchange(current, next, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                return next;
            }
        }
    }
}

/// Delivered (instead of a value) when a spawned future panics while
/// being polled on desktop (ADR 0009). Downcast it in `App::on_message`
/// to observe the failure; the runtime itself is unaffected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpawnPanic;

/// Minimal std-only `block_on`: park until the waker unparks us (ADR 0009).
#[cfg(not(target_arch = "wasm32"))]
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    use std::task::{Context, Poll};
    struct ThreadWaker(std::thread::Thread);
    impl std::task::Wake for ThreadWaker {
        fn wake(self: std::sync::Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = std::task::Waker::from(std::sync::Arc::new(ThreadWaker(std::thread::current())));
    let mut context = Context::from_waker(&waker);
    let mut future = Box::pin(future);
    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(output) => return output,
            Poll::Pending => std::thread::park(),
        }
    }
}

impl Default for TaskSlot {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for TaskSlot {
    /// Dropping the owner cancels its task: outstanding tokens go stale
    /// and their queued results are dropped at delivery.
    fn drop(&mut self) {
        let _ = self.next_generation();
    }
}

/// Handle carried by one task's timers and worker messages.
///
/// Clone it into every message the task may send. The token is cheap
/// (`Arc` + `u64`), `Send + Sync`, and safe to poll from a worker thread
/// for cooperative cancellation ([`is_current`](TaskToken::is_current)) —
/// but the guarantee does not depend on the worker checking: the runtime
/// re-checks at delivery time.
#[derive(Clone)]
pub struct TaskToken {
    generation: Arc<AtomicU64>,
    value: u64,
}

impl TaskToken {
    /// True while this token is still its slot's live generation.
    #[must_use]
    pub fn is_current(&self) -> bool {
        self.value != 0 && self.generation.load(Ordering::SeqCst) == self.value
    }

    /// The generation this token was issued at. Diagnostics only.
    #[must_use]
    pub const fn generation(&self) -> u64 {
        self.value
    }
}

impl std::fmt::Debug for TaskToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TaskToken")
            .field("generation", &self.value)
            .field("current", &self.is_current())
            .finish()
    }
}

impl PartialEq for TaskToken {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value && Arc::ptr_eq(&self.generation, &other.generation)
    }
}

impl Eq for TaskToken {}

impl std::hash::Hash for TaskToken {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.value.hash(state);
        (Arc::as_ptr(&self.generation) as usize).hash(state);
    }
}

/// Delivery envelope: a token plus the app's original message.
///
/// Private on purpose — apps send and receive their own message types;
/// the runtime unwraps the envelope (or drops it) before
/// `App::on_message`, so the app never sees this type.
pub(crate) struct TaggedMessage {
    token: TaskToken,
    inner: WorkerMessage,
}

impl TaggedMessage {
    pub(crate) fn new(token: TaskToken, inner: WorkerMessage) -> Self {
        Self { token, inner }
    }
}

/// Unwraps a delivery for `App::on_message`: `None` drops stale tagged
/// results; untagged messages pass through untouched.
pub(crate) fn untag(message: WorkerMessage) -> Option<WorkerMessage> {
    match message.downcast::<TaggedMessage>() {
        Ok(tagged) => tagged.token.is_current().then_some(tagged.inner),
        Err(original) => Some(original),
    }
}

impl<A: App, R: RenderBackend> Runtime<A, R> {
    /// Terminates background delivery: pending timers and queued worker
    /// messages are dropped, later timer/wakeup deliveries are refused,
    /// and scheduling through `Cx::after`/`Cx::after_tagged` goes inert.
    ///
    /// Idempotent. The platform runner calls this after dispatching
    /// `AppEvent::Shutdown`, so results queued before the final event
    /// cannot reach the app afterwards either. Input events are not
    /// gated by this flag — shutdown means "no more background results",
    /// and on a real platform nothing dispatches input afterwards.
    pub fn shutdown(&mut self) {
        if self.shut_down {
            return;
        }
        self.shut_down = true;
        self.timers.shutdown();
        // Close (not merely drain) the worker channel (P2-08): the queue
        // is released and the waker detached, so a late sender cannot
        // regrow the queue or wake the loop.
        self.wakeups.close();
    }

    /// True after [`shutdown`](Runtime::shutdown) (directly or via the
    /// platform `Shutdown` event).
    #[must_use]
    pub fn is_shutdown(&self) -> bool {
        self.shut_down
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn begin_supersedes_and_cancel_stales_the_issued_token() {
        let slot = TaskSlot::new();
        let first = slot.begin();
        assert!(first.is_current());
        assert!(slot.is_current(&first));

        slot.cancel();
        assert!(!first.is_current(), "cancel stales the live token");
        assert!(!slot.is_current(&first));
        slot.cancel();
        assert!(!first.is_current(), "double cancel keeps it stale");

        let second = slot.begin();
        assert!(
            second.is_current(),
            "begin after cancel issues a live token"
        );
        assert!(!first.is_current(), "the superseded token stays stale");
        assert_ne!(first, second);
    }

    #[test]
    fn dropping_the_slot_cancels_outstanding_tokens() {
        let token = {
            let slot = TaskSlot::new();
            let token = slot.begin();
            assert!(token.is_current());
            token
        };
        assert!(
            !token.is_current(),
            "owner drop must stale the token (cancel-on-unmount)"
        );
    }

    #[test]
    fn tokens_from_different_slots_are_never_current_for_each_other() {
        let one = TaskSlot::new();
        let two = TaskSlot::new();
        let token_one = one.begin();
        let token_two = two.begin();
        assert_eq!(token_one.generation(), token_two.generation());
        assert!(!one.is_current(&token_two));
        assert!(!two.is_current(&token_one));
        assert_ne!(token_one, token_two);
    }

    #[test]
    fn untag_passes_untagged_and_live_tagged_but_drops_stale() {
        let slot = TaskSlot::new();
        let token = slot.begin();
        let live = untag(Box::new(TaggedMessage::new(
            token.clone(),
            Box::new("progress"),
        )));
        assert_eq!(
            live.and_then(|m| m.downcast::<&'static str>().ok().map(|b| *b)),
            Some("progress")
        );

        slot.cancel();
        let stale = untag(Box::new(TaggedMessage::new(token, Box::new("late"))));
        assert!(stale.is_none(), "a stale tagged result must be dropped");

        let plain = untag(Box::new(7_u32));
        assert_eq!(
            plain.and_then(|m| m.downcast::<u32>().ok()),
            Some(Box::new(7_u32))
        );
    }
}
