//! Layout failure bookkeeping (R07, R11): a failed layout pass — the
//! main pass or an anchor relayout — is a failed frame transaction,
//! and its retry is bounded so retained dirt can never spin the loop.

use zelo_cpu::RenderBackend;

use super::{MAX_LAYOUT_RETRIES, Runtime};
use crate::app::App;

impl<A: App, R: RenderBackend> Runtime<A, R> {
    /// Notes a failed layout pass: one more retry is requested while
    /// under the cap, and past the cap the retained dirt stops demanding
    /// frames (never an unbounded failure loop).
    pub(super) fn note_layout_failure(&mut self) {
        self.layout_failures = self.layout_failures.saturating_add(1);
        self.layout_retry = self.layout_failures < MAX_LAYOUT_RETRIES;
        self.layout_stalled = !self.layout_retry;
        self.failed_layout_epoch = Some(self.arena.layout_epoch());
    }

    /// Notes a clean layout pass: the count resets and dirt demands
    /// frames again.
    pub(super) fn note_layout_success(&mut self) {
        self.layout_failures = 0;
        self.layout_retry = false;
        self.layout_stalled = false;
        self.failed_layout_epoch = None;
    }

    /// Re-arm retries when new layout-affecting work arrives after the
    /// previous transaction exhausted its budget.
    pub(super) fn rearm_layout_retry_for_new_work(&mut self) {
        if self.layout_stalled && self.failed_layout_epoch != Some(self.arena.layout_epoch()) {
            self.layout_failures = 0;
            self.layout_retry = false;
            self.layout_stalled = false;
            self.failed_layout_epoch = None;
        }
    }

    /// True while a failed layout still requests its bounded retry
    /// frame (R12): the harness keeps rendering instead of settling
    /// mid-retry.
    #[must_use]
    pub fn layout_retry_pending(&self) -> bool {
        self.layout_retry
    }

    /// Test seam (hidden, R12): fails every layout pass, so the harness
    /// can prove it never settles while a retry is pending.
    #[doc(hidden)]
    pub fn inject_layout_failure_for_test(&mut self, on: bool) {
        self.layout.inject_layout_failure_for_test(on);
    }

    /// True when nodes still carry dirty flags that demand a frame
    /// (R11): after the retry cap a stalled layout stops counting them,
    /// so preserved dirt can never defeat the bound.
    pub(crate) fn has_dirty_nodes(&self) -> bool {
        self.arena.has_dirty()
            && !self.render_is_stalled()
            && (!self.layout_stalled || self.failed_layout_epoch != Some(self.arena.layout_epoch()))
    }
}
