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

use super::{App, AppEvent, ErrorCode, Runtime, WorkerMessage};
use zelo_core::{Diagnostic, FramePhase, NodeId};
use zelo_cpu::RenderBackend;

/// Maximum pending timers; schedules beyond the cap are dropped rather than
/// growing the queue without bound from a rebuild loop.
const MAX_TIMERS: usize = 1024;

/// Longest single wall-clock wait the native loop sleeps for one timer:
/// a deadline further away (or one `Instant` cannot represent) is
/// re-checked at this checkpoint instead of waking immediately (P2-03).
#[cfg(not(target_arch = "wasm32"))]
const MAX_WALL_WAIT: Duration = Duration::from_secs(3600);

/// Which clock moves the timer queue (P1-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ClockMode {
    /// The queue follows the wall clock: `after` syncs elapsed time,
    /// `fire_due` advances from the runner's deadline wake. Native and
    /// web frontends use this.
    #[default]
    Wall,
    /// The queue moves only by explicit `tick(dt)` steps: real elapsed
    /// time never moves it (headless runs and tests).
    Virtual,
}

/// Handle for one scheduled timer, returned by `Cx::after`.
///
/// `TimerId(0)` is inert: scheduling past the queue cap returns it and
/// cancelling it always reports `false`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TimerId(u64);

impl TimerId {
    /// The inert id returned when a schedule was dropped at the cap.
    pub const INERT: Self = Self(0);
}

#[derive(Debug)]
struct Timer {
    id: u64,
    /// Absolute deadline on the queue's single clock (T23a).
    deadline: Duration,
    /// Insertion sequence: tie-breaker for equal deadlines (T23b).
    seq: u64,
    message: WorkerMessage,
}

/// Runtime-owned queue of timers scheduled through `Cx::after`.
///
/// One clock: `now` (a `Duration` accumulated from wall time by `sync`
/// and from explicit virtual steps by `tick`). Every deadline is
/// absolute on that clock, computed only after syncing — a timer
/// scheduled while others are pending can never fire early.
#[derive(Debug)]
pub(crate) struct TimerQueue {
    timers: Vec<Timer>,
    now: Duration,
    /// Wall instant at which `now` was last synced.
    wall_anchor: Instant,
    next_id: u64,
    next_seq: u64,
    /// Set when a schedule was dropped at the cap (reported once).
    overflowed: bool,
    /// Terminal: after runtime shutdown every schedule is inert.
    closed: bool,
    /// Which clock moves the queue: the two advances never mix (P1-06).
    mode: ClockMode,
}

impl TimerQueue {
    #[must_use]
    pub(super) fn new() -> Self {
        Self {
            timers: Vec::new(),
            now: Duration::ZERO,
            wall_anchor: Instant::now(),
            next_id: 1,
            next_seq: 0,
            overflowed: false,
            closed: false,
            mode: ClockMode::Wall,
        }
    }

    /// Terminal shutdown: pending timers are dropped and later schedules
    /// go inert. Idempotent.
    pub(super) fn shutdown(&mut self) {
        self.closed = true;
        self.timers.clear();
    }

    /// Folds real elapsed wall time into the queue clock. A virtual
    /// clock ignores real time entirely (P1-06).
    fn sync(&mut self) {
        if self.mode != ClockMode::Wall {
            return;
        }
        let elapsed = self.wall_anchor.elapsed();
        self.now = self.now.saturating_add(elapsed);
        self.wall_anchor = Instant::now();
    }

