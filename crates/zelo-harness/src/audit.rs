//! Multi-viewport visual audit: snapshot PNGs, invariant reports, and the
//! semantic tree for every viewport an agent wants to eyeball — in one call.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zelo_core::Size;

use crate::{HarnessError, InvariantViolation, driver::Agent, driver::HarnessTarget};

/// Filename-safe component for audit artifact paths: anything outside
/// `[A-Za-z0-9_-]` becomes `_`, so a caller-supplied state or viewport
/// name can never escape the output directory.
fn sanitize_file_component(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// One viewport to audit: a stable `name` for file naming, a logical `size`,
/// and the device-pixel ratio (`scale_factor`) to render it at.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ViewportSpec {
    pub name: &'static str,
    pub size: Size,
    pub scale_factor: f32,
}

impl ViewportSpec {
    /// Standard desktop window at a retina-class pixel density.
    pub const DESKTOP: Self = Self {
        name: "desktop",
        size: Size::new(1100.0, 740.0),
        scale_factor: 2.0,
    };

    /// Narrow phone-like window at the same pixel density.
    pub const COMPACT: Self = Self {
        name: "compact",
        size: Size::new(360.0, 640.0),
        scale_factor: 2.0,
    };

    /// The preset sweep most apps should start from: desktop, then compact.
    pub const STANDARD: [Self; 2] = [Self::DESKTOP, Self::COMPACT];

    #[must_use]
    pub const fn new(name: &'static str, size: Size, scale_factor: f32) -> Self {
        Self {
            name,
            size,
            scale_factor,
        }
    }
}

/// What one audited viewport produced: its geometry, every invariant
/// violation found there, and where its PNG (and JSON sidecar) were written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotReport {
    pub state_name: String,
    pub viewport_name: String,
    pub size: Size,
    pub scale_factor: f32,
    pub violation_count: usize,
    pub violations: Vec<InvariantViolation>,
    pub png_path: PathBuf,
    pub json_path: PathBuf,
}

impl SnapshotReport {
    /// True when the viewport passed every geometry/contrast invariant.
    #[must_use]
    pub const fn is_clean(&self) -> bool {
        self.violation_count == 0
    }
}

/// The JSON sidecar written next to each PNG: the report fields flattened at
/// the top level plus the full semantic tree, so one file answers both
/// "what is broken?" and "what is on screen?".
#[derive(Debug, Serialize)]
struct AuditDocument<'a> {
    #[serde(flatten)]
    report: &'a SnapshotReport,
    semantic_tree: serde_json::Value,
}

impl<T: HarnessTarget> Agent<T> {
    /// Audits `state_name` at every viewport in `viewports`.
    ///
    /// Creates `out_dir` if needed, then for each viewport: resizes (and
    /// settles) the target, writes `<state_name>-<viewport>.png`, runs the
    /// invariant checks, and writes `<state_name>-<viewport>.json` holding
    /// the violations plus the semantic tree. Returns one
    /// [`SnapshotReport`] per viewport, in input order.
    ///
    /// Pause looping animations with [`Agent::set_paused`] first if the app
    /// never reaches quiescence on its own.
    pub fn audit_viewports(
        &mut self,
        state_name: &str,
        out_dir: &Path,
        viewports: &[ViewportSpec],
    ) -> Result<Vec<SnapshotReport>, HarnessError> {
        std::fs::create_dir_all(out_dir)?;
        let mut reports = Vec::with_capacity(viewports.len());
        for spec in viewports {
            self.resize(spec.size, spec.scale_factor)?;
            self.settle();

            let png_path = out_dir.join(format!(
                "{}-{}.png",
                sanitize_file_component(state_name),
                sanitize_file_component(spec.name)
            ));
            let json_path = out_dir.join(format!(
                "{}-{}.json",
                sanitize_file_component(state_name),
                sanitize_file_component(spec.name)
            ));
            self.write_png(&png_path)?;

            let violations = self.check_invariants();
            let report = SnapshotReport {
                state_name: state_name.to_owned(),
                viewport_name: spec.name.to_owned(),
                size: spec.size,
                scale_factor: self.scale_factor(),
                violation_count: violations.len(),
                violations,
                png_path: png_path.clone(),
                json_path: json_path.clone(),
            };
            let semantic_tree: serde_json::Value =
                serde_json::from_str(&crate::dump_semantic_json(self.arena())?)?;
            let document = AuditDocument {
                report: &report,
                semantic_tree,
            };
            std::fs::write(&json_path, serde_json::to_string_pretty(&document)?)?;
            reports.push(report);
        }
        Ok(reports)
    }
}
