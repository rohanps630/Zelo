//! Phase-lock and scoped-subscription tests for the retained arena.
//!
//! Every one of these fails when its invariant is broken, so the "non-negotiable"
//! rules in `AGENTS.md` are executable rather than prose.

use super::*;

const ALL_PHASES: [FramePhase; 3] = [
    FramePhase::InputMutation,
    FramePhase::LayoutFlush,
    FramePhase::PaintReadOnly,
];

/// Removing a subtree must release the subscriptions attached inside it.
///
/// Leaving them behind keeps the reactive layer writing into dead node ids and
/// leaks a subscription for every unmounted row of a virtualized list.
#[test]
fn removing_a_subtree_releases_every_scoped_subscription() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    let middle = arena.insert(Node::default())?;
    let leaf = arena.insert(Node::default())?;
    let sibling = arena.insert(Node::default())?;
    arena.append_child(root, middle)?;
    arena.append_child(middle, leaf)?;
    arena.append_child(root, sibling)?;

    arena.attach_subscription(leaf, SubscriptionId::from(slotmap::KeyData::from_ffi(1)))?;
    arena.attach_subscription(middle, SubscriptionId::from(slotmap::KeyData::from_ffi(2)))?;
    let survivor = SubscriptionId::from(slotmap::KeyData::from_ffi(3));
    arena.attach_subscription(sibling, survivor)?;
    assert_eq!(arena.active_subscription_count(), 3);

    let removed = arena.remove_subtree(middle)?;
    assert_eq!(removed, 2, "middle and leaf are unmounted together");
    assert_eq!(
        arena.active_subscription_count(),
        1,
        "only the surviving sibling keeps its subscription"
    );

    let _ = arena.remove_subtree(root)?;
    assert_eq!(arena.active_subscription_count(), 0);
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
    arena.attach_subscription(root, SubscriptionId::from(slotmap::KeyData::from_ffi(7)))?;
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
        arena.attach_subscription(root, SubscriptionId::from(slotmap::KeyData::from_ffi(8))),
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
    assert_eq!(arena.active_subscription_count(), 1);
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