    /// Schedules `message` to be delivered after `delay`.
    /// Returns `None` (and flags the drop) at the cap.
    pub(super) fn after(&mut self, delay: Duration, message: WorkerMessage) -> Option<TimerId> {
        if self.closed {
            return None;
        }
        self.sync();
        if self.timers.len() >= MAX_TIMERS {
            self.overflowed = true;
            return None;
        }
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let seq = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1);
        self.timers.push(Timer {
            id,
            deadline: self.now.saturating_add(delay),
            seq,
            message,
        });
        Some(TimerId(id))
    }

    /// Cancels a pending timer. Returns `false` for unknown, inert,
    /// already-fired, or already-cancelled ids.
    pub(super) fn cancel(&mut self, id: TimerId) -> bool {
        if id.0 == 0 {
            return false;
        }
        let before = self.timers.len();
        self.timers.retain(|timer| timer.id != id.0);
        self.timers.len() != before
    }

    /// Takes (and clears) the dropped-schedule flag.
    pub(super) fn take_overflow(&mut self) -> bool {
        std::mem::take(&mut self.overflowed)
    }

    /// Earliest absolute deadline, used by the native loop to sleep until it.
    ///
    /// A delay beyond [`MAX_WALL_WAIT`] (or one `Instant` cannot
    /// represent) is capped at the far-future checkpoint from now, never
    /// an already-due instant: falling back to `wall_anchor` woke the
    /// loop immediately and spun (P2-03). A short timer still preempts
    /// the checkpoint, because the earliest deadline wins.
    #[must_use]
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn next_deadline(&self) -> Option<Instant> {
        let deadline = self.timers.iter().map(|timer| timer.deadline).min()?;
        let remaining = deadline.saturating_sub(self.now).min(MAX_WALL_WAIT);
        if let Some(when) = self.wall_anchor.checked_add(remaining) {
            return Some(when);
        }
        // The platform clock saturates before the duration does: sleep
        // to the checkpoint measured from now instead of waking at once.
        Instant::now()
            .checked_add(MAX_WALL_WAIT)
            .or_else(|| Instant::now().checked_add(Duration::from_secs(1)))
    }

    /// Time until the earliest timer fires on the queue's single clock.
    ///
    /// F16: on the wall clock the time already elapsed since the last
    /// sync (e.g. frame execution cost) counts against the remaining
    /// delay, so the next wake is not scheduled late by that amount.
    #[must_use]
    pub(super) fn time_until_next(&self) -> Option<Duration> {
        let deadline = self.timers.iter().map(|timer| timer.deadline).min()?;
        let elapsed = if self.mode == ClockMode::Wall {
            self.wall_anchor.elapsed()
        } else {
            Duration::ZERO
        };
        let now = self.now.saturating_add(elapsed);
        Some(deadline.saturating_sub(now))
    }

    /// Extracts due timers in `(deadline, insertion)` order (T23b).
    fn take_due(&mut self) -> Vec<WorkerMessage> {
        let now = self.now;
        let mut due: Vec<Timer> = self
            .timers
            .extract_if(.., |timer| timer.deadline <= now)
            .collect();
        due.sort_by_key(|timer| (timer.deadline, timer.seq));
        due.into_iter().map(|timer| timer.message).collect()
    }

    /// Advances the clock by `dt` and returns the messages that became
    /// due. Calling this puts the queue on the virtual clock for good
    /// (P1-06): `after` and `fire_due` then never fold in real elapsed
    /// time, so a step and a wall sync cannot count the same interval
    /// twice.
    pub(super) fn tick(&mut self, dt: Duration) -> Vec<WorkerMessage> {
        self.mode = ClockMode::Virtual;
        self.now = self.now.saturating_add(dt);
        self.wall_anchor = Instant::now();
        self.take_due()
    }

    /// Test seam (P1-06): rewinds the wall anchor by `elapsed`, so a
    /// test can simulate idle wall time without sleeping.
    #[cfg(test)]
    pub(super) fn rewind_wall_clock_for_test(&mut self, elapsed: Duration) {
        if let Some(rewound) = self.wall_anchor.checked_sub(elapsed) {
            self.wall_anchor = rewound;
        }
    }

    /// Fires every timer whose wall-clock deadline has passed.
    ///
    /// The native loop calls this when `WaitUntil(deadline)` wakes it, so the
    /// elapsed real time since the last sync is what advances the queue.
    pub(super) fn fire_due(&mut self) -> Vec<WorkerMessage> {
        self.sync();
        self.take_due()
    }
}

