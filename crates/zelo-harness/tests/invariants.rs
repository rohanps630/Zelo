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

#[test]
fn contrast_resolves_the_effective_ancestor_background() -> Result<(), PhaseError> {
    // The dominant real pattern this used to miss: bare muted text (fg only,
    // no bg) inside a card. The card's fill must be found by walking up.
    let (mut arena, root) = arena_with_root()?;
    let card = arena.insert(Node {
        label: Some("Card".to_owned()),
        bg_color: Some(Color::WHITE),
        ..Node::default()
    })?;
    arena.append_child(root, card)?;
    place(&mut arena, card, Rect::new(0.0, 0.0, 200.0, 100.0))?;
    let caption = arena.insert(Node {
        label: Some("Bare caption".to_owned()),
        fg_color: Some(Color::rgb(205, 205, 205)),
        ..Node::default()
    })?;
    arena.append_child(card, caption)?;
    place(&mut arena, caption, Rect::new(8.0, 8.0, 160.0, 24.0))?;
    assert!(
        reports(&arena, |v| matches!(
            v,
            InvariantViolation::LowContrast { .. }
        )),
        "fg-only text on an ancestor's white card is reported"
    );

    // Translucent card over a white root composites to a light backdrop:
    // near-black text still passes, near-white text still fails (not skipped).
    if let Some(node) = arena.get_mut(card)? {
        node.bg_color = Some(Color::rgba(40, 40, 40, 128));
    }
    if let Some(node) = arena.get_mut(root)? {
        node.bg_color = Some(Color::WHITE);
    }
    if let Some(node) = arena.get_mut(caption)? {
        node.fg_color = Some(Color::WHITE);
    }
    assert!(
        reports(&arena, |v| matches!(
            v,
            InvariantViolation::LowContrast { .. }
        )),
        "white text on a translucent-dark-over-white backdrop is reported"
    );
    Ok(())
}

#[test]
fn large_text_uses_the_relaxed_three_to_one_floor() -> Result<(), PhaseError> {
    let (mut arena, root) = arena_with_root()?;
    // ~3.4:1 grey on white: fails 4.5, passes the 3.0 large-text floor.
    let heading = arena.insert(Node {
        label: Some("Heading".to_owned()),
        bg_color: Some(Color::WHITE),
        fg_color: Some(Color::rgb(140, 140, 140)),
        font_size: 22.0,
        ..Node::default()
    })?;
    arena.append_child(root, heading)?;
    place(&mut arena, heading, Rect::new(16.0, 16.0, 200.0, 28.0))?;
    assert!(
        violations(&arena).is_empty(),
        "22px text at ~3.4:1 passes the large-text floor: {:?}",
        violations(&arena)
    );

    // Same colours at body size fail again.
    if let Some(node) = arena.get_mut(heading)? {
        node.font_size = 13.0;
    }
    assert!(
        reports(&arena, |v| matches!(
            v,
            InvariantViolation::LowContrast { min_required, .. } if *min_required == 4.5
        )),
        "13px text at the same ratio is reported at 4.5"
    );
    Ok(())
}

#[test]
fn text_extent_past_its_bounds_is_reported() -> Result<(), PhaseError> {
    // A label squeezed/wrapped past its box paints outside its pill —
    // node bounds alone stay clean, so the measured text extent must be
    // compared against the bounds explicitly.
    let (mut arena, root) = arena_with_root()?;
    let label = arena.insert(Node {
        role: SemanticRole::Button,
        label: Some("Go to Card & Tabs".to_owned()),
        text: Some("Go to Card & Tabs".to_owned()),
        text_size: zelo_core::Size::new(180.0, 40.0),
        ..Node::default()
    })?;
    arena.append_child(root, label)?;
    place(&mut arena, label, Rect::new(16.0, 16.0, 120.0, 20.0))?;
    assert!(
        reports(&arena, |v| matches!(
            v,
            InvariantViolation::TextOverflow { .. }
        )),
        "text larger than its box is reported: {:?}",
        violations(&arena)
    );

    if let Some(node) = arena.get_mut(label)? {
        node.text_size = zelo_core::Size::new(110.0, 18.0);
    }
    assert!(violations(&arena).is_empty(), "{:?}", violations(&arena));
    Ok(())
}

