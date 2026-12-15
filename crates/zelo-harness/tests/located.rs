//! D11 located diagnostics: every invariant kind carries a stable
//! `ZELO-017`…`ZELO-022` code, a non-empty fix, and (debug) the construction
//! site of the offending element; `report_json` ranks errors first, then
//! kind, caps entries and counts the omitted.

use zelo_core::{
    Arena, Color, LayoutStyle, Node, NodeId, Overflow, PhaseError, Rect, SemanticRole, Size,
};
use zelo_harness::{InvariantViolation, Located, check_invariants_located, kind_name, report_json};

const VIEWPORT: Rect = Rect::new(0.0, 0.0, 400.0, 300.0);

fn arena_with_root() -> Result<(Arena, NodeId), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        label: Some("Root".to_owned()),
        ..Node::default()
    })?;
    place(&mut arena, root, VIEWPORT)?;
    Ok((arena, root))
}

fn place(arena: &mut Arena, id: NodeId, bounds: Rect) -> Result<(), PhaseError> {
    if let Some(node) = arena.get_mut(id)? {
        node.bounds = bounds;
    }
    Ok(())
}

fn zero_scene() -> Result<Vec<Located>, PhaseError> {
    let (mut arena, root) = arena_with_root()?;
    let button = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        label: Some("Primary".to_owned()),
        ..Node::default()
    })?;
    arena.append_child(root, button)?;
    Ok(check_invariants_located(&arena, VIEWPORT))
}

fn offscreen_scene() -> Result<Vec<Located>, PhaseError> {
    let (mut arena, root) = arena_with_root()?;
    let field = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        focused: true,
        label: Some("Save".to_owned()),
        ..Node::default()
    })?;
    arena.append_child(root, field)?;
    place(&mut arena, field, Rect::new(16.0, 900.0, 120.0, 36.0))?;
    Ok(check_invariants_located(&arena, VIEWPORT))
}

fn overlap_scene() -> Result<Vec<Located>, PhaseError> {
    let (mut arena, root) = arena_with_root()?;
    let first = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        label: Some("Width +".to_owned()),
        ..Node::default()
    })?;
    let second = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        label: Some("Height +".to_owned()),
        ..Node::default()
    })?;
    arena.append_child(root, first)?;
    arena.append_child(root, second)?;
    place(&mut arena, first, Rect::new(16.0, 16.0, 60.0, 32.0))?;
    place(&mut arena, second, Rect::new(40.0, 20.0, 60.0, 32.0))?;
    Ok(check_invariants_located(&arena, VIEWPORT))
}

