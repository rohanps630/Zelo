//! P1-12 / P2-12 / P2-13 regression tests for `verify_app`: runtime
//! diagnostics raised in frames the run drives internally (a resize's
//! settle frames, Tab travel) fail the report, an empty matrix is never
//! clean, and artifact names never collide.

use std::time::Duration;

use zelo::prelude::*;
use zelo_harness::{Agent, VerifyCell, VerifyOptions, ViewportSpec, verify_app};

fn cell(name: &'static str, scale_factor: f32) -> VerifyCell {
    VerifyCell {
        spec: ViewportSpec::new(name, Size::new(360.0, 800.0), scale_factor),
        dark: false,
    }
}

fn one_button_app(theme: &Theme) -> El {
    col()
        .key("root")
        .p(12.0)
        .child(button_auto(theme, "Save", ButtonVariant::Primary, true))
}

fn overflow_timers(cx: &mut Cx<'_>) {
    for index in 0..1100u32 {
        let _ = cx.after(Duration::from_secs(60), index);
    }
}

/// Overflows the timer queue on the first `Resized` event: the overflow
/// flag is consumed by the next frame's `note_timer_overflow`, so the
/// `timer queue full` diagnostic exists on exactly one frame — the one
/// `Agent::resize` settles internally.
struct OverflowOnResize;

impl App for OverflowOnResize {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        one_button_app(&theme)
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        if let AppEvent::Resized { .. } = event {
            overflow_timers(cx);
        }
        Update::None
    }
}

/// Overflows the timer queue once Tab travel has focused the control:
/// `on_tick` runs inside the frames the Tab presses settle, so the
/// diagnostic is raised — and cleared — inside the travel itself.
struct OverflowOnFocus {
    fired: bool,
}

impl App for OverflowOnFocus {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        one_button_app(&theme)
    }

    fn on_tick(&mut self, _dt: f32, cx: &mut Cx<'_>) -> Update {
        if !self.fired && cx.focused_key().is_some() {
            overflow_timers(cx);
            self.fired = true;
        }
        Update::None
    }
}

fn boxed_overflow_on_focus() -> OverflowOnFocus {
    OverflowOnFocus { fired: false }
}

fn report_for<A: App>(
    name: &'static str,
    app: impl Fn() -> A,
    settle_frames: u32,
) -> zelo_harness::VerifyReport {
    verify_app(
        move |cell| Agent::new(Runtime::new(app(), cell.spec.size), 1.0),
        &VerifyOptions::new(name)
            .write_pngs(false)
            .settle_frames(settle_frames)
            .cells(vec![cell("w360", 1.0)]),
    )
}

#[test]
fn verify_captures_error_on_first_resize_frame() {
    let report = report_for("verify-overflow-resize", || OverflowOnResize, 1);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.message.contains("timer queue full")),
        "the resize-frame diagnostic must fail verification: {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.message)
            .collect::<Vec<_>>()
    );
}

#[test]
fn verify_captures_error_that_disappears_before_settle() {
    // The diagnostic exists on one frame only: by the time verifying
    // settles, the runtime's per-frame list is clean again.
    let mut agent = Agent::new(Runtime::new(OverflowOnResize, Size::new(360.0, 800.0)), 1.0);
    agent.begin_diagnostic_capture();
    let _ = agent.resize(Size::new(360.0, 800.0), 1.0);
    let _ = agent.resize(Size::new(360.0, 800.0), 1.0);
    for _ in 0..2 {
        agent.frame();
    }
    assert!(
        agent.target().diagnostics().is_empty(),
        "the transient diagnostic has already cleared from the frame list"
    );
    assert!(
        agent
            .captured_diagnostics()
            .iter()
            .any(|d| d.message.contains("timer queue full")),
        "the capture keeps what the frame list dropped: {:?}",
        agent.captured_diagnostics()
    );
}

#[test]
fn verify_captures_error_during_tab_travel() {
    let report = report_for("verify-overflow-tab", boxed_overflow_on_focus, 1);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.message.contains("timer queue full")),
        "the Tab-travel diagnostic must fail verification: {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.message)
            .collect::<Vec<_>>()
    );
}

/// Duplicate sibling keys: the runtime re-reports the same diagnostic
/// on every frame (sticky), so verification must keep it once.
struct DuplicateKeys;

impl App for DuplicateKeys {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col()
            .key("root")
            .p(12.0)
            .children([text("dup").key("dup"), text("dup").key("dup")])
    }
}

