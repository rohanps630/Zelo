//! P1-06 / P2-03 / B02 timer-clock tests: one clock per run (wall for
//! real frontends, virtual for headless), a far-future deadline never
//! wakes immediately, and both clocks deliver through one path.

use std::time::Duration;

use super::timers::TimerQueue;
use super::{App, Cx, Runtime, TaskSlot, Update, WorkerMessage};
use zelo_core::Size;
use zelo_kit::El;

struct TickApp {
    received: usize,
}

impl App for TickApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        El::new()
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if message.downcast_ref::<u32>().is_some() {
            self.received += 1;
            return Update::Rebuild;
        }
        Update::None
    }
}

fn runtime() -> Runtime<TickApp> {
    Runtime::new(TickApp { received: 0 }, Size::new(100.0, 100.0))
}

#[test]
fn timer_scheduled_after_ten_seconds_idle_waits_full_delay() {
    // Wall clock: the idle gap is folded in once, at the schedule, so
    // the frame's wall sync never fires the fresh timer (R13: the
    // assertion is a bound, never exact against a real clock).
    let mut queue = TimerQueue::new();
    queue.rewind_wall_clock_for_test(Duration::from_secs(10));
    assert!(
        queue
            .after(Duration::from_millis(500), Box::new(1_u32))
            .is_some()
    );
    let left = queue.time_until_next();
    assert!(
        left.is_some_and(|d| d > Duration::from_millis(490) && d <= Duration::from_millis(500)),
        "the idle gap counts once, at the schedule: left={left:?}"
    );
    assert!(
        queue.fire_due().is_empty(),
        "the frame's wall sync never counts the same gap again"
    );

    // Virtual clock: the exact boundary, separate from real time.
    let mut exact = TimerQueue::new();
    assert!(exact.tick(Duration::ZERO).is_empty());
    assert!(
        exact
            .after(Duration::from_millis(500), Box::new(1_u32))
            .is_some()
    );
    assert!(exact.tick(Duration::from_millis(499)).is_empty());
    assert_eq!(exact.tick(Duration::from_millis(1)).len(), 1);
}

#[test]
fn idle_wall_sync_never_counts_preschedule_elapsed_twice() {
    let mut queue = TimerQueue::new();
    queue.rewind_wall_clock_for_test(Duration::from_secs(10));
    assert!(queue.fire_due().is_empty(), "nothing is scheduled yet");
    assert!(
        queue
            .after(Duration::from_millis(500), Box::new(1_u32))
            .is_some()
    );
    assert!(
        queue.fire_due().is_empty(),
        "the sync never fires a timer scheduled after it"
    );
}

#[test]
fn virtual_deadline_fires_at_exact_boundary() {
    let mut queue = TimerQueue::new();
    assert!(queue.tick(Duration::ZERO).is_empty());
    assert!(
        queue
            .after(Duration::from_millis(100), Box::new(1_u32))
            .is_some()
    );
    assert!(queue.tick(Duration::from_millis(99)).is_empty());
    assert_eq!(
        queue.tick(Duration::from_millis(1)).len(),
        1,
        "the deadline fires exactly at the step boundary, not before"
    );
}

#[test]
fn second_timer_does_not_advance_existing_timer_twice() {
    // R08: the virtual clock makes every deadline exact — the wall
    // clock would add the test's own execution time between calls.
    let mut queue = TimerQueue::new();
    assert!(queue.tick(Duration::ZERO).is_empty());
    assert!(
        queue
            .after(Duration::from_millis(100), Box::new(1_u32))
            .is_some()
    );
    assert!(queue.tick(Duration::from_millis(40)).is_empty());
    assert!(
        queue
            .after(Duration::from_millis(100), Box::new(2_u32))
            .is_some()
    );
    assert_eq!(
        queue.time_until_next(),
        Some(Duration::from_millis(60)),
        "the 40ms step moved the first timer once, not twice"
    );
    assert!(queue.tick(Duration::from_millis(59)).is_empty());
    assert_eq!(queue.tick(Duration::from_millis(1)).len(), 1);
}

#[test]
fn timer_deadlines_use_injected_clock_exactly() {
    let mut queue = TimerQueue::new();
    // Virtual mode: the queue clock moves only by explicit steps, so a
    // deadline is exact to the bit.
    assert!(queue.tick(Duration::ZERO).is_empty());
    assert!(
        queue
            .after(Duration::from_millis(100), Box::new(1_u32))
            .is_some()
    );
    assert_eq!(queue.time_until_next(), Some(Duration::from_millis(100)));
    assert!(queue.tick(Duration::from_millis(40)).is_empty());
    assert!(
        queue
            .after(Duration::from_millis(100), Box::new(2_u32))
            .is_some()
    );
    assert_eq!(queue.time_until_next(), Some(Duration::from_millis(60)));
    // Real elapsed time never moves the injected clock.
    queue.rewind_wall_clock_for_test(Duration::from_secs(10));
    assert_eq!(queue.time_until_next(), Some(Duration::from_millis(60)));
}

