use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn closed_sender_does_not_retain_messages_or_wake() {
    let queue = WakeupQueue::new();
    let sender = queue.sender();
    let wakes = Arc::new(AtomicUsize::new(0));
    let wake_count = Arc::clone(&wakes);
    queue.set_waker(Arc::new(move || {
        wake_count.fetch_add(1, Ordering::SeqCst);
    }));
    queue.close();
    let wakes_after_close = wakes.load(Ordering::SeqCst);
    for i in 0..MAX_PENDING_MESSAGES + 10 {
        sender.send(i);
    }
    sender.wake();
    assert!(
        queue.drain().is_empty(),
        "closed channel retains no late messages"
    );
    assert_eq!(
        wakes.load(Ordering::SeqCst),
        wakes_after_close,
        "closed sender never wakes the loop"
    );
}
#[test]
fn closed_queue_rejects_late_waker_registration() {
    let queue = WakeupQueue::new();
    queue.close();
    queue.set_waker(Arc::new(|| {}));
    assert!(queue.shared.waker.lock().is_ok_and(|slot| slot.is_none()));
}
