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
use zelo_core::{Diagnostic, Key, NodeId, Rect, SemanticRole, Severity, Size};

use crate::audit::ViewportSpec;
use crate::driver::{Agent, HarnessTarget};
use crate::located::{DEFAULT_REPORT_CAP, Located, check_invariants_located, report_json};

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
/// (it becomes the output directory under `zelo-verify/`).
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
        }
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
    /// Directory holding `report.json` and any PNGs.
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

/// `<target>/zelo-verify/<name>`: `$CARGO_TARGET_DIR`, else the workspace
/// `target/` directory this crate was built from.
fn output_dir_for(name: &str) -> PathBuf {
    let base = match std::env::var("CARGO_TARGET_DIR") {
        Ok(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("target"),
    };
    let safe = sanitize(name);
    base.join("zelo-verify").join(if safe.is_empty() {
        "run".to_owned()
    } else {
        safe
    })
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
/// writes `report.json` (and PNGs when enabled) under
/// `<target>/zelo-verify/<name>/`, and returns the aggregated report.
///
/// Checks per cell: located invariants, an accessible name on every
/// focusable/interactive node, Tab reachability without a trap (skipped
/// while a dialog is open, where trapping is correct), and a clean runtime
/// diagnostic list. Artifact writes are best-effort; the returned report
/// carries every issue regardless of disk state.
#[must_use]
pub fn verify_app<T, F>(factory: F, options: &VerifyOptions) -> VerifyReport
where
    T: HarnessTarget,
    F: Fn(&VerifyCell) -> Agent<T>,
{
    let output_dir = output_dir_for(&options.name);
    // Create up front: per-cell PNGs are written during the loop below.
    let _ = std::fs::create_dir_all(&output_dir);
    let mut report = VerifyReport {
        name: options.name.clone(),
        output_dir: output_dir.clone(),
        cells: 0,
        located: Vec::new(),
        diagnostics: Vec::new(),
        cap: options.effective_cap(),
    };

    for cell in &options.cells {
        let mut agent = factory(cell);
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
            continue;
        }
        // Diagnostics clear every frame, so capture them during settling:
        // a report from the mount frame must still fail verification.
        let mut runtime_seen: Vec<Diagnostic> = Vec::new();
        for _ in 0..options.settle_frames {
            agent.frame();
            for diagnostic in agent.target().diagnostics().iter().cloned() {
                if !runtime_seen.iter().any(|seen| seen.same_as(&diagnostic)) {
                    runtime_seen.push(diagnostic);
                }
            }
            if let Some(error) = agent.target().last_error()
                && !runtime_seen.iter().any(|seen| seen.message == error)
            {
                runtime_seen.push(
                    Diagnostic::new("runtime.error", error.to_owned())
                        .with_severity(Severity::Error),
                );
            }
        }
        report.cells += 1;

        if options.write_pngs {
            let stem = format!(
                "{}-{}-{:.1}x",
                sanitize(cell.spec.name),
                if cell.dark { "dark" } else { "light" },
                cell.spec.scale_factor
            );
            let _ = agent.write_png(&output_dir.join(format!("{stem}.png")));
        }

        let viewport = Rect::new(0.0, 0.0, cell.spec.size.width, cell.spec.size.height);
        let located = check_invariants_located(agent.arena(), viewport);
        report.located.extend(located);

        check_names(agent.arena(), &mut report.diagnostics);
        report.diagnostics.extend(runtime_seen);
        check_tab_travel(&mut agent, &mut report.diagnostics);
    }

    let _ = std::fs::create_dir_all(&output_dir);
    let _ = std::fs::write(output_dir.join("report.json"), report.to_json());
    report
}

fn issue(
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

fn check_names(arena: &zelo_core::Arena, out: &mut Vec<Diagnostic>) {
    for (id, node) in arena.iter() {
        let interactive = node.focusable || node.role.is_control();
        if interactive && node.visible && !node.disabled && !has_name(node) {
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

/// Roles whose group members share one Tab stop (mirrors
/// `keyboard/roving.rs::is_roving_role` in the runtime).
fn is_roving_role(role: SemanticRole) -> bool {
    matches!(
        role,
        SemanticRole::Radio
            | SemanticRole::Tab
            | SemanticRole::MenuItem
            | SemanticRole::ListItem
            | SemanticRole::TableRow
            | SemanticRole::TreeItem
    )
}

/// Tab stops in document order, mirroring the runtime's
/// `collect_tab_stops`: roving groups collapse to their active member
/// (checked, else focused, else first), hidden/disabled hold no stops.
fn tab_stops(arena: &zelo_core::Arena) -> Vec<NodeId> {
    let Some(root) = arena.root() else {
        return Vec::new();
    };
    let mut stops = Vec::new();
    let mut active: Vec<((Option<NodeId>, SemanticRole), NodeId)> = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let Some(node) = arena.get(id) else {
            continue;
        };
        if !node.visible || node.disabled {
            continue;
        }
        if node.focusable && !node.bounds.is_empty() {
            if is_roving_role(node.role) {
                let group = (node.parent, node.role);
                let chosen = match active.iter().find(|(g, _)| *g == group) {
                    Some((_, chosen)) => *chosen,
                    None => {
                        let pick = node
                            .parent
                            .and_then(|parent| arena.get(parent))
                            .map(|parent| {
                                parent
                                    .children
                                    .iter()
                                    .copied()
                                    .filter(|member| {
                                        arena.get(*member).is_some_and(|child| {
                                            child.visible
                                                && !child.disabled
                                                && child.role == node.role
                                        })
                                    })
                                    .collect::<Vec<NodeId>>()
                            })
                            .unwrap_or_default();
                        let pick = pick
                            .iter()
                            .copied()
                            .find(|member| {
                                arena.get(*member).is_some_and(|n| n.checked == Some(true))
                            })
                            .or_else(|| pick.iter().copied().find(|m| Some(*m) == arena.focused()))
                            .or_else(|| pick.first().copied())
                            .unwrap_or(id);
                        active.push((group, pick));
                        pick
                    }
                };
                if chosen == id {
                    stops.push(id);
                }
            } else {
                stops.push(id);
            }
        }
        for &child in node.children.iter().rev() {
            stack.push(child);
        }
    }
    stops
}

/// Most Tab stops the press-by-press travel check will walk. Past this,
/// travel is skipped with a `focus.travel_skipped` warning (hidden stops
/// are still condemned); the cap bounds verify time on huge trees, where
/// every press is a full frame.
const MAX_TAB_TRAVEL: usize = 2048;

/// Tab through every stop: all must be reached, and the cycle must not
/// close early (a trap) while a dialog is not open. Focusable nodes in
/// effectively-invisible subtrees are unreachable by construction.
fn check_tab_travel<T: HarnessTarget>(agent: &mut Agent<T>, out: &mut Vec<Diagnostic>) {
    let arena = agent.arena();
    let dialog_open = arena
        .iter()
        .any(|(_, node)| node.visible && node.role == SemanticRole::Dialog);
    if dialog_open {
        return;
    }
    let stops = tab_stops(arena);
    let hidden: Vec<NodeId> = arena
        .iter()
        .filter(|(id, node)| {
            node.focusable
                && node.visible
                && !node.disabled
                && !zelo_core::is_effectively_visible(arena, *id)
        })
        .map(|(id, _)| id)
        .collect();
    // Past the cap the press-by-press cycle check is skipped — loudly:
    // a warning names the skip instead of a silent pass, and the hidden
    // stops below are still reported (they need no presses to condemn).
    let travel = stops.len() <= MAX_TAB_TRAVEL;
    if !travel {
        out.push(issue(
            "focus.travel_skipped",
            Severity::Warning,
            format!(
                "Tab travel skipped for {} focusable controls (cap {MAX_TAB_TRAVEL} presses)",
                stops.len()
            ),
            "verify reachability on a smaller surface (one panel or screen              at a time) when an app exceeds the travel cap",
            arena,
            stops.first().copied(),
        ));
    }

    let mut order: Vec<NodeId> = Vec::new();
    let mut cycle_closed = false;
    if travel {
        let presses = stops.len().saturating_add(2);
        for _ in 0..presses {
            let _ = agent.press_key(Key::Tab);
            let Some(focused) = agent.arena().focused() else {
                break;
            };
            if order.contains(&focused) {
                cycle_closed = true;
                break;
            }
            order.push(focused);
        }
    }

    let arena = agent.arena();
    if cycle_closed && order.len() < stops.len() {
        let first = order.first().copied();
        out.push(issue(
            "focus.trap",
            Severity::Error,
            "Tab cycles before reaching every focusable control".to_owned(),
            "keep Tab cycling through all controls unless a dialog is open; \
             check for a focusable control hidden from traversal",
            arena,
            first,
        ));
    }
    let targets: Vec<NodeId> = if travel {
        stops.iter().chain(hidden.iter()).copied().collect()
    } else {
        hidden.clone()
    };
    for id in &targets {
        if !order.contains(id) {
            out.push(issue(
                "focus.unreachable",
                Severity::Error,
                "focusable control is never reached by Tab".to_owned(),
                "make the control focusable and effectively visible (.visible(..) \
                 on every ancestor) so keyboard users can reach it",
                arena,
                Some(*id),
            ));
        }
    }
}
