//! Canvas upload bookkeeping (P1-08, R09, R14): whole-surface uploads,
//! failed-upload retries, and the pure upload plan the presenter reads.
//!
//! Extracted from `state.rs` for the LOC ratchet.

use zelo::app::PresentScope;

/// What the next present must upload (R14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UploadPlan {
    /// Nothing to upload this frame.
    None,
    /// Only the runtime's `last_dirty` regions.
    Partial,
    /// The whole surface.
    Full,
}

impl UploadPlan {
    /// True when the plan performs a physical canvas upload (A08): `None`
    /// (including a failed frame with no valid surface) uploads nothing.
    #[must_use]
    pub(crate) const fn uploads(self) -> bool {
        !matches!(self, Self::None)
    }
}

/// Outcome of one present step (A08).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PresentStatus {
    /// A physical canvas upload completed.
    Uploaded,
    /// Nothing needed uploading (or the frame was invalid and deferred).
    Skipped,
}

impl PresentStatus {
    pub(crate) fn include(&mut self, next: Self) {
        if next.confirms_frame() {
            *self = next;
        }
    }

    /// Only a physical upload confirms the frame was presented (A08); a
    /// skipped plan never sets `ever_presented`.
    #[must_use]
    pub(crate) const fn confirms_frame(self) -> bool {
        matches!(self, Self::Uploaded)
    }
}

/// Decides what the next present uploads (R14).
///
/// * a failed frame (`PresentScope::None` with no valid surface) defers
///   even a pending whole-surface upload until recovery succeeds —
///   an invalid frame is never staged;
/// * a pending whole-surface upload (a resize, a promoted failure) waits
///   for a valid render, then uploads everything;
/// * a successful full repaint uploads the whole surface;
/// * a successful partial repaint with a pending full upload uploads
///   the whole surface, otherwise just its dirty regions;
/// * an unchanged frame with a valid surface only retries a pending
///   upload, and otherwise uploads nothing.
pub(crate) fn upload_plan(
    scope: PresentScope,
    valid: bool,
    pending_full: bool,
    dirty_empty: bool,
) -> UploadPlan {
    if scope == PresentScope::None && !valid {
        return UploadPlan::None;
    }
    if pending_full || scope == PresentScope::Full {
        return UploadPlan::Full;
    }
    if scope == PresentScope::Partial && !dirty_empty {
        return UploadPlan::Partial;
    }
    UploadPlan::None
}

/// Retry bookkeeping for failed canvas uploads (R09).
///
/// A failed present is retried on the next frame — the frame loop counts
/// a pending retry as a paint need — and promoted to a whole-surface
/// upload so a partial slice that failed is never retried the same way.
/// Retries are bounded: a persistent failure stops demanding frames
/// (the error is still logged), and the next input or timer frame tries
/// again.
#[derive(Debug, Default)]
pub(crate) struct PresentRetry {
    pending: bool,
    failures: u32,
}

/// Consecutive failed uploads after which the loop stops demanding
/// retry frames (R09): a persistent failure must not spin.
const MAX_PRESENT_FAILURES: u32 = 3;

impl PresentRetry {
    pub(crate) fn completed(&mut self, status: PresentStatus) -> bool {
        if status.confirms_frame() {
            self.succeeded();
        }
        status.confirms_frame()
    }

    /// A present succeeded: nothing is pending any more.
    pub(crate) fn succeeded(&mut self) {
        self.pending = false;
        self.failures = 0;
    }

    /// A present failed: retry next frame, up to the cap.
    pub(crate) fn failed(&mut self) {
        self.failures = self.failures.saturating_add(1);
        self.pending = self.failures < MAX_PRESENT_FAILURES;
    }

    /// True while a retry frame still has to be scheduled.
    pub(crate) fn wants_frame(&self) -> bool {
        self.pending
    }
}

/// What the next canvas upload must cover (P1-08).
///
/// Resizing the backing store clears the canvas, so the next present
/// uploads the whole surface even when the runtime only repainted a few
/// regions; the flag clears only after a successful whole-surface
/// upload, so a failed upload is retried in full.
#[derive(Debug, Default)]
pub(crate) struct CanvasUpload {
    full: bool,
}

impl CanvasUpload {
    /// Notes that the canvas backing store was resized (its pixels are
    /// gone): the next present must upload the whole surface.
    pub(crate) fn canvas_resized(&mut self) {
        self.full = true;
    }

    /// True while the whole surface still has to be uploaded.
    pub(crate) fn wants_full(&self) -> bool {
        self.full
    }

    /// A whole-surface upload succeeded: later uploads may be partial.
    pub(crate) fn uploaded_full(&mut self) {
        self.full = false;
    }

    /// An upload failed partway (R09): the next present uploads the
    /// whole surface, never another partial slice that could fail alike.
    pub(crate) fn failed(&mut self) {
        self.full = true;
    }
}

#[cfg(test)]
#[path = "upload_tests.rs"]
mod tests;
