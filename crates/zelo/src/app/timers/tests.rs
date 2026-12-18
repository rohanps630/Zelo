//! Timer-queue unit tests (pure-move extraction from `timers.rs` for
//! the LOC ratchet).

use super::*;

#[test]
fn timers_fire_only_after_their_delay_has_elapsed() {
    let mut queue = TimerQueue::new();
    assert!(
        queue
            .after(Duration::from_millis(10), Box::new(7_u32))
            .is_some()
    );
    assert!(
        queue
            .after(Duration::from_millis(30), Box::new(9_u32))
            .is_some()
    );
    assert!(queue.next_deadline().is_some());

    assert!(queue.tick(Duration::from_millis(9)).is_empty());
    let due = queue.tick(Duration::from_millis(1));
    assert_eq!(due.len(), 1, "the 10ms timer fired");
    assert_eq!(due[0].downcast_ref::<u32>().copied(), Some(7));
    assert!(queue.next_deadline().is_some(), "the 30ms timer is pending");

    let due = queue.tick(Duration::from_millis(20));
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].downcast_ref::<u32>().copied(), Some(9));
    assert!(queue.next_deadline().is_none());
}

#[test]
fn simultaneous_timers_fire_in_schedule_order() {
    let mut queue = TimerQueue::new();
    assert!(
        queue
            .after(Duration::from_millis(10), Box::new(1_u32))
            .is_some()
    );
    assert!(
        queue
            .after(Duration::from_millis(10), Box::new(2_u32))
            .is_some()
    );
    assert!(
        queue
            .after(Duration::from_millis(10), Box::new(3_u32))
            .is_some()
    );
    let due = queue.tick(Duration::from_millis(10));
    let fired: Vec<u32> = due
        .iter()
        .filter_map(|message| message.downcast_ref::<u32>().copied())
        .collect();
    assert_eq!(fired, [1, 2, 3]);

    // The single clock: virtual ticks move `time_until_next` immediately.
    assert!(
        queue
            .after(Duration::from_millis(50), Box::new(4_u32))
            .is_some()
    );
    assert_eq!(queue.time_until_next(), Some(Duration::from_millis(50)));
    assert!(queue.tick(Duration::from_millis(49)).is_empty());
    assert_eq!(queue.time_until_next(), Some(Duration::from_millis(1)));
}

#[test]
fn scheduling_is_capped() {
    let mut queue = TimerQueue::new();
    for index in 0..MAX_TIMERS + 32 {
        let scheduled = queue.after(Duration::from_secs(1), Box::new(0_u32));
        if index < MAX_TIMERS {
            assert!(scheduled.is_some(), "schedule {index} must fit");
        } else {
            assert!(scheduled.is_none(), "schedule {index} must drop at the cap");
        }
    }
    assert_eq!(queue.timers.len(), MAX_TIMERS);
    assert!(queue.take_overflow(), "the drop must be flagged (T23c)");
}

#[test]
fn fire_due_uses_elapsed_wall_time_since_the_last_tick() {
    let mut queue = TimerQueue::new();
    assert!(
        queue
            .after(Duration::from_millis(10), Box::new(7_u32))
            .is_some()
    );
    // Nothing is due immediately after scheduling.
    assert!(queue.fire_due().is_empty());
    // Rewind the wall anchor by 20ms: the 10ms timer must be due even
    // though no virtual tick advanced the queue.
    let Some(rewound) = Instant::now().checked_sub(Duration::from_millis(20)) else {
        return;
    };
    queue.wall_anchor = rewound;
    let due = queue.fire_due();
    assert_eq!(due.len(), 1, "wall-clock fire_due delivers elapsed timers");
    assert_eq!(due[0].downcast_ref::<u32>().copied(), Some(7));
}

#[test]
fn wall_deadline_accounts_for_frame_execution_time() {
    let mut queue = TimerQueue::new();
    assert!(
        queue
            .after(Duration::from_millis(100), Box::new(1_u32))
            .is_some()
    );
    // Simulate 40ms of frame execution after the last sync.
    queue.rewind_wall_clock_for_test(Duration::from_millis(40));
    let remaining = queue.time_until_next().unwrap_or(Duration::MAX);
    assert!(
        remaining <= Duration::from_millis(65),
        "elapsed frame work shortens the remaining timer wait: {remaining:?}"
    );
    assert!(
        remaining >= Duration::from_millis(40),
        "remaining time is not over-subtracted: {remaining:?}"
    );
}
