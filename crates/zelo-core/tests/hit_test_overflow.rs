//! Overflow hit-testing (T6): visible-overflow children outside their
//! parent's box stay hittable; clipping ancestors reject outside points.

use zelo_core::layout::{LayoutStyle, compute_layout};
use zelo_core::{
    Arena, Node, NodeId, NodeKey, Overflow, PhaseError, Point, SemanticRole, hit_interactive_key,
    hit_test,
};

struct Tree {
    arena: Arena,
    root: NodeId,
    parent: NodeId,
    button: NodeId,
}

fn button(at: Point, key: &str) -> Node {
    Node {
        role: SemanticRole::Button,
        focusable: true,
        key: Some(NodeKey::of(key.to_owned())),
        label: Some(key.to_owned()),
        offset: at,
        layout: LayoutStyle {
            width: Some(60.0),
            height: Some(30.0),
            flex_shrink: 0.0,
            ..LayoutStyle::default()
        },
        ..Node::default()
    }
}

fn build(overflow: Overflow, grandchild: bool) -> Result<Tree, PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            width: Some(300.0),
            height: Some(300.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let parent = arena.insert(Node {
        layout: LayoutStyle {
            width: Some(100.0),
            height: Some(100.0),
            overflow,
            flex_shrink: 0.0,
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    arena.append_child(root, parent)?;
    let (button_parent, button) = if grandchild {
        let mid = arena.insert(Node {
            layout: LayoutStyle {
                width: Some(50.0),
                height: Some(50.0),
                flex_shrink: 0.0,
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        arena.append_child(parent, mid)?;
        let b = arena.insert(button(Point::new(150.0, 150.0), "out"))?;
        arena.append_child(mid, b)?;
        (mid, b)
    } else {
        let b = arena.insert(button(Point::new(150.0, 150.0), "out"))?;
        arena.append_child(parent, b)?;
        (parent, b)
    };
    let _ = button_parent;
    arena.transition_phase(zelo_core::FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, zelo_core::Size::new(300.0, 300.0))?;
    arena.transition_phase(zelo_core::FramePhase::PaintReadOnly)?;
    Ok(Tree {
        arena,
        root,
        parent,
        button,
    })
}

#[test]
fn visible_overflow_child_outside_parent_is_hittable() -> Result<(), PhaseError> {
    let tree = build(Overflow::Visible, false)?;
    let point = Point::new(180.0, 165.0);
    assert_eq!(hit_test(&tree.arena, tree.root, point), Some(tree.button));
    assert_eq!(
        hit_interactive_key(&tree.arena, point).map(|(_, id)| id),
        Some(tree.button)
    );
    Ok(())
}

#[test]
fn visible_grandchild_outside_two_ancestors_is_hittable() -> Result<(), PhaseError> {
    let tree = build(Overflow::Visible, true)?;
    assert_eq!(
        hit_test(&tree.arena, tree.root, Point::new(180.0, 165.0)),
        Some(tree.button)
    );
    Ok(())
}

#[test]
fn hidden_ancestor_rejects_overflow_child() -> Result<(), PhaseError> {
    let tree = build(Overflow::Hidden, false)?;
    let point = Point::new(180.0, 165.0);
    assert_ne!(hit_test(&tree.arena, tree.root, point), Some(tree.button));
    assert_eq!(hit_interactive_key(&tree.arena, point), None);
    assert_ne!(tree.parent, tree.root);
    Ok(())
}

#[test]
fn scroll_ancestor_rejects_outside_points() -> Result<(), PhaseError> {
    let tree = build(Overflow::Scroll, false)?;
    assert_eq!(
        hit_interactive_key(&tree.arena, Point::new(180.0, 165.0)),
        None
    );
    Ok(())
}

#[test]
fn later_sibling_wins_over_earlier_overflow_sibling() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            width: Some(300.0),
            height: Some(300.0),
            direction: zelo_core::FlexDirection::Column,
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    // First (lower) sibling: a 100px visible-overflow parent holding a
    // button painted at (150,150).
    let parent = arena.insert(Node {
        layout: LayoutStyle {
            width: Some(100.0),
            height: Some(100.0),
            overflow: Overflow::Visible,
            flex_shrink: 0.0,
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    arena.append_child(root, parent)?;
    let low = arena.insert(button(Point::new(150.0, 150.0), "low"))?;
    arena.append_child(parent, low)?;
    // Later (top) sibling painted over the same point.
    let top_parent = arena.insert(Node {
        layout: LayoutStyle {
            width: Some(300.0),
            height: Some(300.0),
            flex_shrink: 0.0,
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    arena.append_child(root, top_parent)?;
    // top_parent sits below the first parent (column flow at y=100), so
    // the top button's paint offset lands it on (150,150) too.
    let top = arena.insert(button(Point::new(150.0, 50.0), "top"))?;
    arena.append_child(top_parent, top)?;

    arena.transition_phase(zelo_core::FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, zelo_core::Size::new(300.0, 300.0))?;
    arena.transition_phase(zelo_core::FramePhase::PaintReadOnly)?;

    assert_eq!(
        hit_test(&arena, root, Point::new(180.0, 165.0)),
        Some(top),
        "later-painted sibling must win over an earlier overflow child"
    );
    Ok(())
}
