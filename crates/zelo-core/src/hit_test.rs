//! Hit-testing and keyboard focus traversal reading directly from the post-layout [`Arena`].

use crate::arena::{Arena, NodeId, PhaseError};
use crate::geometry::Point;

/// Finds the topmost visible node containing `point` (back-to-front paint order).
#[must_use]
pub fn hit_test(arena: &Arena, root: NodeId, point: Point) -> Option<NodeId> {
    let node = arena.get(root)?;
    if !node.visible || !node.bounds.contains(point) {
        return None;
    }
    // Reverse child order so later-painted (topmost) children win.
    for &child_id in node.children.iter().rev() {
        if let Some(hit) = hit_test(arena, child_id, point) {
            return Some(hit);
        }
    }
    node.pointer_events.then_some(root)
}

/// Collects all visible focusable nodes in depth-first document order.
#[must_use]
pub fn collect_focusable(arena: &Arena, root: NodeId) -> Vec<NodeId> {
    let mut out = Vec::new();
    collect_focusable_rec(arena, root, &mut out);
    out
}

fn collect_focusable_rec(arena: &Arena, id: NodeId, out: &mut Vec<NodeId>) {
    let Some(node) = arena.get(id) else {
        return;
    };
    if !node.visible {
        return;
    }
    if node.focusable && !node.bounds.is_empty() {
        out.push(id);
    }
    for &child in &node.children {
        collect_focusable_rec(arena, child, out);
    }
}

/// Returns the next focusable node after `current` (wrapping around).
#[must_use]
pub fn next_focusable(arena: &Arena, root: NodeId, current: Option<NodeId>) -> Option<NodeId> {
    let list = collect_focusable(arena, root);
    if list.is_empty() {
        return None;
    }
    match current.and_then(|cur| list.iter().position(|&id| id == cur)) {
        Some(idx) => list.get((idx + 1) % list.len()).copied(),
        None => list.first().copied(),
    }
}

/// Moves keyboard focus to `target`, clearing every other focused node.
pub fn set_focus(arena: &mut Arena, target: Option<NodeId>) -> Result<(), PhaseError> {
    let ids: Vec<NodeId> = arena.iter().map(|(id, _)| id).collect();
    for id in ids {
        if let Some(node) = arena.get_mut(id)? {
            node.focused = Some(id) == target;
        }
    }
    Ok(())
}

/// Advances focus to the next focusable node in document order (wrapping around).
pub fn focus_next(
    arena: &mut Arena,
    root: NodeId,
    current: Option<NodeId>,
) -> Result<Option<NodeId>, PhaseError> {
    let next = next_focusable(arena, root, current);
    set_focus(arena, next)?;
    Ok(next)
}

/// Moves focus to the previous focusable node in document order (wrapping around).
pub fn focus_prev(
    arena: &mut Arena,
    root: NodeId,
    current: Option<NodeId>,
) -> Result<Option<NodeId>, PhaseError> {
    let list = collect_focusable(arena, root);
    if list.is_empty() {
        return Ok(None);
    }
    let previous = match current.and_then(|cur| list.iter().position(|&id| id == cur)) {
        Some(0) => list.last().copied(),
        Some(index) => list.get(index - 1).copied(),
        None => list.first().copied(),
    };
    set_focus(arena, previous)?;
    Ok(previous)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::{FramePhase, Node};
    use crate::geometry::{Rect, Size};
    use crate::layout::{AlignItems, FlexDirection, LayoutStyle, compute_layout};

    #[test]
    fn focus_traversal_wraps_and_clears_previous_focus() -> Result<(), PhaseError> {
        let mut arena = Arena::new();
        let root = arena.insert(Node {
            layout: LayoutStyle {
                direction: FlexDirection::Row,
                align: AlignItems::Center,
                gap: 10.0,
                height: Some(40.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        let mut buttons = Vec::new();
        for _ in 0..3 {
            let button = arena.insert(Node {
                layout: LayoutStyle {
                    width: Some(80.0),
                    height: Some(40.0),
                    flex_shrink: 0.0,
                    ..LayoutStyle::default()
                },
                focusable: true,
                ..Node::default()
            })?;
            arena.append_child(root, button)?;
            buttons.push(button);
        }

        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(400.0, 100.0))?;
        arena.transition_phase(FramePhase::PaintReadOnly)?;
        // Focus changes belong to the input phase, never to the read-only paint phase.
        arena.transition_phase(FramePhase::InputMutation)?;

        assert_eq!(
            focus_next(&mut arena, root, None)?,
            buttons.first().copied()
        );
        assert!(arena.get(buttons[0]).is_some_and(|n| n.focused));

        assert_eq!(
            next_focusable(&arena, root, Some(buttons[0])),
            buttons.get(1).copied()
        );
        assert_eq!(
            focus_next(&mut arena, root, Some(buttons[0]))?,
            buttons.get(1).copied()
        );
        assert!(!arena.get(buttons[0]).is_some_and(|n| n.focused));
        assert!(arena.get(buttons[1]).is_some_and(|n| n.focused));

        // Wrapping past the last focusable returns to the first.
        assert_eq!(
            focus_next(&mut arena, root, Some(buttons[2]))?,
            buttons.first().copied()
        );
        assert_eq!(
            focus_prev(&mut arena, root, Some(buttons[0]))?,
            buttons.last().copied()
        );
        assert_eq!(
            hit_test(&arena, root, crate::geometry::Point::new(5.0, 5.0)),
            Some(buttons[0])
        );
        assert_eq!(
            arena.get(root).map(|n| n.bounds),
            Some(Rect::new(0.0, 0.0, 400.0, 40.0))
        );
        Ok(())
    }
}
