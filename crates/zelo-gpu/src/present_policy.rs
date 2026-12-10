//! Pure present policy (T17): surface acquisition outcomes and source
//! size mismatches classified into actions the presenter executes.
//! No wgpu types cross this boundary, so the whole table is unit-testable
//! without a surface.

/// Mirrors `wgpu::CurrentSurfaceTexture` outcomes relevant to presenting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SurfaceStatus {
    Success,
    Suboptimal,
    Timeout,
    Occluded,
    Outdated,
    Lost,
    Validation,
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
    /// Present the acquired frame (reconfiguring first if suboptimal).
    Present,
    /// Reconfigure the surface and retry acquisition once.
    ReconfigureRetry,
    /// Skip this frame entirely (timeout/occluded/still-unavailable).
    SkipFrame,
    /// Unrecoverable: propagate as a present failure.
    Fatal,
}

#[must_use]
pub(super) const fn classify(status: SurfaceStatus) -> PresentAction {
    match status {
        SurfaceStatus::Success | SurfaceStatus::Suboptimal => PresentAction::Present,
        SurfaceStatus::Outdated | SurfaceStatus::Lost => PresentAction::ReconfigureRetry,
        SurfaceStatus::Timeout | SurfaceStatus::Occluded => PresentAction::SkipFrame,
        SurfaceStatus::Validation => PresentAction::Fatal,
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
        assert_eq!(classify(SurfaceStatus::Suboptimal), PresentAction::Present);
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
