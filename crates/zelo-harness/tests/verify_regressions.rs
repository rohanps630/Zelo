//! Regression tests for the verify_app review leftovers: a failed cell
//! resize must fail loudly (not silently check at the wrong viewport),
//! and Tab travel must cover apps with more than 254 stops — with an
//! explicit warning, never a silent skip, past the travel cap.

use zelo::prelude::*;
use zelo_core::Severity;
use zelo_harness::{Agent, VerifyCell, VerifyOptions, ViewportSpec, verify_app};

fn cell(name: &'static str, scale_factor: f32) -> VerifyCell {
    VerifyCell {
        spec: ViewportSpec::new(name, Size::new(360.0, 800.0), scale_factor),
        dark: false,
    }
}

struct OneButton;

impl App for OneButton {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        col()
            .key("root")
            .p(12.0)
            .child(button_auto(&theme, "Save", ButtonVariant::Primary, true))
    }
}

#[test]
fn a_failed_cell_resize_fails_the_report() {
    // The factory builds at 1.0x; the cell asks for an invalid 0.0x, so
    // the per-cell resize is the failing operation.
    let report = verify_app(
        |cell| Agent::new(Runtime::new(OneButton, cell.spec.size), 1.0),
        &VerifyOptions::new("verify-resize-fails")
            .write_pngs(false)
            .settle_frames(1)
            .cells(vec![cell("bad-scale", 0.0)]),
    );
    assert!(
        !report.is_clean(),
        "an invalid cell scale must not verify clean: {}",
        report.to_json()
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "verify.resize_failed"),
        "expected a verify.resize_failed diagnostic, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
}

/// `visible` labelled buttons plus one focusable button inside an
/// invisible subtree (unreachable by Tab by construction).
struct ManyButtons {
    visible: usize,
}

impl App for ManyButtons {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        let mut buttons: Vec<El> = (0..self.visible)
            .map(|i| button_auto(&theme, format!("B{i}"), ButtonVariant::Secondary, true).w(200.0))
            .collect();
        buttons.push(
            col()
                .visible(false)
                .child(button_auto(&theme, "Hidden", ButtonVariant::Secondary, true).w(200.0)),
        );
        col().key("root").p(4.0).children(buttons)
    }
}

fn many_button_report(name: &str, visible: usize) -> zelo_harness::VerifyReport {
    verify_app(
        |cell| Agent::new(Runtime::new(ManyButtons { visible }, cell.spec.size), 1.0),
        &VerifyOptions::new(name)
            .write_pngs(false)
            .settle_frames(1)
            .cells(vec![cell("w360", 1.0)]),
    )
}

#[test]
fn tab_travel_covers_more_than_254_stops() {
    // 260 visible stops sat above the old silent 254 skip, so the hidden
    // unreachable control went unreported.
    let report = many_button_report("verify-many-stops", 260);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "focus.unreachable"),
        "expected the hidden control to be reported unreachable, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
    assert!(
        !report.diagnostics.iter().any(|d| d.code == "focus.trap"),
        "a flat button list must not read as a Tab trap: {}",
        report.to_json()
    );
}

#[test]
fn tab_travel_past_the_cap_warns_instead_of_skipping_silently() {
    // Past the travel cap the cycle check is skipped, but loudly: a
    // warning names the skip, and the hidden control is still reported.
    let report = many_button_report("verify-huge-stops", 2050);
    let skipped: Vec<_> = report
        .diagnostics
        .iter()
        .filter(|d| d.code == "focus.travel_skipped")
        .collect();
    assert_eq!(
        skipped.len(),
        1,
        "expected one travel-skipped warning: {report:?}"
    );
    assert_eq!(skipped[0].severity, Severity::Warning);
    // The fix line is shown by `report.json`, `Diagnostic::line()` and the
    // CLI: an accidental run of spaces is a broken sentence for users.
    let fix = skipped[0].fix.as_deref().unwrap_or_default();
    assert!(
        !fix.contains("  ") && !fix.trim().is_empty(),
        "the skip fix line must be clean prose, got {fix:?}"
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "focus.unreachable"),
        "hidden control must still be reported past the cap"
    );
}