#[test]
fn semantic_json_dump_carries_labels_and_roles() -> Result<(), Box<dyn std::error::Error>> {
    let (mut arena, root) = arena_with_root()?;
    let button = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        label: Some("Save now".to_owned()),
        ..Node::default()
    })?;
    arena.append_child(root, button)?;
    let json = zelo_harness::dump_semantic_json(&arena)?;
    assert!(json.contains("\"Save now\""), "label in dump: {json}");
    assert!(json.contains("Button"), "role in dump: {json}");
    Ok(())
}

#[test]
fn content_past_the_left_and_top_edges_is_reported() -> Result<(), PhaseError> {
    let (mut arena, root) = arena_with_root()?;
    let child = arena.insert(Node {
        label: Some("Sticking out".to_owned()),
        ..Node::default()
    })?;
    arena.append_child(root, child)?;
    // Past the parent's left edge.
    place(&mut arena, child, Rect::new(-20.0, 16.0, 80.0, 24.0))?;
    assert!(
        reports(&arena, |v| matches!(
            v,
            InvariantViolation::ClippedByParent { overflow_px, .. } if *overflow_px >= 20.0
        )),
        "left overflow reported: {:?}",
        violations(&arena)
    );
    // Past the parent's top edge.
    place(&mut arena, child, Rect::new(16.0, -12.0, 80.0, 24.0))?;
    assert!(
        reports(&arena, |v| matches!(
            v,
            InvariantViolation::ClippedByParent { overflow_px, .. } if *overflow_px >= 12.0
        )),
        "top overflow reported: {:?}",
        violations(&arena)
    );
    place(&mut arena, child, Rect::new(16.0, 16.0, 80.0, 24.0))?;
    assert!(violations(&arena).is_empty(), "{:?}", violations(&arena));
    Ok(())
}

#[test]
fn hover_state_contrast_is_checked() -> Result<(), PhaseError> {
    let (mut arena, root) = arena_with_root()?;
    let button = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        label: Some("Hover me".to_owned()),
        fg_color: Some(Color::WHITE),
        bg_color: Some(Color::rgb(10, 10, 10)),
        interaction_styles: Some(Box::new(zelo_core::InteractionStyles {
            hover_bg: Some(Color::WHITE),
            ..zelo_core::InteractionStyles::default()
        })),
        ..Node::default()
    })?;
    arena.append_child(root, button)?;
    place(&mut arena, button, Rect::new(16.0, 16.0, 120.0, 36.0))?;
    assert!(
        reports(&arena, |v| matches!(
            v,
            InvariantViolation::LowContrast { .. }
        )),
        "white-on-white hover must be reported: {:?}",
        violations(&arena)
    );
    // Repair: dark hover background.
    if let Some(styles) = arena
        .get_mut(button)?
        .and_then(|node| node.interaction_styles.as_mut())
    {
        styles.hover_bg = Some(Color::rgb(20, 20, 20));
    }
    assert!(violations(&arena).is_empty(), "{:?}", violations(&arena));
    Ok(())
}

#[test]
fn nested_overlap_across_parents_is_reported() -> Result<(), PhaseError> {
    let (mut arena, root) = arena_with_root()?;
    let left_group = arena.insert(Node::default())?;
    let right_group = arena.insert(Node::default())?;
    arena.append_child(root, left_group)?;
    arena.append_child(root, right_group)?;
    let first = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        label: Some("Left".to_owned()),
        ..Node::default()
    })?;
    let second = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        label: Some("Right".to_owned()),
        ..Node::default()
    })?;
    arena.append_child(left_group, first)?;
    arena.append_child(right_group, second)?;
    place(&mut arena, first, Rect::new(16.0, 16.0, 80.0, 32.0))?;
    place(&mut arena, second, Rect::new(40.0, 20.0, 80.0, 32.0))?;
    assert!(
        reports(&arena, |v| matches!(
            v,
            InvariantViolation::OverlappingInteractiveTargets { .. }
        )),
        "cross-parent overlap reported: {:?}",
        violations(&arena)
    );
    place(&mut arena, second, Rect::new(120.0, 16.0, 80.0, 32.0))?;
    assert!(violations(&arena).is_empty(), "{:?}", violations(&arena));
    Ok(())
}
