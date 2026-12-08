//! Zero-idle-CPU timer queue for deferred typed messages.
//!
//! Timers are relative durations, so a headless run can advance them in fixed
//! steps while a native window sleeps until the earliest deadline instead of
//! polling. A fired timer is delivered through `App::on_message`, the same
//! reducer a worker thread uses.

use std::time::Duration;

#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

use super::{App, AppEvent, Runtime, WorkerMessage};
use zelo_cpu::RenderBackend;

#[derive(Debug)]
struct Timer {
    /// Stable absolute deadline for `ControlFlow::WaitUntil`.
    deadline: Instant,
    /// Remaining time, advanced by real or virtual time steps.
    remaining: Duration,
    message: WorkerMessage,
}

/// Runtime-owned queue of timers scheduled through `Cx::after`.
#[derive(Debug)]
pub(crate) struct TimerQueue {
    timers: Vec<Timer>,
    /// Wall-clock anchor for [`TimerQueue::fire_due`], reset on every tick.
    last_wall: Instant,
}

impl TimerQueue {
    #[must_use]
    pub(super) fn new() -> Self {
        Self {
            timers: Vec::new(),
            last_wall: Instant::now(),
        }
    }

    /// Schedules `message` to be delivered after `delay`.
    pub(super) fn after(&mut self, delay: Duration, message: WorkerMessage) {
        let now = Instant::now();
        if self.timers.is_empty() {
            // A fresh batch measures wall time from its first deadline, not
            // from whenever the queue happened to be created.
            self.last_wall = now;
        }
        let deadline = now.checked_add(delay).unwrap_or(now);
        self.timers.push(Timer {
            deadline,
            remaining: delay,
            message,
        });
    }

    /// Earliest absolute deadline, used by the native loop to sleep until it.
    #[must_use]
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn next_deadline(&self) -> Option<Instant> {
        self.timers.iter().map(|timer| timer.deadline).min()
    }

    /// Time until the earliest deadline (zero once it has passed).
    #[must_use]
    pub(super) fn time_until_next(&self) -> Option<Duration> {
        let now = Instant::now();
        self.timers
            .iter()
            .map(|timer| {
                timer
                    .deadline
                    .checked_duration_since(now)
                    .unwrap_or(Duration::ZERO)
            })
            .min()
    }

    /// Advances every timer by `dt` and returns the messages that became due.
    pub(super) fn tick(&mut self, dt: Duration) -> Vec<WorkerMessage> {
        self.last_wall = Instant::now();
        let mut due = Vec::new();
        let mut waiting = Vec::with_capacity(self.timers.len());
        for timer in self.timers.drain(..) {
            let Timer {
                deadline,
                remaining,
                message,
            } = timer;
            let remaining = remaining.saturating_sub(dt);
            if remaining.is_zero() {
                due.push(message);
            } else {
                waiting.push(Timer {
                    deadline,
                    remaining,
                    message,
                });
            }
        }
        self.timers = waiting;
        due
    }

    /// Fires every timer whose wall-clock deadline has passed.
    ///
    /// The native loop calls this when `WaitUntil(deadline)` wakes it, so the
    /// elapsed real time since the last tick is what advances the queue.
    pub(super) fn fire_due(&mut self) -> Vec<WorkerMessage> {
        let elapsed = self.last_wall.elapsed();
        self.tick(elapsed)
    }
}

impl<A: App, R: RenderBackend> Runtime<A, R> {
    /// Advances scheduled timers by `dt` and delivers every message that fired.
    ///
    /// Headless runs use fixed increments so a delayed message is deterministic;
    /// the native loop calls this when a timer deadline wakes it.
    pub fn advance_timers(&mut self, dt: Duration) -> bool {
        let mut changed = false;
        for message in self.timers.tick(dt) {
            let update = self.with_cx(|app, cx| app.on_message(message, cx));
            changed |= self.apply(update);
        }
        changed
    }

    /// Delivers every timer whose wall-clock deadline has passed.
    pub(crate) fn fire_due_timers(&mut self) -> bool {
        let mut changed = false;
        for message in self.timers.fire_due() {
            let update = self.with_cx(|app, cx| app.on_message(message, cx));
            changed |= self.apply(update);
        }
        changed
    }

    /// Earliest timer deadline, so the platform can sleep instead of polling.
    ///
    /// On WASM there is no `std::time::Instant` to hand back; frontends there
    /// use [`Runtime::next_timer_in`] instead.
    #[must_use]
    #[cfg(not(target_arch = "wasm32"))]
    pub fn next_timer_deadline(&self) -> Option<Instant> {
        self.timers.next_deadline()
    }

    /// Public event entry for non-platform frontends (e.g. the web canvas):
    /// dispatches like `PlatformApp::on_event` and reports whether a redraw
    /// is now needed, without linking a windowing backend.
    pub fn handle_app_event(&mut self, event: AppEvent) -> bool {
        let update = self.dispatch(event);
        self.apply(update)
    }

    /// True while another frame is needed: pending animations, timers, or
    /// dirty nodes. Frontends sleep (or stop `requestAnimationFrame`) on false.
    #[must_use]
    pub fn wants_frame(&self) -> bool {
        self.needs_redraw
            || self.motion.is_active()
            || self.next_timer_in().is_some()
            || !self.arena.iter().all(|(_, node)| node.dirty.is_empty())
    }

    /// Time until the earliest timer fires, on any target.
    #[must_use]
    pub fn next_timer_in(&self) -> Option<Duration> {
        self.timers.time_until_next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timers_fire_only_after_their_delay_has_elapsed() {
        let mut queue = TimerQueue::new();
        queue.after(Duration::from_millis(10), Box::new(7_u32));
        queue.after(Duration::from_millis(30), Box::new(9_u32));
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
}