#[test]
fn verify_deduplicates_repeated_diagnostics() {
    let report = report_for("verify-duplicate-keys", || DuplicateKeys, 3);
    let found = report
        .diagnostics
        .iter()
        .filter(|d| d.code == "ZELO-001")
        .count();
    assert_eq!(found, 1, "repeated frames must not duplicate the report");
}

struct CleanApp;

impl App for CleanApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        one_button_app(&theme)
    }
}

#[test]
fn verify_clean_runtime_remains_clean() {
    let report = report_for("verify-clean-runtime", || CleanApp, 2);
    assert!(
        report.is_clean(),
        "a clean runtime must verify clean: {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.message)
            .collect::<Vec<_>>()
    );
}

struct TextOnly;

impl App for TextOnly {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().key("root").p(8.0).child(text("hello"))
    }
}

fn text_report(name: &'static str, cells: Vec<VerifyCell>) -> zelo_harness::VerifyReport {
    verify_app(
        |cell| Agent::new(Runtime::new(TextOnly, cell.spec.size), 1.0),
        &VerifyOptions::new(name)
            .write_pngs(false)
            .settle_frames(1)
            .cells(cells),
    )
}

#[test]
fn empty_verification_matrix_fails() {
    let report = text_report("verify-empty-matrix", vec![]);
    assert!(
        !report.is_clean(),
        "an empty matrix must never verify clean: {}",
        report.to_json()
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "verify.no_cells"),
        "expected verify.no_cells, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn one_valid_cell_succeeds() {
    let report = text_report("verify-one-cell", vec![cell("w360", 1.0)]);
    assert!(
        report.is_clean(),
        "one valid cell must verify clean: {}",
        report.to_json()
    );
    assert_eq!(report.cells, 1);
}

fn png_count(dir: &std::path::Path) -> usize {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "png"))
                .count()
        })
        .unwrap_or(0)
}

#[test]
fn sanitized_cell_names_remain_unique() {
    let report = text_report(
        "verify-name-collision",
        vec![cell("a/b", 1.0), cell("a-b", 1.0)],
    );
    assert_eq!(report.cells, 2);
    assert_eq!(
        png_count(&report.output_dir),
        0,
        "write_pngs(false) writes no PNGs"
    );
    let report = verify_app(
        |cell| Agent::new(Runtime::new(TextOnly, cell.spec.size), 1.0),
        &VerifyOptions::new("verify-name-collision-png")
            .write_pngs(true)
            .settle_frames(1)
            .cells(vec![cell("a/b", 1.0), cell("a-b", 1.0)]),
    );
    assert_eq!(
        png_count(&report.output_dir),
        2,
        "two cells that sanitize alike must still write two PNGs"
    );
}

#[test]
fn close_dpr_values_do_not_overwrite() {
    let report = verify_app(
        |cell| Agent::new(Runtime::new(TextOnly, cell.spec.size), 1.0),
        &VerifyOptions::new("verify-dpr-collision")
            .write_pngs(true)
            .settle_frames(1)
            .cells(vec![cell("w360", 1.04), cell("w360", 1.05)]),
    );
    assert_eq!(report.cells, 2);
    assert_eq!(
        png_count(&report.output_dir),
        2,
        "two close DPRs must not overwrite one PNG"
    );
}

#[test]
fn strict_artifact_mode_reports_write_failure() -> Result<(), Box<dyn std::error::Error>> {
    let options = VerifyOptions::new("verify-strict-artifacts")
        .write_pngs(false)
        .settle_frames(1)
        .cells(vec![cell("w360", 1.0)]);
    let first = verify_app(
        |cell| Agent::new(Runtime::new(TextOnly, cell.spec.size), 1.0),
        &options,
    );
    let dir = first.output_dir.clone();
    // A directory at the PNG's path makes the write fail.
    std::fs::create_dir_all(dir.join("00-w360-light-1.00x.png"))?;
    let strict = verify_app(
        |cell| Agent::new(Runtime::new(TextOnly, cell.spec.size), 1.0),
        &VerifyOptions::new("verify-strict-artifacts")
            .write_pngs(true)
            .strict_artifacts(true)
            .settle_frames(1)
            .cells(vec![cell("w360", 1.0)]),
    );
    assert!(
        strict
            .diagnostics
            .iter()
            .any(|d| d.code == "verify.artifact_failed"),
        "a failed PNG write must be reported in strict mode: {}",
        strict.to_json()
    );
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
