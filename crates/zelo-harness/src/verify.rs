//! One-call verification (D12): run an app factory across a viewport/theme
//! matrix, then check invariants, accessible names, Tab reachability and
//! runtime diagnostics — and write a ranked report plus per-cell PNGs.
//!
//! The app builds itself per cell through the factory, so a requested theme
//! is whatever the factory makes of `cell.dark`; an app that ignores it
//! simply repeats its cells. Nothing here duplicates the sweep's pieces:
//! settling is `Agent` frames, invariants are
//! [`check_invariants_located`], and Tab traversal is the runtime's own.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use zelo_core::{Diagnostic, NodeId, Rect, Severity, Size};

use crate::audit::ViewportSpec;
use crate::driver::{Agent, HarnessTarget};
use crate::located::{DEFAULT_REPORT_CAP, Located, check_invariants_located, report_json};

mod tab_travel;

/// One matrix cell: a viewport spec plus the theme the factory should build.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerifyCell {
    /// Viewport (size + pixel density + cell name) for this run.
    pub spec: ViewportSpec,
    /// Theme the factory is asked to build (`true` = dark).
    pub dark: bool,
}

/// The default 12-cell matrix: widths 360/800/1280 × DPR 1.0/2.0 × light/dark.
#[must_use]
pub fn default_cells() -> Vec<VerifyCell> {
    let mut cells = Vec::new();
    for dark in [false, true] {
        for scale_factor in [1.0, 2.0] {
            for (name, width) in [("w360", 360.0), ("w800", 800.0), ("w1280", 1280.0)] {
                cells.push(VerifyCell {
                    spec: ViewportSpec::new(name, Size::new(width, 800.0), scale_factor),
                    dark,
                });
            }
        }
    }
    cells
}

/// Options for [`verify_app`]; [`VerifyOptions::new`] takes the run name
/// (it becomes the hashed output directory name under `zelo-verify/`).
#[derive(Debug, Clone)]
pub struct VerifyOptions {
    /// Run name; sanitized into the output directory name.
    pub name: String,
    /// Write one PNG per cell next to `report.json` (default `true`).
    pub write_pngs: bool,
    /// Entry cap for reports; `0` means the default cap (20).
    pub cap: usize,
    /// Settle frames run per cell before any check (default 4).
    pub settle_frames: u32,
    /// The cell matrix (default [`default_cells`]).
    pub cells: Vec<VerifyCell>,
    /// Report a failed artifact write (a PNG or `report.json`) as a
    /// `verify.artifact_failed` diagnostic (default `false`: best-effort,
    /// the returned report carries every issue regardless of disk state).
    pub strict_artifacts: bool,
}

impl VerifyOptions {
    /// A run named `name` with the default 12-cell matrix.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            write_pngs: true,
            cap: 0,
            settle_frames: 4,
            cells: default_cells(),
            strict_artifacts: false,
        }
    }

    /// Sets whether artifact write failures become diagnostics.
    #[must_use]
    pub fn strict_artifacts(mut self, yes: bool) -> Self {
        self.strict_artifacts = yes;
        self
    }

    /// Sets whether per-cell PNGs are written.
    #[must_use]
    pub fn write_pngs(mut self, yes: bool) -> Self {
        self.write_pngs = yes;
        self
    }

    /// Sets the report entry cap (`0` = default).
    #[must_use]
    pub fn cap(mut self, cap: usize) -> Self {
        self.cap = cap;
        self
    }

    /// Sets how many settle frames run per cell before checks.
    #[must_use]
    pub fn settle_frames(mut self, frames: u32) -> Self {
        self.settle_frames = frames;
        self
    }

    /// Replaces the cell matrix (e.g. one cheap cell for a unit test).
    #[must_use]
    pub fn cells(mut self, cells: Vec<VerifyCell>) -> Self {
        self.cells = cells;
        self
    }

    fn effective_cap(&self) -> usize {
        if self.cap == 0 {
            DEFAULT_REPORT_CAP
        } else {
            self.cap
        }
    }
}

/// Outcome of a [`verify_app`] run: every issue found, plus where the
/// artifacts went.
#[derive(Debug)]
pub struct VerifyReport {
    /// Run name, as given to [`VerifyOptions::new`].
    pub name: String,
    /// Directory holding `report.json` and any PNGs. Print it in the test
    /// (run `cargo test --test verify -- --nocapture` to see captured output)
    /// so callers can find the report and images.
    pub output_dir: PathBuf,
    /// How many cells actually ran.
    pub cells: usize,
    /// Invariant findings (the `check_invariants_located` walk), per cell.
    pub located: Vec<Located>,
    /// Every other issue: missing accessible names, Tab reachability/traps,
    /// and runtime diagnostics recorded while settling.
    pub diagnostics: Vec<Diagnostic>,
    cap: usize,
}

