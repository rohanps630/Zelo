//! Frame recovery bookkeeping (F04, F05, F06, F07): bounded render retries,
//! committed-frame visibility for accessibility/IME mirrors, and terminal
//! startup failure when the initial layout never succeeds.

use super::{MAX_LAYOUT_RETRIES, Runtime};
use crate::app::App;
use zelo_cpu::RenderBackend;

/// Consecutive failed renders that still request another frame (F05).
/// Past the cap the runtime stops demanding frames until new work or a
/// successful render re-arms recovery.
pub(super) const MAX_RENDER_RETRIES: u32 = 2;

/// Render/commit recovery state, grouped so `Runtime` stays within the
/// LOC ratchet.
#[derive(Debug, Default)]
pub(crate) struct RecoveryState {
    render_failures: u32,
    pub(crate) render_retry: bool,
    render_stalled: bool,
    frame_committed: bool,
    /// True after a successful frame painted new output that the frontend
    /// has not yet confirmed as physically presented (V05).
    presentation_pending: bool,
    ever_presented: bool,
}

impl RecoveryState {
    pub(super) fn note_render_failure(&mut self) {
        self.render_failures = self.render_failures.saturating_add(1);
        self.render_retry = self.render_failures < MAX_RENDER_RETRIES;
        self.render_stalled = !self.render_retry;
    }

    pub(super) fn note_render_success(&mut self) {
        self.render_failures = 0;
        self.render_retry = false;
        self.render_stalled = false;
    }

    pub(super) fn rearm_for_new_work(&mut self) {
        if self.render_stalled {
            self.render_failures = 0;
            self.render_retry = false;
            self.render_stalled = false;
        }
    }

    pub(super) fn mark_failed(&mut self) {
        self.frame_committed = false;
    }

    pub(super) fn mark_committed(&mut self) {
        self.frame_committed = true;
    }

    pub(super) fn mark_presentation_pending(&mut self) {
        self.presentation_pending = true;
    }

    pub(super) fn frame_presented(&mut self) {
        self.presentation_pending = false;
        self.ever_presented = true;
    }

    pub(crate) fn is_committed(&self) -> bool {
        self.frame_committed
    }

    /// True when the last committed frame's new pixels have reached the
    /// screen (V05); accessibility and IME publication wait for this.
    pub(crate) fn presentation_current(&self) -> bool {
        self.frame_committed && !self.presentation_pending
    }

    pub(super) fn is_render_stalled(&self) -> bool {
        self.render_stalled
    }
}

impl<A: App, R: RenderBackend> Runtime<A, R> {
    /// True while a failed render still requests its bounded retry frame
    /// (F06): the harness keeps rendering instead of settling mid-recovery.
    #[must_use]
    pub fn render_retry_pending(&self) -> bool {
        self.recovery.render_retry
    }

    /// True when the last frame transaction committed (F07): accessibility
    /// and IME state may only publish from a committed frame.
    #[must_use]
    pub fn frame_committed(&self) -> bool {
        self.recovery.is_committed()
    }

    /// Terminal startup failure (F04, V01): the initial layout or render
    /// exhausted its retries before any frame was ever presented, so the
    /// hidden window would otherwise wait forever with no frame demand.
    #[must_use]
    pub fn startup_failure_reason(&self) -> Option<String> {
        if self.recovery.ever_presented {
            return None;
        }
        if self.layout_stalled {
            return Some(format!(
                "initial layout failed after {MAX_LAYOUT_RETRIES} attempts: {}",
                self.last_error.as_deref().unwrap_or("layout error")
            ));
        }
        if self.recovery.is_render_stalled() {
            return Some(format!(
                "initial render failed after {MAX_RENDER_RETRIES} attempts: {}",
                self.last_error.as_deref().unwrap_or("render error")
            ));
        }
        None
    }

    /// Terminal frame failure after recovery exhaustion (V02): the harness
    /// must return an error instead of settling as if the app were idle.
    #[must_use]
    pub fn terminal_frame_failure(&self) -> Option<String> {
        if self.layout_stalled {
            return Some(format!(
                "layout failed after {MAX_LAYOUT_RETRIES} attempts: {}",
                self.last_error.as_deref().unwrap_or("layout error")
            ));
        }
        if self.recovery.is_render_stalled() {
            return Some(format!(
                "render failed after {MAX_RENDER_RETRIES} attempts: {}",
                self.last_error.as_deref().unwrap_or("render error")
            ));
        }
        None
    }

    /// Marks the last committed frame as physically presented (V05).
    /// Frontends call this after a successful presentation/upload.
    pub fn mark_frame_presented(&mut self) {
        self.recovery.frame_presented();
    }

    /// Re-arms bounded render recovery when meaningful new work arrives
    /// after previous render failures exhausted their budget (F05).
    pub(crate) fn rearm_render_retry_for_new_work(&mut self) {
        self.recovery.rearm_for_new_work();
    }

    pub(super) fn render_is_stalled(&self) -> bool {
        self.recovery.is_render_stalled()
    }
}
