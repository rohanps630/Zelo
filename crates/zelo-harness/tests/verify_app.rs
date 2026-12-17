//! D12 seeded-defect self-test: a clean app passes one-call verification;
//! an app with one defect per check fails with exactly those codes —
//! `a11y.missing_name`, `ZELO-020` (clipped), `ZELO-021` (contrast),
//! `focus.unreachable`, and the runtime's `ZELO-001` (duplicate key).

use zelo::prelude::*;
use zelo_harness::{Agent, VerifyCell, VerifyOptions, ViewportSpec, verify_app};

fn cell(name: &'static str, width: f32, scale_factor: f32, dark: bool) -> VerifyCell {
    VerifyCell {
        spec: ViewportSpec::new(name, Size::new(width, 800.0), scale_factor),
        dark,
    }
}

struct CleanApp {
    name: TextEdit,
}

impl CleanApp {
    fn new() -> Self {
        Self {
            name: TextEdit::single_line().with_label("Name"),
        }
    }
}

impl App for CleanApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        col().key("root").p(12.0).gap(8.0).children([
            text("Settings").font_size(theme.font_lg).fg(theme.text),
            self.name.view_auto(&theme, true).w(280.0),
            button_auto(&theme, "Save", ButtonVariant::Primary, true),
        ])
    }
}

#[test]
fn a_clean_app_passes() {
    let report = verify_app(
        |cell| {
            Agent::new(
                Runtime::new(CleanApp::new(), cell.spec.size),
                cell.spec.scale_factor,
            )
        },
        &VerifyOptions::new("verify-clean")
            .write_pngs(false)
            .cells(vec![
                cell("w360", 360.0, 1.0, false),
                cell("w800", 800.0, 2.0, true),
            ]),
    );
    assert_eq!(report.cells, 2);
    assert!(
        report.is_clean(),
        "{}",
        report.assert_clean().err().unwrap_or_default()
    );
    assert!(report.to_json().contains("\"clean\": true"));
}

struct SeededApp;

impl App for SeededApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        col().key("root").p(8.0).gap(8.0).children([
            // No accessible name.
            button_auto(&theme, "", ButtonVariant::Primary, true),
            // Child wider than its visible-overflow parent.
            col()
                .key("clipbox")
                .w(100.0)
                .h(40.0)
                .child(text("wide").w(300.0)),
            // Contrast below the floor.
            text("caption")
                .fg(Color::rgb(205, 205, 205))
                .bg(Color::WHITE),
            // Focusable, but inside an invisible subtree: Tab skips it.
            col().visible(false).child(button_auto(
                &theme,
                "Hidden",
                ButtonVariant::Secondary,
                true,
            )),
            // Duplicate sibling keys: a runtime diagnostic (ZELO-001).
            col()
                .key("dups")
                .children([text("dup").key("dup"), text("dup").key("dup")]),
        ])
    }
}

#[test]
fn a_seeded_defect_app_fails_with_one_code_per_check() {
    let report = verify_app(
        |cell| {
            Agent::new(
                Runtime::new(SeededApp, cell.spec.size),
                cell.spec.scale_factor,
            )
        },
        &VerifyOptions::new("verify-seeded")
            .write_pngs(false)
            .cells(vec![cell("w800", 800.0, 1.0, true)]),
    );
    assert!(!report.is_clean());

    let located_codes: Vec<&str> = report
        .located
        .iter()
        .map(|entry| entry.diagnostic.code)
        .collect();
    let other_codes: Vec<&str> = report.diagnostics.iter().map(|entry| entry.code).collect();
    assert!(
        located_codes.contains(&"ZELO-020"),
        "clipped child: {located_codes:?}"
    );
    assert!(
        located_codes.contains(&"ZELO-021"),
        "low contrast: {located_codes:?}"
    );
    assert!(
        other_codes.contains(&"a11y.missing_name"),
        "unnamed button: {other_codes:?}"
    );
    assert!(
        other_codes.contains(&"focus.unreachable") || other_codes.contains(&"focus.trap"),
        "tab reachability: {other_codes:?}"
    );
    assert!(
        other_codes.contains(&"ZELO-001"),
        "duplicate key runtime diagnostic: {other_codes:?}"
    );

    let message = report.assert_clean().err().unwrap_or_default();
    assert!(
        message.contains("ZELO-020"),
        "assert_clean names issues: {message}"
    );
}

#[test]
fn one_run_writes_report_and_png_artifacts() -> Result<(), Box<dyn std::error::Error>> {
    // A clean run directory: an earlier run's PNGs (old stem format)
    // must not be counted as this run's artifacts.
    let probe = verify_app(
        |cell| {
            Agent::new(
                Runtime::new(CleanApp::new(), cell.spec.size),
                cell.spec.scale_factor,
            )
        },
        &VerifyOptions::new("verify-png")
            .write_pngs(false)
            .cells(vec![cell("w360", 360.0, 1.0, false)]),
    );
    for entry in std::fs::read_dir(&probe.output_dir)?.flatten() {
        if entry.path().extension().is_some_and(|ext| ext == "png") {
            std::fs::remove_file(entry.path())?;
        }
    }
    let report = verify_app(
        |cell| {
            Agent::new(
                Runtime::new(CleanApp::new(), cell.spec.size),
                cell.spec.scale_factor,
            )
        },
        &VerifyOptions::new("verify-png")
            .write_pngs(true)
            .cells(vec![cell("w360", 360.0, 1.0, false)]),
    );
    assert!(report.is_clean());
    assert!(
        report.output_dir.join("report.json").exists(),
        "report.json written under {}",
        report.output_dir.display()
    );
    let pngs = std::fs::read_dir(&report.output_dir)?
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "png"))
        .count();
    assert_eq!(pngs, 1, "one PNG for the one cell");
    Ok(())
}
