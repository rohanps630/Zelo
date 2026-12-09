//! `Agent::audit_viewports`: PNG + JSON sidecars per viewport, clean on a
//! valid UI, and violations surfaced (not swallowed) on a broken one.

use std::path::{Path, PathBuf};

use zelo_core::{
    Arena, Color, Edges, FlexDirection, FramePhase, Key, LayoutStyle, Modifiers, Node, NodeId,
    Point, SemanticRole, Size, compute_layout,
};
use zelo_cpu::SurfaceBuffer;
use zelo_harness::{
    Agent, HarnessTarget, HeadlessSession, InvariantViolation, SnapshotReport, ViewportSpec,
};

/// Minimal scripted target: a hand-built arena laid out and painted through
/// the real CPU pipeline on every resize.
struct FakeApp {
    arena: Arena,
    root: NodeId,
    session: HeadlessSession,
    size: Size,
    dirty: bool,
}

impl FakeApp {
    fn relayout_session(&mut self, size: Size, scale_factor: f32) {
        self.size = size;
        self.session = HeadlessSession::new(size, scale_factor.max(1.0));
        self.dirty = true;
    }
}

impl HarnessTarget for FakeApp {
    fn pointer_move(&mut self, _position: Point) {}
    fn pointer_down(&mut self, _position: Point) {}
    fn pointer_up(&mut self, _position: Point) {}
    fn scroll(&mut self, _delta_x: f32, _delta_y: f32) {}
    fn key(&mut self, _key: Key, _modifiers: Modifiers) {}
    fn text(&mut self, _text: &str) {}

    fn resize(&mut self, size: Size, scale_factor: f32) {
        self.relayout_session(size, scale_factor);
    }

    fn set_scale_factor(&mut self, scale_factor: f32) {
        let size = self.size;
        self.relayout_session(size, scale_factor);
    }

    fn frame(&mut self) -> bool {
        if !self.dirty {
            return false;
        }
        if self.arena.phase() == FramePhase::PaintReadOnly {
            let _ = self.arena.transition_phase(FramePhase::InputMutation);
        }
        if self
            .arena
            .transition_phase(FramePhase::LayoutFlush)
            .is_err()
        {
            return false;
        }
        if compute_layout(&mut self.arena, self.root, self.size).is_err() {
            return false;
        }
        let _ = self.arena.transition_phase(FramePhase::PaintReadOnly);
        self.session
            .render_arena(&self.arena, self.root, Color::rgb(16, 17, 20));
        self.dirty = false;
        true
    }

    fn arena(&self) -> &Arena {
        &self.arena
    }

    fn surface(&self) -> &SurfaceBuffer {
        self.session.renderer().surface()
    }

    fn settle(&mut self) {
        self.dirty = false;
    }
}

