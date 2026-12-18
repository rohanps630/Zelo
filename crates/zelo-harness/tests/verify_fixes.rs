//! F11/F17/F19 verification regression tests using a minimal fake target.

use zelo_core::{Arena, Diagnostic, Key, Modifiers, Node, Point, Rect, SemanticRole, Size};
use zelo_cpu::SurfaceBuffer;
use zelo_harness::audit::ViewportSpec;
use zelo_harness::verify::{VerifyCell, VerifyOptions, verify_app};
use zelo_harness::{Agent, HarnessTarget};

struct FakeTarget {
    arena: Arena,
    surface: SurfaceBuffer,
    stuck_on_tab: bool,
    stuck_after_resize: bool,
    stuck: bool,
    emit_resize_diag: bool,
    diagnostics: Vec<Diagnostic>,
}

impl FakeTarget {
    fn base(arena: Arena) -> Self {
        Self {
            arena,
            surface: SurfaceBuffer::new(4, 4),
            stuck_on_tab: false,
            stuck_after_resize: false,
            stuck: false,
            emit_resize_diag: false,
            diagnostics: Vec::new(),
        }
    }

    fn new() -> Self {
        let mut arena = Arena::new();
        let _ = arena.insert(Node {
            bounds: Rect::new(0.0, 0.0, 400.0, 400.0),
            ..Node::default()
        });
        Self::base(arena)
    }

    fn with_stop() -> Self {
        let mut target = Self::new();
        if let Ok(child) = target.arena.insert(Node {
            bounds: Rect::new(10.0, 10.0, 80.0, 30.0),
            focusable: true,
            role: SemanticRole::Button,
            label: Some("Go".to_owned()),
            ..Node::default()
        }) && let Some(root) = target.arena.root()
        {
            let _ = target.arena.append_child(root, child);
        }
        target
    }

    fn with_disabled_descendant() -> Self {
        let mut arena = Arena::new();
        let Ok(root) = arena.insert(Node {
            bounds: Rect::new(0.0, 0.0, 400.0, 400.0),
            ..Node::default()
        }) else {
            return Self::new();
        };
        let Ok(container) = arena.insert(Node {
            bounds: Rect::new(0.0, 0.0, 400.0, 400.0),
            disabled: true,
            role: SemanticRole::Group,
            label: Some("Locked".to_owned()),
            ..Node::default()
        }) else {
            return Self::new();
        };
        let Ok(child) = arena.insert(Node {
            bounds: Rect::new(10.0, 10.0, 100.0, 30.0),
            focusable: true,
            role: SemanticRole::Button,
            label: Some("Save".to_owned()),
            ..Node::default()
        }) else {
            return Self::new();
        };
        let _ = arena.append_child(container, child);
        let _ = arena.append_child(root, container);
        Self::base(arena)
    }
}

impl HarnessTarget for FakeTarget {
    fn pointer_move(&mut self, _position: Point) {}
    fn pointer_down(&mut self, _position: Point) {}
    fn pointer_up(&mut self, _position: Point) {}
    fn scroll(&mut self, _delta_x: f32, _delta_y: f32) {}
    fn key(&mut self, key: Key, _modifiers: Modifiers) {
        if key == Key::Tab && self.stuck_on_tab {
            self.stuck = true;
        }
    }
    fn text(&mut self, _text: &str) {}
    fn resize(&mut self, _size: Size, _scale_factor: f32) {
        if self.stuck_after_resize {
            self.stuck = true;
        }
    }
    fn set_scale_factor(&mut self, _scale_factor: f32) {}
    fn frame(&mut self) -> bool {
        self.stuck
    }
    fn arena(&self) -> &Arena {
        &self.arena
    }
    fn surface(&self) -> &SurfaceBuffer {
        &self.surface
    }
    fn settle(&mut self) {}
    fn diagnostics(&self) -> &[Diagnostic] {
        if self.emit_resize_diag {
            &self.diagnostics
        } else {
            &[]
        }
    }
}

fn one_cell() -> Vec<VerifyCell> {
    vec![VerifyCell {
        spec: ViewportSpec::new("w400", Size::new(400.0, 400.0), 1.0),
        dark: false,
    }]
}

fn options(name: &str) -> VerifyOptions {
    VerifyOptions {
        name: name.to_owned(),
        write_pngs: false,
        cells: one_cell(),
        ..VerifyOptions::new(name)
    }
}

#[test]
fn resize_timeout_preserves_captured_diagnostics() {
    let report = verify_app(
        |_cell| {
            let mut target = FakeTarget::new();
            target.stuck_after_resize = true;
            target.emit_resize_diag = true;
            target.diagnostics = vec![Diagnostic::new(
                "fake.resize_diag",
                "diagnostic raised during resize settle",
            )];
            Agent::new(target, 1.0)
        },
        &options("f11-resize"),
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|diag| diag.code == "fake.resize_diag"),
        "captured diagnostics survive a failed resize: {:?}",
        report.diagnostics
    );
}

#[test]
fn tab_timeout_cannot_pass_focus_verification() {
    let report = verify_app(
        |_cell| {
            let mut target = FakeTarget::with_stop();
            target.stuck_on_tab = true;
            Agent::new(target, 1.0)
        },
        &options("f11-tab"),
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|diag| diag.code == "focus.tab_failed"),
        "a Tab timeout must be reported as a verification failure: {:?}",
        report.diagnostics
    );
    assert!(!report.is_clean());
}

#[test]
fn tab_timeout_does_not_report_unvisited_controls_as_unreachable() {
    let report = verify_app(
        |_cell| {
            let mut target = FakeTarget::with_stop();
            target.stuck_on_tab = true;
            Agent::new(target, 1.0)
        },
        &options("v07-tab-abort"),
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|diag| diag.code == "focus.tab_failed"),
        "the aborted traversal is still a failure: {:?}",
        report.diagnostics
    );
    assert!(
        !report
            .diagnostics
            .iter()
            .any(|diag| diag.code == "focus.unreachable"),
        "an aborted traversal establishes no reachability conclusions: {:?}",
        report.diagnostics
    );
}

#[test]
fn disabled_descendant_is_not_reported_unreachable() {
    let report = verify_app(
        |_cell| Agent::new(FakeTarget::with_disabled_descendant(), 1.0),
        &options("f17-disabled"),
    );
    assert!(
        !report
            .diagnostics
            .iter()
            .any(|diag| diag.code == "focus.unreachable"),
        "disabled descendant must not be reported unreachable: {:?}",
        report.diagnostics
    );
}

#[test]
fn artifact_run_names_are_confined_and_unique() {
    let names = ["..", "../escape", "a/b", "a-b"];
    let mut dirs = Vec::new();
    for name in names {
        let report = verify_app(|_cell| Agent::new(FakeTarget::new(), 1.0), &options(name));
        let parent = report
            .output_dir
            .parent()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned());
        assert_eq!(
            parent.as_deref(),
            Some("zelo-verify"),
            "run directory must stay under zelo-verify: {:?}",
            report.output_dir
        );
        dirs.push(report.output_dir);
    }
    let unique: std::collections::HashSet<_> = dirs.iter().collect();
    assert_eq!(
        unique.len(),
        dirs.len(),
        "distinct names get distinct dirs: {dirs:?}"
    );
}