impl<A: App, R: RenderBackend> Runtime<A, R> {
    /// Records a swallowed pipeline error so a failed frame never looks blank.
    ///
    /// The message lands in the frame's diagnostics list (D14) and thus becomes
    /// `last_error`; other entries from the same frame survive.
    pub(super) fn note<T, E: std::fmt::Display>(
        &mut self,
        what: &'static str,
        result: Result<T, E>,
    ) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(error) => {
                self.note_diagnostic(format!("{what}: {error}"));
                None
            }
        }
    }

    /// Records `message` unless an entry for the same condition (`marker`) is
    /// already in this frame's diagnostics, so a recurring condition reports
    /// one stable entry.
    pub(super) fn note_once(&mut self, marker: &str, message: String) {
        let already = self
            .diagnostics
            .iter()
            .any(|seen| seen.message.contains(marker));
        if !already {
            self.note_diagnostic(message);
        }
    }

    /// Like [`note_once`](Runtime::note_once), but attaches the offending
    /// node's key, role, label and construction site (debug builds) to the
    /// diagnostic, so agents can jump straight to the `view()` line.
    pub(super) fn note_once_at(&mut self, marker: &str, message: String, node: Option<NodeId>) {
        // A plain entry for this marker may already exist this frame (e.g.
        // a sticky re-assertion recorded without a node): upgrade it with
        // the node/site instead of deduping the richer report away.
        if let Some(existing) = self
            .diagnostics
            .iter_mut()
            .find(|seen| seen.message.contains(marker))
        {
            if existing.node.is_none()
                && let Some(node_id) = node
                && let Some(found) = self.arena.get(node_id)
            {
                existing.node = Some(node_id);
                if existing.node_key.is_none() {
                    existing.node_key = found.key;
                }
                if existing.node_role.is_none() {
                    existing.node_role = Some(found.role);
                }
                if existing.node_label.is_none() {
                    existing.node_label = found.label.clone();
                }
                if existing.at.is_none() {
                    existing.at = found.source();
                }
            }
            return;
        }
        let mapped = ErrorCode::from_runtime_message(&message);
        let code = mapped.map_or(ErrorCode::RuntimeNotice.code(), ErrorCode::code);
        let mut diagnostic = Diagnostic::new(code, message.clone());
        if let Some(fix) = mapped {
            diagnostic = diagnostic.with_fix(fix.message());
        }
        if let Some(node_id) = node
            && let Some(found) = self.arena.get(node_id)
        {
            diagnostic = diagnostic.with_node(node_id);
            if let Some(key) = found.key {
                diagnostic = diagnostic.with_node_key(key);
            }
            diagnostic = diagnostic.with_node_role(found.role);
            if let Some(label) = &found.label {
                diagnostic = diagnostic.with_node_label(label.clone());
            }
            diagnostic = diagnostic.with_at(found.source());
        }
        self.push_diagnostic(diagnostic);
        self.last_error = Some(message);
    }

    /// Moves to `next`, recording a phase-lock violation instead of ignoring it.
    pub(super) fn enter_phase(&mut self, next: FramePhase) {
        let result = self.arena.transition_phase(next);
        debug_assert!(result.is_ok(), "frame phase lock violated: {result:?}");
        if let Err(error) = result {
            self.note_diagnostic(format!("transition_phase: {error}"));
        }
    }

    /// Reports a dropped schedule at the queue cap, once (T23c).
    pub(super) fn note_timer_overflow(&mut self) {
        if self.timers.take_overflow() {
            self.note_once(
                "timer queue full",
                "timer queue full: scheduled message dropped".to_owned(),
            );
        }
    }

    /// Advances scheduled timers by `dt` (the virtual clock) and delivers
    /// every message that fired.
    ///
    /// Headless runs and tests use fixed increments so a delayed message
    /// is deterministic. This is the virtual-clock path (P1-06): after it
    /// is used the queue ignores real elapsed time entirely — a frontend
    /// driven by real time calls [`Runtime::fire_due_timers`] instead.
    pub fn advance_timers(&mut self, dt: Duration) -> bool {
        if self.shut_down {
            self.timers.shutdown();
            return false;
        }
        let messages = self.timers.tick(dt);
        let changed = self.deliver_timer_messages(messages);
        self.note_timer_overflow();
        changed
    }

    /// Advances the timer queue from the wall clock and delivers every
    /// timer whose deadline has passed (P1-06).
    ///
    /// Frontends that drive frames off real time (native and web) call
    /// this once per frame: it syncs real elapsed time exactly once, so
    /// a schedule (`Cx::after`) that already synced an idle gap never
    /// has that gap counted again by the frame step.
    pub fn fire_due_timers(&mut self) -> bool {
        if self.shut_down {
            self.timers.shutdown();
            return false;
        }
        let messages = self.timers.fire_due();
        let changed = self.deliver_timer_messages(messages);
        self.note_timer_overflow();
        changed
    }

    /// The one timer-delivery path (B02): stale tagged results are
    /// dropped, the caret blink timer toggles without reaching the app
    /// reducer, and every other message runs `App::on_message`. Both
    /// clocks deliver through this, so the two paths cannot drift.
    fn deliver_timer_messages(&mut self, messages: Vec<WorkerMessage>) -> bool {
        let mut changed = false;
        for message in messages {
            // Stale tagged results (cancelled/superseded/dropped owners)
            // are dropped here, before the app can observe them.
            let Some(message) = super::tasks::untag(message) else {
                continue;
            };
            let message = match self.take_caret_blink(message) {
                Err(()) => {
                    changed = true;
                    continue;
                }
                Ok(message) => message,
            };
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
        let handled = match event {
            AppEvent::KeyDown { key } => self.handle_key(key, true),
            AppEvent::KeyRepeat { key } => self.handle_key_repeat(key),
            AppEvent::KeyUp { key } => self.handle_key(key, false),
            // Phase 8/G2: the direct-event path (web/harness) must track
            // the cursor like the platform path does.
            AppEvent::PointerMoved(position) => {
                self.update_cursor(position);
                let update = self.dispatch(AppEvent::PointerMoved(position));
                self.apply(update)
            }
            AppEvent::PointerLeft => {
                self.cursor_icon = Default::default();
                let update = self.dispatch(AppEvent::PointerLeft);
                self.apply(update)
            }
            other => {
                let update = self.dispatch(other);
                self.apply(update)
            }
        };
        self.note_timer_overflow();
        handled
    }

    /// True when a paint frame is needed with timers excluded: a redraw
    /// is pending, an animation is active, or nodes are dirty.
    ///
    /// Frontends that drive frames with `requestAnimationFrame` (the web
    /// backend) schedule rAF from this alone and arm a single timeout
    /// for [`Runtime::next_timer_in`] when only timers are pending, so a
    /// long timer never spins rAF at display rate. Native unchanged:
    /// `wants_animation` is exactly this check.
    #[must_use]
    pub fn wants_paint_frame(&self) -> bool {
        self.needs_redraw
            || self.motion.is_active()
            || self.transitions.is_active()
            || self.has_dirty_nodes()
    }

    /// True while another frame is needed: pending animations, timers, or
    /// dirty nodes. Frontends sleep (or stop `requestAnimationFrame`) on false.
    #[must_use]
    pub fn wants_frame(&self) -> bool {
        self.needs_redraw
            || self.motion.is_active()
            || self.transitions.is_active()
            || self.next_timer_in().is_some()
            || self.has_dirty_nodes()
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

    /// Test seam (P1-06): rewinds the timer queue's wall anchor by
    /// `elapsed`, simulating idle wall time without sleeping.
    #[cfg(test)]
    pub(crate) fn rewind_timer_wall_clock(&mut self, elapsed: Duration) {
        self.timers.rewind_wall_clock_for_test(elapsed);
    }
}

#[cfg(test)]
mod tests;
