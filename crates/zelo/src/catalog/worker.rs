//! The worker-wakeup demo: a real background thread that pushes typed messages
//! through `WakeupSender` and wakes the sleeping window loop.
//!
//! Nothing here polls. The thread reports progress, the sender queues a
//! [`CatalogJob`] and calls the platform waker (`EventLoopProxy::send_event` on
//! `winit`), and the runtime drains the queue in its input phase, so an idle
//! catalog costs zero wakeups.

use std::time::Duration;

use crate::app::WakeupSender;

/// One message a catalog worker sends to [`Catalog::on_message`].
///
/// [`Catalog::on_message`]: super::Catalog
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogJob {
    /// One completed step of a running job.
    Progress {
        /// Steps finished so far.
        done: u32,
        /// Steps the job will run in total.
        total: u32,
    },
    /// The job ran to completion.
    Finished {
        /// Steps the job ran.
        items: u32,
    },
}

/// Steps a spawned demo worker reports before it finishes.
pub(super) const STEPS: u32 = 5;
/// Simulated work per step, so the demo thread is genuinely asynchronous.
const STEP_DELAY: Duration = Duration::from_millis(12);

/// Spawns the demo worker and detaches it.
pub(super) fn spawn(sender: WakeupSender) {
    let handle = std::thread::spawn(move || {
        for step in 1..=STEPS {
            std::thread::sleep(STEP_DELAY);
            sender.send(CatalogJob::Progress {
                done: step,
                total: STEPS,
            });
        }
        sender.send(CatalogJob::Finished { items: STEPS });
    });
    // The catalog has nothing to join: the thread only holds a clone of the
    // sender and ends on its own once it has reported every step.
    drop(handle);
}

/// Progress the catalog tracks for its worker page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct WorkerDemo {
    pub running: bool,
    pub done: u32,
    pub total: u32,
    pub finished: bool,
}

impl WorkerDemo {
    /// Starts a job, ignoring the press while one is already in flight.
    pub(super) fn start(&mut self, sender: WakeupSender) -> bool {
        if !self.begin() {
            return false;
        }
        spawn(sender);
        true
    }

    /// Arms the demo state without spawning anything (the timer-driven
    /// path used where threads are unavailable, e.g. wasm).
    pub(super) fn begin(&mut self) -> bool {
        if self.running {
            return false;
        }
        self.running = true;
        self.finished = false;
        self.done = 0;
        self.total = STEPS;
        true
    }

    /// Folds one worker message in, returning `true` when anything changed.
    pub(super) fn apply(&mut self, job: CatalogJob) -> bool {
        match job {
            CatalogJob::Progress { done, total } => {
                if self.running && done == self.done && total == self.total {
                    return false;
                }
                self.running = true;
                self.finished = false;
                self.done = done;
                self.total = total;
                true
            }
            CatalogJob::Finished { items } => {
                self.running = false;
                self.finished = true;
                self.done = items;
                self.total = items;
                true
            }
        }
    }

    /// Value the progress bar paints, in `0.0..=1.0`.
    pub(super) fn fraction(&self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        (self.done as f32 / self.total as f32).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_and_completion_move_the_demo_state() {
        let mut demo = WorkerDemo::default();
        assert!((demo.fraction() - 0.0).abs() < f32::EPSILON);
        assert!(demo.apply(CatalogJob::Progress { done: 2, total: 5 }));
        assert!(demo.running && !demo.finished);
        assert!((demo.fraction() - 0.4).abs() < 0.001);
        assert!(demo.apply(CatalogJob::Finished { items: 5 }));
        assert!(!demo.running && demo.finished);
        assert!((demo.fraction() - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn the_timer_path_finishes_without_spawning() {
        // The wasm path: `begin()` arms the state, then the same
        // `CatalogJob` steps a timer would deliver drive it to finished.
        let mut demo = WorkerDemo::default();
        assert!(demo.begin());
        assert!(!demo.begin(), "a second start while running is ignored");
        for step in 1..=STEPS {
            assert!(demo.apply(CatalogJob::Progress {
                done: step,
                total: STEPS
            }));
        }
        assert!(demo.apply(CatalogJob::Finished { items: STEPS }));
        assert!(demo.finished && !demo.running);
        assert!((demo.fraction() - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn a_repeated_step_is_not_a_change_and_the_fraction_is_bounded() {
        let mut demo = WorkerDemo::default();
        assert!(demo.apply(CatalogJob::Progress { done: 3, total: 5 }));
        assert!(
            !demo.apply(CatalogJob::Progress { done: 3, total: 5 }),
            "a duplicate step dirties nothing"
        );
        assert!(demo.apply(CatalogJob::Progress { done: 9, total: 5 }));
        assert!(
            (demo.fraction() - 1.0).abs() < f32::EPSILON,
            "clamped to 1.0"
        );
    }
}
