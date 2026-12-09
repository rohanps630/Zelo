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
use zelo_core::FramePhase;
use zelo_cpu::RenderBackend;

/// Maximum pending timers; schedules beyond the cap are dropped rather than
/// growing the queue without bound from a rebuild loop.
const MAX_TIMERS: usize = 1024;

#[derive(Debug)]
struct Timer {
    /// Remaining time on the queue's single clock, advanced by real elapsed
    /// time (`fire_due`) or explicit virtual steps (`advance_timers`).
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
        if self.timers.len() >= MAX_TIMERS {
            return;
        }
        if self.timers.is_empty() {
            // A fresh batch measures wall time from its first schedule, not
            // from whenever the queue happened to be created.
            self.last_wall = Instant::now();
        }
        self.timers.push(Timer {
            remaining: delay,
            message,
        });
    }

    /// Earliest absolute deadline, used by the native loop to sleep until it.
    /// Derived from the single remaining-time clock: the wall anchor plus the
    /// smallest remaining duration.
    #[must_use]
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn next_deadline(&self) -> Option<Instant> {
        let remaining = self.time_until_next()?;
        Some(
            self.last_wall
                .checked_add(remaining)
                .unwrap_or(self.last_wall),
        )
    }

    /// Time until the earliest timer fires on the queue's single clock.
    #[must_use]
    pub(super) fn time_until_next(&self) -> Option<Duration> {
        self.timers.iter().map(|timer| timer.remaining).min()
    }

    /// Advances every timer by `dt` and returns the messages that became due,
    /// in schedule order. Partitions in place: no waiting-list allocation.
    pub(super) fn tick(&mut self, dt: Duration) -> Vec<WorkerMessage> {
        self.last_wall = Instant::now();
        self.timers
            .extract_if(.., |timer| {
                timer.remaining = timer.remaining.saturating_sub(dt);
                timer.remaining.is_zero()
            })
            .map(|timer| timer.message)
            .collect()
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
    /// Records a swallowed pipeline error so a failed frame never looks blank.
    pub(super) fn note<T, E: std::fmt::Display>(
        &mut self,
        what: &'static str,
        result: Result<T, E>,
    ) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(error) => {
                self.last_error = Some(format!("{what}: {error}"));
                None
            }
        }
    }

    /// Moves to `next`, recording a phase-lock violation instead of ignoring it.
    pub(super) fn enter_phase(&mut self, next: FramePhase) {
        let result = self.arena.transition_phase(next);
        debug_assert!(result.is_ok(), "frame phase lock violated: {result:?}");
        if let Err(error) = result {
            self.last_error = Some(format!("transition_phase: {error}"));
        }
    }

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
    ///
    /// Key events route through `handle_key` exactly like the native
    /// platform path — keymap chords, Tab traversal, activation, and
    /// range stepping all work; dispatching raw `KeyDown` to the app
    /// would skip every one of them (the web keyboard was dead).
    pub fn handle_app_event(&mut self, event: AppEvent) -> bool {
        match event {
            AppEvent::KeyDown { key } => self.handle_key(key, true),
            AppEvent::KeyUp { key } => self.handle_key(key, false),
            other => {
                let update = self.dispatch(other);
                self.apply(update)
            }
        }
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

    /// Enables or disables reduced motion for every retained spring track.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.motion.set_reduced_motion(reduced);
    }

    #[must_use]
    pub fn is_reduced_motion(&self) -> bool {
        self.motion.is_reduced_motion()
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

    #[test]
    fn simultaneous_timers_fire_in_schedule_order() {
        let mut queue = TimerQueue::new();
        queue.after(Duration::from_millis(10), Box::new(1_u32));
        queue.after(Duration::from_millis(10), Box::new(2_u32));
        queue.after(Duration::from_millis(10), Box::new(3_u32));
        let due = queue.tick(Duration::from_millis(10));
        let fired: Vec<u32> = due
            .iter()
            .filter_map(|message| message.downcast_ref::<u32>().copied())
            .collect();
        assert_eq!(fired, [1, 2, 3]);

        // The single clock: virtual ticks move `time_until_next` immediately.
        queue.after(Duration::from_millis(50), Box::new(4_u32));
        assert_eq!(queue.time_until_next(), Some(Duration::from_millis(50)));
        assert!(queue.tick(Duration::from_millis(49)).is_empty());
        assert_eq!(queue.time_until_next(), Some(Duration::from_millis(1)));
    }

    #[test]
    fn scheduling_is_capped() {
        let mut queue = TimerQueue::new();
        for _ in 0..MAX_TIMERS + 32 {
            queue.after(Duration::from_secs(1), Box::new(0_u32));
        }
        assert_eq!(queue.timers.len(), MAX_TIMERS);
    }

    #[test]
    fn fire_due_uses_elapsed_wall_time_since_the_last_tick() {
        let mut queue = TimerQueue::new();
        queue.after(Duration::from_millis(10), Box::new(7_u32));
        // Nothing is due immediately after scheduling.
        assert!(queue.fire_due().is_empty());
        // Rewind the wall anchor by 20ms: the 10ms timer must be due even
        // though no virtual tick advanced the queue.
        let Some(rewound) = Instant::now().checked_sub(Duration::from_millis(20)) else {
            return;
        };
        queue.last_wall = rewound;
        let due = queue.fire_due();
        assert_eq!(due.len(), 1, "wall-clock fire_due delivers elapsed timers");
        assert_eq!(due[0].downcast_ref::<u32>().copied(), Some(7));
    }
}