fn fake_app(button_width: f32) -> Result<FakeApp, Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        label: Some("Root".to_owned()),
        layout: LayoutStyle {
            direction: FlexDirection::Column,
            padding: Edges::all(16.0),
            gap: 8.0,
            ..LayoutStyle::default()
        },
        bg_color: Some(Color::rgb(24, 26, 32)),
        ..Node::default()
    })?;
    let button = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        label: Some("Save".to_owned()),
        text: Some("Save".to_owned()),
        bg_color: Some(Color::rgb(24, 72, 168)),
        fg_color: Some(Color::WHITE),
        radius: 8.0,
        layout: LayoutStyle {
            width: Some(button_width),
            height: Some(40.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    arena.append_child(root, button)?;
    let caption = arena.insert(Node {
        label: Some("Ready".to_owned()),
        text: Some("Ready".to_owned()),
        fg_color: Some(Color::rgb(230, 232, 236)),
        layout: LayoutStyle {
            width: Some(160.0),
            height: Some(20.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    arena.append_child(root, caption)?;

    let size = Size::new(320.0, 200.0);
    Ok(FakeApp {
        arena,
        root,
        session: HeadlessSession::new(size, 1.0),
        size,
        dirty: true,
    })
}

fn temp_out_dir(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("zelo-audit-test-{}-{tag}", std::process::id()))
}

fn png_dimensions(path: &Path) -> Result<(u32, u32), Box<dyn std::error::Error>> {
    let file = std::fs::File::open(path)?;
    let decoder = png::Decoder::new(file);
    let mut reader = decoder.read_info()?;
    let _ = reader.next_frame(&mut Vec::new());
    Ok((reader.info().width, reader.info().height))
}

#[test]
fn audit_viewports_writes_png_and_json_per_viewport_and_reports_clean()
-> Result<(), Box<dyn std::error::Error>> {
    // The STANDARD preset is the documented starting sweep.
    assert_eq!(ViewportSpec::STANDARD.len(), 2);
    assert_eq!(ViewportSpec::DESKTOP.name, "desktop");
    assert_eq!(ViewportSpec::DESKTOP.size, Size::new(1100.0, 740.0));
    assert_eq!(ViewportSpec::DESKTOP.scale_factor, 2.0);
    assert_eq!(ViewportSpec::COMPACT.name, "compact");
    assert_eq!(ViewportSpec::COMPACT.size, Size::new(360.0, 640.0));
    assert_eq!(ViewportSpec::COMPACT.scale_factor, 2.0);

    let out_dir = temp_out_dir("clean");
    let _ = std::fs::remove_dir_all(&out_dir);

    let viewports = [
        ViewportSpec::new("main", Size::new(320.0, 200.0), 1.0),
        ViewportSpec::new("retina", Size::new(200.0, 160.0), 2.0),
    ];
    let mut agent = Agent::new(fake_app(120.0)?, 1.0);
    let reports = agent.audit_viewports("home", &out_dir, &viewports)?;

    assert_eq!(reports.len(), viewports.len());
    let expected_px: [(u32, u32); 2] = [(320, 200), (400, 320)];
    for (report, spec) in reports.iter().zip(viewports.iter()) {
        assert!(report.is_clean(), "{report:?}");
        assert_eq!(report.violation_count, 0);
        assert!(report.violations.is_empty());
        assert_eq!(report.state_name, "home");
        assert_eq!(report.viewport_name, spec.name);
        assert_eq!(report.size, spec.size);
        assert_eq!(report.scale_factor, spec.scale_factor);
        assert_eq!(
            report.png_path,
            out_dir.join(format!("home-{}.png", spec.name))
        );
        assert_eq!(
            report.json_path,
            out_dir.join(format!("home-{}.json", spec.name))
        );

        let png_bytes = std::fs::read(&report.png_path)?;
        assert!(
            png_bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]),
            "valid PNG signature at {:?}",
            report.png_path
        );
        let want = expected_px[if spec.name == "main" { 0 } else { 1 }];
        assert_eq!(png_dimensions(&report.png_path)?, want);

        let json_text = std::fs::read_to_string(&report.json_path)?;
        let value: serde_json::Value = serde_json::from_str(&json_text)?;
        assert_eq!(value["state_name"], "home");
        assert_eq!(value["viewport_name"], spec.name);
        assert_eq!(value["violation_count"], 0);
        let Some(tree) = value["semantic_tree"].as_array() else {
            return Err("semantic tree is a JSON array".into());
        };
        assert!(tree.len() >= 3, "root, button, caption: {tree:?}");
        assert!(
            json_text.contains("\"Save\""),
            "json carries labels: {json_text}"
        );

        // The sidecar must round-trip into a SnapshotReport.
        let parsed: SnapshotReport = serde_json::from_str(&json_text)?;
        assert_eq!(parsed, *report);
        assert!(parsed.is_clean());
    }

    let _ = std::fs::remove_dir_all(&out_dir);
    Ok(())
}

#[test]
fn audit_viewports_surfaces_violations_on_a_broken_ui() -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = temp_out_dir("broken");
    let _ = std::fs::remove_dir_all(&out_dir);

    // A 400px-wide button in a 200px viewport clips past its parent.
    let viewports = [ViewportSpec::new("tiny", Size::new(200.0, 140.0), 1.0)];
    let mut agent = Agent::new(fake_app(400.0)?, 1.0);
    let reports = agent.audit_viewports("home", &out_dir, &viewports)?;

    assert_eq!(reports.len(), 1);
    let report = &reports[0];
    assert!(!report.is_clean(), "{report:?}");
    assert_eq!(report.violation_count, report.violations.len());
    assert!(
        report
            .violations
            .iter()
            .any(|v| matches!(v, InvariantViolation::ClippedByParent { .. })),
        "clipped button is reported: {:?}",
        report.violations
    );

    // Broken UI still gets its PNG and a JSON sidecar naming the violation.
    assert!(report.png_path.exists());
    let json_text = std::fs::read_to_string(&report.json_path)?;
    assert!(json_text.contains("ClippedByParent"), "json: {json_text}");
    let parsed: SnapshotReport = serde_json::from_str(&json_text)?;
    assert!(!parsed.is_clean());
    assert_eq!(parsed.violations, report.violations);

    let _ = std::fs::remove_dir_all(&out_dir);
    Ok(())
}
