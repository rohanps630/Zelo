//! The Tasks screen's export panel: owns the `TaskSlot` whose drop
//! (panel unmount) cancels in-flight work. Split from `state.rs`
//! for the 550-line ratchet; behaviour unchanged.

use std::time::Duration;

use zelo::prelude::*;

const EXPORT_STEP_MS: u64 = 120;

/// Messages a background export sends its owner panel. Delivered only
/// while the panel's token is live (runtime-checked).
#[derive(Debug, Clone, PartialEq)]
pub enum TaskMsg {
    Progress(u8),
    Failed(String),
    Done,
}

/// Lifecycle of one export run, as the panel shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Idle,
    Running,
    Failed,
    Done,
    Cancelled,
}

/// The Tasks screen's export panel. Owns the `TaskSlot`: when the
/// screen unmounts the app drops the panel, the slot's generation
/// bumps, and every queued/in-flight result is dropped at delivery.
#[derive(Debug)]
pub struct TaskPanel {
    pub slot: TaskSlot,
    pub token: Option<TaskToken>,
    pub progress: u8,
    pub state: TaskState,
    pub error: Option<String>,
    /// Deterministic failure injection for journeys/windowed play.
    pub simulate_failure: bool,
}

impl TaskPanel {
    #[must_use]
    pub fn new() -> Self {
        Self {
            slot: TaskSlot::new(),
            token: None,
            progress: 0,
            state: TaskState::Idle,
            error: None,
            simulate_failure: false,
        }
    }

    /// One-line status the app mirrors outside the panel so it
    /// survives unmount (the panel itself does not).
    #[must_use]
    pub fn status_text(&self) -> String {
        match self.state {
            TaskState::Idle => "Idle".to_owned(),
            TaskState::Running => format!("Running {}%", self.progress),
            // H6: the status word only — the error detail renders
            // once, in red, under the actions (`task-error`), instead
            // of being duplicated into both lines.
            TaskState::Failed => "Failed".to_owned(),
            TaskState::Done => "Done".to_owned(),
            TaskState::Cancelled => format!("Cancelled at {}%", self.progress),
        }
    }

    pub(crate) fn schedule_next(&self, cx: &mut Cx<'_>, from_pct: u8) {
        let Some(token) = &self.token else {
            return;
        };
        let next = from_pct.saturating_add(20);
        let message = if self.simulate_failure && next >= 60 {
            TaskMsg::Failed("Export failed (simulated)".to_owned())
        } else if next >= 100 {
            TaskMsg::Done
        } else {
            TaskMsg::Progress(next)
        };
        cx.after_tagged(token, Duration::from_millis(EXPORT_STEP_MS), message);
    }

    pub(crate) fn start(&mut self, cx: &mut Cx<'_>) {
        let token = self.slot.begin();
        self.token = Some(token);
        self.progress = 0;
        self.error = None;
        self.state = TaskState::Running;
        self.schedule_next(cx, 0);
    }

    /// Explicit cancel: bumps the generation; queued tagged messages
    /// are dropped by the runtime at delivery.
    pub(crate) fn cancel(&mut self) {
        self.slot.cancel();
        if self.state == TaskState::Running {
            self.state = TaskState::Cancelled;
        }
    }
}

impl Default for TaskPanel {
    fn default() -> Self {
        Self::new()
    }
}