impl VerifyReport {
    /// True when no check produced an issue in any cell.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.located.is_empty() && self.diagnostics.is_empty()
    }

    /// `Ok` when clean; otherwise `Err` with a capped one-line-per-issue
    /// report (the same lines [`Diagnostic::line`] renders).
    pub fn assert_clean(&self) -> Result<(), String> {
        if self.is_clean() {
            return Ok(());
        }
        let total = self.located.len() + self.diagnostics.len();
        let mut lines = vec![format!(
            "verify {} found {total} issue(s) across {} cell(s):",
            self.name, self.cells
        )];
        let all = self
            .located
            .iter()
            .map(|entry| &entry.diagnostic)
            .chain(self.diagnostics.iter());
        for diagnostic in all.take(self.cap) {
            lines.push(diagnostic.line());
        }
        if total > self.cap {
            lines.push(format!("(+{} more)", total - self.cap));
        }
        Err(lines.join("\n"))
    }

    /// The full report as JSON: invariant findings in the
    /// [`report_json`] shape, other diagnostics capped alongside.
    #[must_use]
    pub fn to_json(&self) -> String {
        let invariants: Value =
            serde_json::from_str(&report_json(&self.located, self.cap)).unwrap_or_default();
        let shown = self.cap.min(self.diagnostics.len());
        let entries: Vec<Value> = self.diagnostics[..shown].iter().map(diag_entry).collect();
        let value = json!({
            "name": self.name,
            "cells": self.cells,
            "clean": self.is_clean(),
            "invariants": invariants,
            "diagnostics": entries,
            "diagnostics_omitted": self.diagnostics.len() - shown,
        });
        serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_owned())
    }
}

fn diag_entry(diagnostic: &Diagnostic) -> Value {
    json!({
        "code": diagnostic.code,
        "kind": diagnostic.code,
        "severity": diagnostic.severity.as_str(),
        "message": diagnostic.message,
        "fix": diagnostic.fix,
        "at": diagnostic.at_text(),
        "node": diagnostic.node.map(|id| json!({
            "id": id.raw(),
            "key": diagnostic.node_key.map(|key| key.raw()),
            "role": diagnostic.node_role.map(|role| format!("{role:?}")),
            "label": diagnostic.node_label,
        })),
    })
}

/// `<target>/zelo-verify/<sanitized-name>-<hash>`: `$CARGO_TARGET_DIR`,
/// else the workspace `target/` directory this crate was built from.
fn output_dir_for(name: &str) -> PathBuf {
    let base = match std::env::var("CARGO_TARGET_DIR") {
        Ok(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("target"),
    };
    base.join("zelo-verify").join(run_dir_name(name))
}

/// Collision-resistant, confined run directory name (F19): only
/// `[A-Za-z0-9_-]` survives, `.`/`..` cannot escape, and a stable hash
/// of the raw name keeps distinct names (`a/b` vs `a-b`) apart.
fn run_dir_name(name: &str) -> String {
    let mut cleaned = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
            cleaned.push(c);
        } else if c != '.' {
            cleaned.push('-');
        }
    }
    let trimmed = cleaned.trim_matches(|c| c == '-' || c == '_');
    let base: String = trimmed.chars().take(40).collect();
    let base = if base.is_empty() {
        "run"
    } else {
        base.as_str()
    };
    format!("{base}-{:016x}", fnv1a(name))
}

