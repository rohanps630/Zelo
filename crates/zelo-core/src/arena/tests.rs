//! Phase-lock and arena-invariant tests for the retained arena.
//!
//! Every one of these fails when its invariant is broken, so the "non-negotiable"
//! rules in `AGENTS.md` are executable rather than prose.

use super::*;

const ALL_PHASES: [FramePhase; 3] = [
    FramePhase::InputMutation,
    FramePhase::LayoutFlush,
    FramePhase::PaintReadOnly,
];

/// Removing a subtree unmounts every descendant together.

#[test]
fn removing_a_subtree_unmounts_the_whole_subtree() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    let middle = arena.insert(Node::default())?;
    let leaf = arena.insert(Node::default())?;
    let sibling = arena.insert(Node::default())?;
    arena.append_child(root, middle)?;
    arena.append_child(middle, leaf)?;
    arena.append_child(root, sibling)?;

    let removed = arena.remove_subtree(middle)?;
    assert_eq!(removed, 2, "middle and leaf are unmounted together");
    assert!(arena.get(middle).is_none() && arena.get(leaf).is_none());
    assert!(arena.get(sibling).is_some(), "the sibling subtree survives");

    let _ = arena.remove_subtree(root)?;
    assert!(arena.is_empty());
    Ok(())
}

/// Only the three frame-clockwise transitions are legal.
#[test]
fn every_illegal_phase_transition_is_rejected() {
    for from in ALL_PHASES {
        for to in ALL_PHASES {
            let mut arena = Arena::new();
            arena.phase = from;
            let legal = matches!(
                (from, to),
                (FramePhase::InputMutation, FramePhase::LayoutFlush)
                    | (FramePhase::LayoutFlush, FramePhase::PaintReadOnly)
                    | (FramePhase::PaintReadOnly, FramePhase::InputMutation)
            );
            let result = arena.transition_phase(to);
            if legal {
                assert_eq!(result, Ok(()), "{from:?} -> {to:?} is legal");
                assert_eq!(arena.phase(), to);
            } else {
                assert!(
                    matches!(result, Err(PhaseError::InvalidPhaseTransition { .. })),
                    "{from:?} -> {to:?} must be rejected, got {result:?}"
                );
                assert_eq!(arena.phase(), from, "a rejected transition moves nothing");
            }
        }
    }
}

/// Paint is strictly read-only: every mutator refuses to run there.
#[test]
fn every_mutation_is_rejected_during_paint() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    let child = arena.insert(Node::default())?;
    arena.append_child(root, child)?;
    arena.transition_phase(FramePhase::LayoutFlush)?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;

    assert_eq!(
        arena.insert(Node::default()),
        Err(PhaseError::MutationDuringPaint)
    );
    assert_eq!(
        arena.append_child(root, child),
        Err(PhaseError::MutationDuringPaint)
    );
    assert_eq!(
        arena.mark_dirty(root, DirtyFlags::PAINT),
        Err(PhaseError::MutationDuringPaint)
    );
    assert_eq!(
        arena.remove_subtree(child),
        Err(PhaseError::MutationDuringPaint)
    );
    assert_eq!(
        arena.get_mut(root).map(|_| ()),
        Err(PhaseError::MutationDuringPaint)
    );
    assert_eq!(
        arena.clear_all_dirty(),
        Err(PhaseError::MutationDuringPaint)
    );
    assert_eq!(arena.commit_paint(), Err(PhaseError::MutationDuringPaint));

    assert_eq!(arena.len(), 2, "nothing was inserted or removed");
    assert!(arena.get(child).is_some(), "the child survived");
    Ok(())
}

/// Offset/opacity changes are pure motion: they must dirty `TRANSFORM` alone,
/// or every animated frame would pay for layout and a full repaint.
#[test]
fn offset_and_opacity_reuse_dirties_transform_only() {
    let mut node = Node::default();
    let next = Node {
        offset: Point::new(12.0, -4.0),
        ..Node::default()
    };
    assert_eq!(node.reuse(next), DirtyFlags::TRANSFORM);
    assert_eq!(node.offset, Point::new(12.0, -4.0));

    let mut faded = node.clone();
    faded.opacity = 0.25;
    assert_eq!(node.reuse(faded), DirtyFlags::TRANSFORM);
    assert_eq!(node.opacity, 0.25);

    // An unchanged rebuild dirties nothing at all.
    assert_eq!(node.reuse(node.clone()), DirtyFlags::NONE);
}