fn clipped_scene() -> Result<Vec<Located>, PhaseError> {
    let (mut arena, root) = arena_with_root()?;
    let card = arena.insert(Node {
        layout: LayoutStyle {
            overflow: Overflow::Visible,
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let wide = arena.insert(Node::default())?;
    arena.append_child(root, card)?;
    arena.append_child(card, wide)?;
    place(&mut arena, card, Rect::new(0.0, 0.0, 200.0, 100.0))?;
    place(&mut arena, wide, Rect::new(0.0, 0.0, 320.0, 40.0))?;
    Ok(check_invariants_located(&arena, VIEWPORT))
}

fn contrast_scene() -> Result<Vec<Located>, PhaseError> {
    let (mut arena, root) = arena_with_root()?;
    let caption = arena.insert(Node {
        label: Some("Muted caption".to_owned()),
        bg_color: Some(Color::WHITE),
        fg_color: Some(Color::rgb(205, 205, 205)),
        ..Node::default()
    })?;
    arena.append_child(root, caption)?;
    place(&mut arena, caption, Rect::new(16.0, 16.0, 160.0, 24.0))?;
    Ok(check_invariants_located(&arena, VIEWPORT))
}

fn text_overflow_scene() -> Result<Vec<Located>, PhaseError> {
    let (mut arena, root) = arena_with_root()?;
    let text_node = arena.insert(Node {
        label: Some("Caption".to_owned()),
        text: Some("a long caption that does not fit".to_owned()),
        text_size: Size::new(320.0, 20.0),
        ..Node::default()
    })?;
    arena.append_child(root, text_node)?;
    place(&mut arena, text_node, Rect::new(16.0, 16.0, 100.0, 20.0))?;
    Ok(check_invariants_located(&arena, VIEWPORT))
}

type Scene = fn() -> Result<Vec<Located>, PhaseError>;

#[test]
fn every_kind_has_a_stable_code_severity_and_fix() -> Result<(), PhaseError> {
    // (kind, code, severity, scene) — a new violation kind needs a row here
    // and a mapping in located.rs, or its match arm will not compile.
    let scenes: Vec<(&str, &str, &str, Scene)> = vec![
        ("ZeroSizedVisible", "ZELO-017", "warning", zero_scene),
        ("OffscreenFocus", "ZELO-018", "error", offscreen_scene),
        (
            "OverlappingInteractiveTargets",
            "ZELO-019",
            "error",
            overlap_scene,
        ),
        ("ClippedByParent", "ZELO-020", "error", clipped_scene),
        ("LowContrast", "ZELO-021", "warning", contrast_scene),
        ("TextOverflow", "ZELO-022", "warning", text_overflow_scene),
    ];
    for (kind, code, severity, scene) in scenes {
        let located = scene()?;
        let entry = located
            .iter()
            .find(|entry| kind_name(&entry.violation) == kind);
        assert!(
            entry.is_some(),
            "{kind} scene produced a violation: {located:?}"
        );
        let Some(entry) = entry else {
            continue;
        };
        assert_eq!(entry.diagnostic.code, code, "{kind} code");
        assert_eq!(
            entry.diagnostic.severity.as_str(),
            severity,
            "{kind} severity"
        );
        assert!(!entry.diagnostic.message.is_empty(), "{kind} message");
        let fix = entry.diagnostic.fix.as_deref().unwrap_or_default();
        assert!(!fix.is_empty(), "{kind} needs a non-empty fix");
        assert!(entry.diagnostic.node.is_some(), "{kind} names its node");
    }
    Ok(())
}

fn fake(violation: InvariantViolation, code: &'static str, severity: &str) -> Located {
    use zelo_core::Severity;
    let severity = match severity {
        "warning" => Severity::Warning,
        _ => Severity::Error,
    };
    Located {
        violation,
        diagnostic: zelo_core::Diagnostic::new(code, "message")
            .with_severity(severity)
            .with_fix("fix"),
    }
}

fn code_at(json: &str, code: &str) -> usize {
    json.find(&format!("\"code\": \"{code}\""))
        .unwrap_or(usize::MAX)
}

#[test]
fn report_ranks_errors_before_warnings_then_by_kind() {
    let located = vec![
        fake(
            InvariantViolation::LowContrast {
                label: None,
                ratio: 1.0,
                min_required: 4.5,
            },
            "ZELO-021",
            "warning",
        ),
        fake(
            InvariantViolation::OffscreenFocus {
                label: None,
                bounds: Rect::ZERO,
            },
            "ZELO-018",
            "error",
        ),
        fake(
            InvariantViolation::ClippedByParent {
                child_label: None,
                parent_label: None,
                overflow_px: 3.0,
            },
            "ZELO-020",
            "error",
        ),
    ];
    let json = report_json(&located, 0);
    // Errors first (ClippedByParent < OffscreenFocus by kind), warning last.
    assert!(
        code_at(&json, "ZELO-020") < code_at(&json, "ZELO-018"),
        "{json}"
    );
    assert!(
        code_at(&json, "ZELO-018") < code_at(&json, "ZELO-021"),
        "{json}"
    );
    assert!(json.contains("\"omitted\": 0"), "{json}");
    assert!(json.contains("\"total\": 3"), "{json}");
}

#[test]
fn report_caps_entries_and_counts_the_omitted() {
    let located: Vec<Located> = (0..5)
        .map(|_| {
            fake(
                InvariantViolation::LowContrast {
                    label: None,
                    ratio: 1.0,
                    min_required: 4.5,
                },
                "ZELO-021",
                "warning",
            )
        })
        .collect();
    let json = report_json(&located, 2);
    assert_eq!(json.matches("\"code\":").count(), 2, "{json}");
    assert!(json.contains("\"omitted\": 3"), "{json}");
    assert!(json.contains("\"total\": 5"), "{json}");
}

#[cfg(debug_assertions)]
#[test]
fn a_deliberately_clipped_child_reports_its_construction_site() -> Result<(), PhaseError> {
    use zelo_kit::{col, text};

    let mut arena = Arena::new();
    let before = line!();
    let plan = col()
        .key("root")
        .w(100.0)
        .h(100.0)
        .overflow(Overflow::Visible)
        .child(text("wide child text").key("child").w(300.0).h(20.0))
        .into_plan();
    let after = line!();
    let root = plan.mount(&mut arena)?;
    let child = arena
        .get(root)
        .and_then(|node| node.children.first().copied())
        .ok_or(PhaseError::CycleOrDepthLimit)?;
    place(&mut arena, root, Rect::new(0.0, 0.0, 100.0, 100.0))?;
    place(&mut arena, child, Rect::new(0.0, 0.0, 300.0, 20.0))?;

    let located = check_invariants_located(&arena, VIEWPORT);
    let entry = located
        .iter()
        .find(|entry| matches!(entry.violation, InvariantViolation::ClippedByParent { .. }));
    assert!(
        entry.is_some(),
        "the clipped child is reported: {located:?}"
    );
    let Some(entry) = entry else {
        return Ok(());
    };
    let Some(at) = entry.diagnostic.at else {
        assert!(
            entry.diagnostic.at.is_some(),
            "debug builds stamp the construction site"
        );
        return Ok(());
    };
    assert!(
        at.file().ends_with("located.rs"),
        "site is this test file: {}:{}",
        at.file(),
        at.line()
    );
    assert!(
        (before..=after).contains(&at.line()),
        "site line {} within the build block {before}..={after}",
        at.line()
    );
    let fix = entry.diagnostic.fix.as_deref().unwrap_or_default();
    assert!(fix.contains("declared at"), "fix names the site: {fix}");
    Ok(())
}
