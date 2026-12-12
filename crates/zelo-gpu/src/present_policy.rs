//! Pure present policy (T17): surface acquisition outcomes and source
//! size mismatches classified into actions the presenter executes.
//! No wgpu types cross this boundary, so the whole table is unit-testable
//! without a surface.

/// Mirrors `wgpu::CurrentSurfaceTexture` outcomes relevant to presenting.
/// `OutOfMemory` exists only in test builds: wgpu 29 surfaces no such
/// acquisition outcome (OOM arrives via validation/device-lost paths),
/// so the variant models the policy input the brief requires be covered
/// — classified `Fatal`, never presented — without inventing a mapping
/// the real API cannot produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SurfaceStatus {
    Success,
    Suboptimal,
    Timeout,
    Occluded,
    Outdated,
    Lost,
    Validation,
    #[cfg(test)]
    OutOfMemory,
}

impl SurfaceStatus {
    pub(super) fn from_wgpu(status: &wgpu::CurrentSurfaceTexture) -> Self {
        match status {
            wgpu::CurrentSurfaceTexture::Success(_) => Self::Success,
            wgpu::CurrentSurfaceTexture::Suboptimal(_) => Self::Suboptimal,
            wgpu::CurrentSurfaceTexture::Timeout => Self::Timeout,
            wgpu::CurrentSurfaceTexture::Occluded => Self::Occluded,
            wgpu::CurrentSurfaceTexture::Outdated => Self::Outdated,
            wgpu::CurrentSurfaceTexture::Lost => Self::Lost,
            wgpu::CurrentSurfaceTexture::Validation => Self::Validation,
        }
    }
}

/// What the presenter should do with one acquisition attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PresentAction {
    /// Present the acquired frame.
    Present,
    /// Present the acquired frame first, then reconfigure for the next
    /// frame: `configure` may invalidate the acquired texture, so the
    /// suboptimal frame is never discarded (V6-13).
    PresentThenReconfigure,
    /// Reconfigure the surface and retry acquisition once (no frame was
    /// acquired, so nothing is lost by reconfiguring now).
    ReconfigureRetry,
    /// Skip this frame entirely (timeout/occluded/still-unavailable).
    SkipFrame,
    /// Unrecoverable: propagate as a present failure.
    Fatal,
}

#[must_use]
pub(super) const fn classify(status: SurfaceStatus) -> PresentAction {
    match status {
        SurfaceStatus::Success => PresentAction::Present,
        SurfaceStatus::Suboptimal => PresentAction::PresentThenReconfigure,
        SurfaceStatus::Outdated | SurfaceStatus::Lost => PresentAction::ReconfigureRetry,
        SurfaceStatus::Timeout | SurfaceStatus::Occluded => PresentAction::SkipFrame,
        SurfaceStatus::Validation => PresentAction::Fatal,
        #[cfg(test)]
        SurfaceStatus::OutOfMemory => PresentAction::Fatal,
    }
}

/// Stateful present ordering (V6-13): remembers that a suboptimal frame
/// still owes the surface a reconfigure, applied at the top of the next
/// acquisition — after the acquired frame has been presented.
#[derive(Debug, Default)]
pub(super) struct PresentPlanner {
    reconfigure_pending: bool,
}

impl PresentPlanner {
    pub(super) const fn new() -> Self {
        Self {
            reconfigure_pending: false,
        }
    }

    /// Whether the caller must reconfigure before acquiring, clearing the
    /// debt. Any other explicit `configure` (resize, size mismatch) calls
    /// [`Self::note_configured`] instead, so the debt is never paid twice.
    pub(super) fn take_reconfigure(&mut self) -> bool {
        let pending = self.reconfigure_pending;
        self.reconfigure_pending = false;
        pending
    }

    /// Marks an explicit configure as having paid any pending debt.
    pub(super) fn note_configured(&mut self) {
        self.reconfigure_pending = false;
    }

    /// Classifies one acquisition outcome, recording a deferred
    /// reconfigure when the frame must present first.
    pub(super) fn after_acquire(&mut self, status: SurfaceStatus) -> PresentAction {
        let action = classify(status);
        if action == PresentAction::PresentThenReconfigure {
            self.reconfigure_pending = true;
        }
        action
    }
}

/// What to do after a device/surface loss (V6-14): exactly one rebuild
/// attempt, then a latched CPU/error fallback — never a retry loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LossAction {
    /// Rebuild adapter/device/surface/pipelines once and retry the frame.
    RebuildOnce,
    /// Recovery is exhausted: stay on the CPU fallback (renderer) or
    /// surface a clear present error (presenter). Latched permanently.
    FallBackToCpu,
}

/// One-rebuild-then-fallback state machine shared by renderer and
/// presenter loss handling. A successful frame after a rebuild re-arms
/// the single attempt for a later, unrelated loss; a second loss with
/// no intervening success latches the fallback for good.
#[derive(Debug, Default)]
pub(super) struct LossRecovery {
    attempted: bool,
    latched: bool,
}

impl LossRecovery {
    pub(super) const fn new() -> Self {
        Self {
            attempted: false,
            latched: false,
        }
    }

    pub(super) fn on_loss(&mut self) -> LossAction {
        if self.latched || self.attempted {
            self.latched = true;
            LossAction::FallBackToCpu
        } else {
            self.attempted = true;
            LossAction::RebuildOnce
        }
    }

    /// A frame rendered/presented successfully: re-arms the one attempt
    /// unless the fallback has already latched.
    pub(super) fn on_success(&mut self) {
        if !self.latched {
            self.attempted = false;
        }
    }