#[test]
fn wall_clock_scheduling_never_double_counts_elapsed_time() {
    let mut queue = TimerQueue::new();
    // An idle wall gap is folded in once, by the schedule's sync.
    queue.rewind_wall_clock_for_test(Duration::from_secs(10));
    assert!(
        queue
            .after(Duration::from_millis(500), Box::new(1_u32))
            .is_some()
    );
    let left = queue.time_until_next();
    assert!(
        left.is_some_and(|d| d > Duration::from_millis(490) && d <= Duration::from_millis(500)),
        "the idle gap must leave the full 500ms delay, got {left:?}"
    );
    // The frame's wall sync adds only the time since the schedule, so the
    // timer is not fired by the same gap counted twice.
    assert!(queue.fire_due().is_empty());
}

#[test]
fn web_input_between_timer_wakes_preserves_deadline() {
    // The web frame used to step the queue by the real gap since the
    // last frame, while the input's schedule had already synced that
    // same gap: a timer scheduled after an idle gap fired at once.
    let mut queue = TimerQueue::new();
    queue.rewind_wall_clock_for_test(Duration::from_secs(10));
    assert!(
        queue
            .after(Duration::from_millis(500), Box::new(1_u32))
            .is_some()
    );
    assert!(
        queue.fire_due().is_empty(),
        "the frame's wall advance never fires the just-scheduled timer"
    );
    assert!(
        queue
            .time_until_next()
            .is_some_and(|left| left <= Duration::from_millis(500)),
        "the deadline stays 500ms out"
    );
}

#[test]
fn virtual_timer_clock_ignores_real_elapsed_time() {
    let mut queue = TimerQueue::new();
    assert!(
        queue
            .after(Duration::from_millis(100), Box::new(1_u32))
            .is_some()
    );
    assert!(queue.tick(Duration::from_millis(50)).is_empty());
    // Real elapsed time never moves a virtual clock.
    queue.rewind_wall_clock_for_test(Duration::from_secs(30));
    assert!(
        queue
            .after(Duration::from_millis(100), Box::new(2_u32))
            .is_some()
    );
    assert_eq!(queue.time_until_next(), Some(Duration::from_millis(50)));
    assert!(queue.fire_due().is_empty());
    assert!(queue.tick(Duration::from_millis(49)).is_empty());
    assert_eq!(queue.tick(Duration::from_millis(1)).len(), 1);
}

#[test]
fn identical_virtual_deadlines_preserve_sequence() {
    // R08: equal deadlines need a clock that does not advance between
    // the schedules — the virtual clock makes them exactly equal.
    let mut queue = TimerQueue::new();
    assert!(queue.tick(Duration::ZERO).is_empty());
    for tag in 1..=3_u32 {
        assert!(
            queue
                .after(Duration::from_millis(10), Box::new(tag))
                .is_some()
        );
    }
    let due = queue.tick(Duration::from_millis(10));
    let order: Vec<u32> = due
        .iter()
        .filter_map(|message| message.downcast_ref::<u32>().copied())
        .collect();
    assert_eq!(order, vec![1, 2, 3], "equal deadlines keep insertion order");
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn duration_max_never_causes_immediate_wake() {
    let mut queue = TimerQueue::new();
    assert!(queue.after(Duration::MAX, Box::new(1_u32)).is_some());
    let before = std::time::Instant::now();
    let deadline = queue.next_deadline();
    assert!(
        deadline.is_some_and(|when| when > before + Duration::from_secs(60)),
        "an unrepresentable deadline sleeps to a far-future checkpoint: {deadline:?}"
    );
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn short_timer_preempts_far_future_checkpoint() {
    let mut queue = TimerQueue::new();
    assert!(queue.after(Duration::MAX, Box::new(1_u32)).is_some());
    let far = queue.next_deadline();
    assert!(
        queue
            .after(Duration::from_millis(10), Box::new(2_u32))
            .is_some()
    );
    let near = queue.next_deadline();
    assert!(
        near.is_some() && far.is_some() && near < far,
        "the short timer preempts the far-future checkpoint: near={near:?} far={far:?}"
    );
}

#[test]
fn wall_and_virtual_timer_delivery_have_identical_semantics() {
    let mut wall = runtime();
    wall.with_cx(|_app, cx| {
        let _ = cx.after(Duration::from_millis(50), 7_u32);
    });
    wall.rewind_timer_wall_clock(Duration::from_millis(50));
    assert!(
        wall.fire_due_timers(),
        "the wall clock delivers the due timer"
    );
    assert_eq!(wall.app().received, 1);

    let mut virt = runtime();
    virt.with_cx(|_app, cx| {
        let _ = cx.after(Duration::from_millis(50), 7_u32);
    });
    assert!(!virt.advance_timers(Duration::from_millis(49)));
    assert!(virt.advance_timers(Duration::from_millis(1)));
    assert_eq!(virt.app().received, 1);
}

#[test]
fn stale_tagged_results_are_filtered_on_both_paths() {
    for wall_clock in [false, true] {
        let mut rt = runtime();
        let slot = TaskSlot::new();
        let token = slot.begin();
        rt.with_cx(|_app, cx| {
            let _ = cx.after_tagged(&token, Duration::from_millis(50), 7_u32);
        });
        slot.cancel();
        if wall_clock {
            rt.rewind_timer_wall_clock(Duration::from_millis(50));
            let _ = rt.fire_due_timers();
        } else {
            let _ = rt.advance_timers(Duration::from_millis(50));
        }
        assert_eq!(
            rt.app().received,
            0,
            "a stale tagged result never reaches the app (wall={wall_clock})"
        );
    }
}