/// Accessibility-state changes (WCAG-invalid/required/description/live) are
/// announce-only changes: they must dirty `PAINT` (so the AccessKit tree
/// republishes) without ever dirtying `LAYOUT`.
#[test]
fn a11y_state_reuse_dirties_paint_only() {
    let mut node = Node::default();
    let invalid = Node {
        invalid: true,
        ..Node::default()
    };
    assert_eq!(node.reuse(invalid), DirtyFlags::PAINT);
    assert!(node.invalid);

    let mut described = node.clone();
    described.required = true;
    described.description = Some("Enter a valid email address.".to_owned());
    described.live = Some(crate::Live::Polite);
    assert_eq!(node.reuse(described), DirtyFlags::PAINT);
    assert!(node.required);
    assert_eq!(
        node.description.as_deref(),
        Some("Enter a valid email address.")
    );
    assert_eq!(node.live, Some(crate::Live::Polite));
    assert_eq!(node.reuse(node.clone()), DirtyFlags::NONE);
}

#[test]
fn reorder_children_rejects_cycles() -> Result<(), PhaseError> {
    // A reorder that lists the parent (or an ancestor) as its own child
    // would create a parent cycle and hang every ancestor walk. The
    // reorder must be reported and leave the order untouched (V6-24).
    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    let parent = arena.insert(Node::default())?;
    let child = arena.insert(Node::default())?;
    arena.append_child(root, parent)?;
    arena.append_child(parent, child)?;

    assert_eq!(
        arena.reorder_children(parent, &[root]),
        Err(PhaseError::CycleOrDepthLimit),
        "cycle-forming reorder is reported"
    );
    let kept = arena
        .get(parent)
        .map(|node| node.children.to_vec())
        .unwrap_or_default();
    assert_eq!(kept, vec![child], "cycle-forming reorder changes nothing");

    assert_eq!(
        arena.reorder_children(parent, &[parent]),
        Err(PhaseError::CycleOrDepthLimit),
        "self-reorder is reported"
    );
    let kept = arena
        .get(parent)
        .map(|node| node.children.to_vec())
        .unwrap_or_default();
    assert_eq!(kept, vec![child], "self-reorder changes nothing");
    Ok(())
}

#[test]
fn mark_dirty_terminates_on_a_parent_cycle() -> Result<(), PhaseError> {
    // Even if a cycle somehow exists (raw arena surgery), the ancestor
    // walk must terminate instead of looping forever.
    let mut arena = Arena::new();
    let a = arena.insert(Node::default())?;
    let b = arena.insert(Node::default())?;
    arena.append_child(a, b)?;
    if let Some(node) = arena.get_mut(a)? {
        node.parent = Some(b);
    }
    arena.mark_dirty(b, DirtyFlags::LAYOUT)?;
    Ok(())
}

#[test]
fn append_child_caps_depth() -> Result<(), PhaseError> {
    // Direct-arena trees deeper than the cap are refused: the recursive
    // walks (emit, hit-test, reconcile) would overflow the stack on them.
    let mut arena = Arena::new();
    let mut parent = arena.insert(Node::default())?;
    let mut attached = 0usize;
    for _ in 0..600 {
        let child = arena.insert(Node::default())?;
        let before = arena
            .get(parent)
            .map(|node| node.children.len())
            .unwrap_or_default();
        match arena.append_child(parent, child) {
            Ok(()) => {}
            Err(PhaseError::CycleOrDepthLimit) => break,
            Err(other) => return Err(other),
        }
        let after = arena
            .get(parent)
            .map(|node| node.children.len())
            .unwrap_or_default();
        if after == before {
            break;
        }
        attached += 1;
        parent = child;
    }
    assert!(
        attached < 600,
        "depth cap refuses beyond the limit (attached {attached})"
    );
    assert!(attached > 0, "shallow trees still attach");
    Ok(())
}

