//! Seeded-defect tests: every invariant kind must fire when it is broken.
//!
//! Each test breaks exactly one rule, asserts the violation is reported, then
//! repairs the scene and asserts the frame is clean again — so disabling any one
//! check fails a test instead of passing silently.

use zelo_core::{
    Arena, Color, LayoutStyle, Node, NodeId, Overflow, PhaseError, Rect, SemanticRole,
};
use zelo_harness::{InvariantViolation, check_invariants};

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

fn violations(arena: &Arena) -> Vec<InvariantViolation> {
    check_invariants(arena, VIEWPORT)
}

fn reports(arena: &Arena, kind: impl Fn(&InvariantViolation) -> bool) -> bool {
    violations(arena).iter().any(kind)
}

#[test]
fn a_visible_control_with_no_size_is_reported() -> Result<(), PhaseError> {
    let (mut arena, root) = arena_with_root()?;
    let button = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        label: Some("Primary".to_owned()),
        ..Node::default()
    })?;
    arena.append_child(root, button)?;
    assert!(
        reports(&arena, |v| matches!(
            v,
            InvariantViolation::ZeroSizedVisible { .. }
        )),
        "a zero-sized button is reported"
    );

    place(&mut arena, button, Rect::new(16.0, 16.0, 120.0, 36.0))?;
    assert!(violations(&arena).is_empty(), "{:?}", violations(&arena));
    Ok(())
}

#[test]
fn focus_outside_the_viewport_is_reported() -> Result<(), PhaseError> {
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
    assert!(
        reports(&arena, |v| matches!(
            v,
            InvariantViolation::OffscreenFocus { .. }
        )),
        "focus below the viewport is reported"
    );

    place(&mut arena, field, Rect::new(16.0, 16.0, 120.0, 36.0))?;
    assert!(violations(&arena).is_empty(), "{:?}", violations(&arena));
    Ok(())
}

#[test]
fn sibling_controls_that_overlap_are_reported() -> Result<(), PhaseError> {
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
    assert!(
        reports(&arena, |v| matches!(
            v,
            InvariantViolation::OverlappingInteractiveTargets { .. }
        )),
        "two same-parent controls sharing pixels are reported"
    );

    place(&mut arena, second, Rect::new(96.0, 16.0, 60.0, 32.0))?;
    assert!(violations(&arena).is_empty(), "{:?}", violations(&arena));
    Ok(())
}

#[test]
fn content_past_a_visible_parent_is_reported() -> Result<(), PhaseError> {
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
    assert!(
        reports(&arena, |v| matches!(
            v,
            InvariantViolation::ClippedByParent { .. }
        )),
        "content overflowing a non-clipping parent is reported"
    );

    place(&mut arena, wide, Rect::new(0.0, 0.0, 180.0, 40.0))?;
    assert!(violations(&arena).is_empty(), "{:?}", violations(&arena));
    Ok(())
}

#[test]
fn text_below_the_contrast_floor_is_reported() -> Result<(), PhaseError> {
    let (mut arena, root) = arena_with_root()?;
    let caption = arena.insert(Node {
        label: Some("Muted caption".to_owned()),
        bg_color: Some(Color::WHITE),
        fg_color: Some(Color::rgb(205, 205, 205)),
        ..Node::default()
    })?;
    arena.append_child(root, caption)?;
    place(&mut arena, caption, Rect::new(16.0, 16.0, 160.0, 24.0))?;
    let found = violations(&arena);
    assert!(
        found.iter().any(|v| matches!(
            v,
            InvariantViolation::LowContrast { min_required, .. } if *min_required == 4.5
        )),
        "a 1.5:1 caption is reported: {found:?}"
    );

    if let Some(node) = arena.get_mut(caption)? {
        node.fg_color = Some(Color::rgb(20, 20, 20));
    }
    assert!(violations(&arena).is_empty(), "{:?}", violations(&arena));
    Ok(())
}