    /// Latches the fallback directly (e.g. the rebuild itself failed).
    pub(super) fn latch_fallback(&mut self) {
        self.latched = true;
    }

    #[must_use]
    pub(super) const fn is_latched(&self) -> bool {
        self.latched
    }
}

/// What to do when the renderer's source size meets the surface size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SizeAction {
    /// Sizes agree: copy and present.
    Present,
    /// Reconfigure the surface to the source size before presenting —
    /// a mismatched source is never presented (stale/garbage frame).
    ReconfigureToSource,
}

#[must_use]
pub(super) fn plan_present(source: (u32, u32), surface: (u32, u32)) -> SizeAction {
    if source == surface {
        SizeAction::Present
    } else {
        SizeAction::ReconfigureToSource
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifier_covers_every_status() {
        assert_eq!(classify(SurfaceStatus::Success), PresentAction::Present);
        assert_eq!(
            classify(SurfaceStatus::Suboptimal),
            PresentAction::PresentThenReconfigure
        );
        assert_eq!(
            classify(SurfaceStatus::Outdated),
            PresentAction::ReconfigureRetry
        );
        assert_eq!(
            classify(SurfaceStatus::Lost),
            PresentAction::ReconfigureRetry
        );
        assert_eq!(classify(SurfaceStatus::Timeout), PresentAction::SkipFrame);
        assert_eq!(classify(SurfaceStatus::Occluded), PresentAction::SkipFrame);
        assert_eq!(classify(SurfaceStatus::Validation), PresentAction::Fatal);
        assert_eq!(classify(SurfaceStatus::OutOfMemory), PresentAction::Fatal);
    }

    /// V6-13 regression: driving the planner exactly as the presenter
    /// does must log present-before-configure for a suboptimal frame.
    #[test]
    fn suboptimal_presents_the_acquired_frame_before_reconfiguring() {
        let mut planner = PresentPlanner::new();
        let mut log: Vec<&str> = Vec::new();
        // Frame 1: no debt; acquire returns Suboptimal.
        assert!(!planner.take_reconfigure(), "no reconfigure debt initially");
        log.push("acquire-1");
        match planner.after_acquire(SurfaceStatus::Suboptimal) {
            PresentAction::PresentThenReconfigure => log.push("present-1"),
            other => log.push(match other {
                PresentAction::Present => "present-1",
                _ => "wrong-action-1",
            }),
        }
        // Frame 2: the debt is paid before acquiring, never before present-1.
        if planner.take_reconfigure() {
            log.push("configure");
        }
        log.push("acquire-2");
        match planner.after_acquire(SurfaceStatus::Success) {
            PresentAction::Present => log.push("present-2"),
            _ => log.push("wrong-action-2"),
        }
        assert_eq!(
            log,
            [
                "acquire-1",
                "present-1",
                "configure",
                "acquire-2",
                "present-2"
            ]
        );
        assert!(
            !planner.take_reconfigure(),
            "no second reconfigure is owed after a clean frame"
        );
    }

    #[test]
    fn non_suboptimal_outcomes_leave_no_reconfigure_debt() {
        let mut planner = PresentPlanner::new();
        for status in [
            SurfaceStatus::Success,
            SurfaceStatus::Outdated,
            SurfaceStatus::Lost,
            SurfaceStatus::Timeout,
            SurfaceStatus::Occluded,
            SurfaceStatus::Validation,
            SurfaceStatus::OutOfMemory,
        ] {
            let _ = planner.after_acquire(status);
            assert!(
                !planner.take_reconfigure(),
                "{status:?} must not defer a reconfigure"
            );
        }
        // An explicit configure (resize) pays a suboptimal debt once.
        let _ = planner.after_acquire(SurfaceStatus::Suboptimal);
        planner.note_configured();
        assert!(!planner.take_reconfigure());
    }

    #[test]
    fn loss_recovery_allows_one_rebuild_then_latches_cpu_fallback() {
        let mut recovery = LossRecovery::new();
        assert_eq!(recovery.on_loss(), LossAction::RebuildOnce);
        assert!(!recovery.is_latched());
        // Second loss with no successful frame in between: no loop.
        assert_eq!(recovery.on_loss(), LossAction::FallBackToCpu);
        assert!(recovery.is_latched());
        assert_eq!(recovery.on_loss(), LossAction::FallBackToCpu);
    }

    #[test]
    fn loss_recovery_rearms_after_success_and_latch_is_terminal() {
        let mut recovery = LossRecovery::new();
        assert_eq!(recovery.on_loss(), LossAction::RebuildOnce);
        recovery.on_success();
        assert_eq!(
            recovery.on_loss(),
            LossAction::RebuildOnce,
            "a successful retry re-arms the single attempt"
        );
        assert_eq!(recovery.on_loss(), LossAction::FallBackToCpu);
        recovery.on_success();
        assert_eq!(
            recovery.on_loss(),
            LossAction::FallBackToCpu,
            "once latched, success does not resurrect the GPU path"
        );
        let mut failed_rebuild = LossRecovery::new();
        assert_eq!(failed_rebuild.on_loss(), LossAction::RebuildOnce);
        failed_rebuild.latch_fallback();
        assert!(failed_rebuild.is_latched());
        assert_eq!(failed_rebuild.on_loss(), LossAction::FallBackToCpu);
    }

    #[test]
    fn size_plan_never_presents_a_mismatch() {
        assert_eq!(plan_present((800, 600), (800, 600)), SizeAction::Present);
        assert_eq!(
            plan_present((1024, 768), (800, 600)),
            SizeAction::ReconfigureToSource
        );
        assert_eq!(
            plan_present((800, 600), (1024, 768)),
            SizeAction::ReconfigureToSource
        );
    }
}
