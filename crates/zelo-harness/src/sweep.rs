//! User-app sweep helper (T31b): the same settle-frames + invariants +
//! frame-error accounting `zelo check` runs over the catalog, exposed
//! for any `HarnessTarget` app. This is THE way to verify a user app
//! headlessly; loading an arbitrary user crate from the CLI binary
//! would need dynamic loading and is deliberately out of scope.

use serde::Serialize;
use zelo_core::Size;
use zelo_paint::access::AccessSummary;

use crate::audit::ViewportSpec;
use crate::driver::{Agent, HarnessTarget};
use crate::{HarnessError, InvariantViolation};

/// One swept viewport's outcome.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SweepResult {
    pub name: String,
    pub size: Size,
    pub scale_factor: f32,
    pub nodes: usize,
    pub violations: Vec<InvariantViolation>,
    /// Located diagnostics for the same findings (stable codes, fixes,
    /// construction sites); skipped in serialization — render them with
    /// [`report_json`](crate::report_json).
    #[serde(skip)]
    pub located: Vec<crate::Located>,
    /// First pipeline error recorded during the settle frames, if any.
    pub frame_error: Option<String>,
    /// AccessKit summary when the target exposes an access tree.
    pub access: Option<AccessSummary>,
}

/// Aggregate sweep outcome (mirrors the `zelo check` payload fields).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SweepReport {
    pub frames: u64,
    pub violations: usize,
    pub frame_errors: usize,
    pub first_frame_error: Option<String>,
    pub results: Vec<SweepResult>,
}

impl SweepReport {
    #[must_use]
    pub const fn is_clean(&self) -> bool {
        self.violations == 0 && self.frame_errors == 0
    }
}

/// Sweeps `specs`, building a fresh agent per spec via `make`, settling
/// `settle_frames` frames each, then running invariant checks.
pub fn sweep<T: HarnessTarget>(
    mut make: impl FnMut(&ViewportSpec) -> Agent<T>,
    specs: &[ViewportSpec],
    settle_frames: u32,
) -> Result<SweepReport, HarnessError> {
    sweep_items(specs, |spec| make(spec), |spec| *spec, settle_frames)
}

/// [`sweep`] over caller-defined items (e.g. `(page, theme)` pairs),
/// with `spec_of` projecting each item to its viewport spec.
pub fn sweep_items<T: HarnessTarget, S>(
    items: &[S],
    mut make: impl FnMut(&S) -> Agent<T>,
    mut spec_of: impl FnMut(&S) -> ViewportSpec,
    settle_frames: u32,
) -> Result<SweepReport, HarnessError> {
    let mut frames = 0u64;
    let mut violations_total = 0usize;
    let mut frame_errors = 0usize;
    let mut first_frame_error: Option<String> = None;
    let mut results = Vec::with_capacity(items.len());
    for item in items {
        let spec = spec_of(item);
        let mut agent = make(item);
        // Capture the first pipeline error across the resize's settle frames
        // and every settle frame (A03): the runtime clears its diagnostic
        // list at the start of each frame, so reading only after the loop
        // loses a transient failure that later frames recovered from.
        agent.first_error = None;
        let mut cell_error: Option<String> = agent.target().last_error().map(str::to_owned);
        // Apply the spec instead of trusting the factory: a factory that
        // ignores it must not pass a viewport it never rendered.
        let rect = agent.viewport_rect();
        if rect.width != spec.size.width
            || rect.height != spec.size.height
            || agent.scale_factor() != spec.scale_factor
        {
            agent.resize(spec.size, spec.scale_factor)?;
        }
        for _ in 0..settle_frames {
            let _ = agent.frame();
        }
        if cell_error.is_none() {
            // The agent records the first error of every frame it drove,
            // including the resize's internal settle frames (A03).
            cell_error = agent.first_error.clone();
        }
        frames = frames.saturating_add(u64::from(settle_frames));
        if let Some(error) = &cell_error {
            frame_errors += 1;
            if first_frame_error.is_none() {
                first_frame_error = Some(format!(
                    "{} @ {}x{}px/{}dpr: {error}",
                    spec.name, spec.size.width, spec.size.height, spec.scale_factor
                ));
            }
        }
        // The sweep resized the agent to the spec above, so the spec rect
        // is the sweep viewport.
        let viewport = zebra_rect(spec.size);
        let located = crate::check_invariants_located(agent.arena(), viewport);
        let violations: Vec<InvariantViolation> = located
            .iter()
            .map(|entry| entry.violation.clone())
            .collect();
        violations_total += violations.len();
        let frame_error = cell_error;
        let access = agent.target().access_summary();
        results.push(SweepResult {
            name: spec.name.to_owned(),
            size: spec.size,
            scale_factor: spec.scale_factor,
            nodes: agent.arena().len(),
            violations,
            located,
            frame_error,
            access,
        });
    }
    Ok(SweepReport {
        frames,
        violations: violations_total,
        frame_errors,
        first_frame_error,
        results,
    })
}

fn zebra_rect(size: Size) -> zelo_core::Rect {
    zelo_core::Rect::new(0.0, 0.0, size.width, size.height)
}