fn fnv1a(value: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in value.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn sanitize(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

/// Runs `factory` over every cell in `options`, checks each settled agent,
/// writes `report.json` and PNGs (enabled by default; see
/// [`VerifyOptions::write_pngs`]) under
/// `<target>/zelo-verify/<sanitized-name>-<hash>/` (see
/// [`VerifyReport::output_dir`]), and returns the aggregated report. Print
/// `report.output_dir` to show the artifact directory; with Cargo's captured
/// test output, run `cargo test --test verify -- --nocapture`.
///
/// Checks per cell: located invariants, an accessible name on every
/// focusable/interactive node, Tab reachability without a trap (skipped
/// while a dialog is open, where trapping is correct), and a clean runtime
/// diagnostic list. Runtime diagnostics are kept across every frame the
/// run drives (the resize's settle frames and Tab travel included, P1-12).
/// An empty cell matrix is a `verify.no_cells` failure, never a clean run
/// (P2-12). Artifact writes are best-effort unless
/// [`VerifyOptions::strict_artifacts`] is set, in which case a failed
/// write is a `verify.artifact_failed` diagnostic (P2-13); the returned
/// report carries every issue regardless of disk state.
#[must_use]
pub fn verify_app<T, F>(factory: F, options: &VerifyOptions) -> VerifyReport
where
    T: HarnessTarget,
    F: Fn(&VerifyCell) -> Agent<T>,
{
    let output_dir = output_dir_for(&options.name);
    let mut report = VerifyReport {
        name: options.name.clone(),
        output_dir: output_dir.clone(),
        cells: 0,
        located: Vec::new(),
        diagnostics: Vec::new(),
        cap: options.effective_cap(),
    };
    if options.cells.is_empty() {
        // An empty matrix is not a pass: no cell ever ran, so a run that
        // checked nothing must not report clean (P2-12).
        report.diagnostics.push(
            Diagnostic::new(
                "verify.no_cells",
                format!(
                    "verify {} ran no cells: the cell matrix is empty",
                    options.name
                ),
            )
            .with_fix("pass at least one VerifyCell, or keep VerifyOptions::new's default matrix"),
        );
    }
    // Create up front: per-cell PNGs are written during the loop below.
    if let Err(error) = std::fs::create_dir_all(&output_dir) {
        artifact_failure(&mut report, options, format!("output directory: {error}"));
    }

    for (index, cell) in options.cells.iter().enumerate() {
        let mut agent = factory(cell);
        // Diagnostics clear every frame, so keep them across every frame
        // the run drives — the resize's own settle frames and Tab travel
        // included (P1-12); the collector is read back below.
        agent.begin_diagnostic_capture();
        if let Err(error) = agent.resize(cell.spec.size, cell.spec.scale_factor) {
            // Checking at the factory's viewport instead would silently
            // validate a matrix cell the run never actually visited.
            report.diagnostics.push(
                Diagnostic::new(
                    "verify.resize_failed",
                    format!(
                        "cell {}: resize to {:?} at {:.2}x failed: {error}",
                        cell.spec.name, cell.spec.size, cell.spec.scale_factor
                    ),
                )
                .with_severity(Severity::Error)
                .with_fix("give every VerifyCell a finite size and a positive finite scale factor"),
            );
            // Diagnostics raised during the failed resize's settle frames
            // must survive too (F11).
            merge_captured(&mut report.diagnostics, agent.captured_diagnostics());
            continue;
        }
        // Settle the cell. Diagnostics are kept by the agent's capture
        // across every frame (including `resize`'s own settles above).
        for _ in 0..options.settle_frames {
            agent.frame();
        }
        report.cells += 1;

        if options.write_pngs {
            // The index keeps stems unique: sanitizing maps every
            // punctuation character to '-', so `a/b` and `a-b` share one
            // name, and two close DPRs print alike (P2-13).
            let stem = format!(
                "{index:02}-{}-{}-{:.2}x",
                sanitize(cell.spec.name),
                if cell.dark { "dark" } else { "light" },
                cell.spec.scale_factor
            );
            if let Err(error) = agent.write_png(&output_dir.join(format!("{stem}.png"))) {
                artifact_failure(&mut report, options, format!("{stem}.png: {error}"));
            }
        }

        let viewport = Rect::new(0.0, 0.0, cell.spec.size.width, cell.spec.size.height);
        let located = check_invariants_located(agent.arena(), viewport);
        report.located.extend(located);

        check_names(agent.arena(), &mut report.diagnostics);
        tab_travel::check_tab_travel(&mut agent, &mut report.diagnostics);
        merge_captured(&mut report.diagnostics, agent.captured_diagnostics());
    }

    if let Err(error) = std::fs::write(output_dir.join("report.json"), report.to_json()) {
        artifact_failure(&mut report, options, format!("report.json: {error}"));
    }
    report
}

/// Keeps every captured diagnostic once, after any entry already reported
/// for the same problem.
fn merge_captured(out: &mut Vec<Diagnostic>, captured: &[Diagnostic]) {
    for diagnostic in captured {
        // Same code and message is the same problem even when the frame
        // attached a different node handle to it.
        let same = |seen: &Diagnostic| {
            seen.same_as(diagnostic)
                || (seen.code == diagnostic.code && seen.message == diagnostic.message)
        };
        if !out.iter().any(same) {
            out.push(diagnostic.clone());
        }
    }
}

/// Records a failed artifact write when the run asks for strict artifacts
/// (P2-13); a best-effort run keeps its old silent behaviour.
fn artifact_failure(report: &mut VerifyReport, options: &VerifyOptions, what: String) {
    if !options.strict_artifacts {
        return;
    }
    report.diagnostics.push(
        Diagnostic::new("verify.artifact_failed", format!("could not write {what}"))
            .with_fix("make the output directory writable, or drop strict_artifacts"),
    );
}

pub(super) fn issue(
    code: &'static str,
    severity: Severity,
    message: String,
    fix: &'static str,
    arena: &zelo_core::Arena,
    node: Option<NodeId>,
) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(code, message)
        .with_severity(severity)
        .with_fix(fix);
    if let Some(node_id) = node
        && let Some(found) = arena.get(node_id)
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
    diagnostic
}

fn has_name(node: &zelo_core::Node) -> bool {
    let labelled = node
        .label
        .as_deref()
        .is_some_and(|label| !label.trim().is_empty());
    let text = node
        .text
        .as_deref()
        .is_some_and(|text| !text.trim().is_empty());
    labelled || text
}

pub(crate) fn check_names(arena: &zelo_core::Arena, out: &mut Vec<Diagnostic>) {
    for (id, node) in arena.iter() {
        let interactive = node.focusable || node.role.is_control();
        if interactive && zelo_core::is_effectively_visible(arena, id) && !has_name(node) {
            out.push(issue(
                "a11y.missing_name",
                Severity::Error,
                format!("{:?} control has no accessible name", node.role),
                "give the control a .label(..) (or visible text) so assistive \
                 technology can announce it",
                arena,
                Some(id),
            ));
        }
    }
}