/// Every input of the text-measure function must dirty LAYOUT (T5a);
/// a paint-only change (colour) must not.
#[test]
fn layout_differs_covers_every_measured_property() {
    use crate::layout::LayoutStyle;
    use crate::text::{FontFamily, FontStyle, FontWeight, TextSpan};

    let base = Node {
        text: Some("hello".to_owned()),
        wrap: false,
        ..Node::default()
    };
    let mut cases: Vec<(&str, Node)> = Vec::new();
    let mut add = |name: &'static str, mutate: &dyn Fn(&mut Node)| {
        let mut next = base.clone();
        mutate(&mut next);
        cases.push((name, next));
    };
    add("text", &|n: &mut Node| n.text = Some("bye".to_owned()));
    add("font_size", &|n: &mut Node| n.font_size = 22.0);
    add("font_weight", &|n: &mut Node| {
        n.font_weight = FontWeight::Bold
    });
    add("font_family", &|n: &mut Node| {
        n.font_family = FontFamily::Monospace;
    });
    add("font_style", &|n: &mut Node| {
        n.font_style = FontStyle::Italic;
    });
    add("span_italic", &|n: &mut Node| {
        n.text_spans.push(TextSpan::new(0, 2).italic(true));
    });
    add("text_spans", &|n: &mut Node| {
        n.text_spans
            .push(TextSpan::new(0, 2).weight(FontWeight::Bold));
    });
    add("wrap", &|n: &mut Node| n.wrap = true);
    add("layout width", &|n: &mut Node| {
        n.layout = LayoutStyle {
            width: Some(120.0),
            ..LayoutStyle::default()
        };
    });
    add("visible", &|n: &mut Node| n.visible = false);
    for (name, next) in &cases {
        assert!(
            base.layout_differs(next),
            "changing {name} must dirty LAYOUT"
        );
    }

    let mut painted = base.clone();
    painted.bg_color = Some(crate::geometry::Color::rgb(255, 0, 0));
    assert!(
        !base.layout_differs(&painted),
        "a paint-only colour change must not dirty LAYOUT"
    );
}

#[test]
fn append_child_with_a_dead_id_is_a_true_no_op() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    let child = arena.insert(Node::default())?;
    arena.append_child(root, child)?;
    let dead = arena.insert(Node::default())?;
    assert_eq!(arena.remove_subtree(dead)?, 1);

    let epoch = arena.structure_epoch;
    let layout_epoch = arena.layout_epoch;
    assert_eq!(arena.append_child(dead, child), Ok(()), "dead parent");
    assert_eq!(arena.append_child(root, dead), Ok(()), "dead child");
    assert_eq!(arena.structure_epoch, epoch, "no mutation on dead ids");
    assert_eq!(arena.layout_epoch, layout_epoch);
    assert_eq!(arena.get(child).and_then(|n| n.parent), Some(root));
    assert_eq!(
        arena.get(root).map(|n| n.children.to_vec()),
        Some(vec![child]),
        "the live parent still lists the child exactly once"
    );
    Ok(())
}

#[test]
fn append_child_reparent_detaches_from_the_old_parent() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let a = arena.insert(Node::default())?;
    let b = arena.insert(Node::default())?;
    let child = arena.insert(Node::default())?;
    arena.append_child(a, child)?;
    arena.append_child(a, child)?;
    assert_eq!(
        arena.get(a).map(|n| n.children.to_vec()),
        Some(vec![child]),
        "appending the same pair twice does not duplicate"
    );

    arena.append_child(b, child)?;
    assert_eq!(arena.get(child).and_then(|n| n.parent), Some(b));
    assert!(
        arena.get(a).is_some_and(|n| !n.children.contains(&child)),
        "the old parent no longer lists the reparented child"
    );
    assert_eq!(arena.get(b).map(|n| n.children.to_vec()), Some(vec![child]));
    Ok(())
}

#[test]
fn append_child_rejects_self_parenting() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let node = arena.insert(Node::default())?;
    assert_eq!(
        arena.append_child(node, node),
        Err(PhaseError::CycleOrDepthLimit)
    );
    assert_eq!(arena.get(node).and_then(|n| n.parent), None);
    Ok(())
}
