//! Hit-testing and keyboard focus traversal reading directly from the post-layout [`Arena`].

use crate::arena::{Arena, Node, NodeId, PhaseError, SemanticRole};
use crate::geometry::Point;

/// True when `node` behaves as an interactive control for hover and press state.
fn is_interactive(node: &Node) -> bool {
    node.focusable
        || matches!(
            node.role,
            SemanticRole::Button | SemanticRole::TextInput | SemanticRole::Dialog
        )
}

/// Nearest interactive ancestor of the topmost node under `point`, with its label.
///
/// The runtime uses this for hover and press tracking, so an app never writes
/// the same walk from a raw [`hit_test`] over and over.
#[must_use]
pub fn hit_interactive(arena: &Arena, point: Point) -> Option<(String, NodeId)> {
    let root = arena.root()?;
    let mut cursor = hit_test(arena, root, point);
    while let Some(id) = cursor {
        let node = arena.get(id)?;
        if is_interactive(node)
            && let Some(label) = node.label.as_deref()
        {
            return Some((label.to_owned(), id));
        }
        cursor = node.parent;
    }
    None
}

/// Nearest labelled node under `point`, preferring an interactive ancestor.
///
/// A press often lands on inner text (a card title, a caption) or on a wrapper
/// that owns the meaning of the click, so apps get the closest labelled owner
/// instead of whatever glyph happened to be hit.
#[must_use]
pub fn hit_label(arena: &Arena, point: Point) -> Option<(String, NodeId)> {
    let root = arena.root()?;
    let mut cursor = hit_test(arena, root, point);
    let mut fallback: Option<(String, NodeId)> = None;
    while let Some(id) = cursor {
        let node = arena.get(id)?;
        if let Some(label) = node.label.as_deref() {
            if is_interactive(node) {
                return Some((label.to_owned(), id));
            }
            if fallback.is_none() {
                fallback = Some((label.to_owned(), id));
            }
        }
        cursor = node.parent;
    }
    fallback
}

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

    #[test]
    fn labelled_hits_prefer_interactive_ancestors() -> Result<(), PhaseError> {
        let mut arena = Arena::new();
        let root = arena.insert(Node {
            layout: LayoutStyle {
                height: Some(100.0),
                width: Some(200.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        let title = arena.insert(Node {
            label: Some("Card title".to_owned()),
            text: Some("Card title".to_owned()),
            layout: LayoutStyle {
                height: Some(20.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        let action = arena.insert(Node {
            role: SemanticRole::Button,
            focusable: true,
            label: Some("Action".to_owned()),
            layout: LayoutStyle {
                height: Some(30.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        arena.append_child(root, title)?;
        arena.append_child(root, action)?;

        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(200.0, 100.0))?;
        arena.transition_phase(FramePhase::PaintReadOnly)?;

        // Inner text is not a control, so hover tracking ignores it.
        assert_eq!(hit_interactive(&arena, Point::new(20.0, 10.0)), None);
        assert_eq!(
            hit_label(&arena, Point::new(20.0, 10.0)).map(|(label, _)| label),
            Some("Card title".to_owned()),
            "a press on card text still finds its owner"
        );
        assert_eq!(
            hit_interactive(&arena, Point::new(20.0, 30.0)).map(|(label, _)| label),
            Some("Action".to_owned())
        );
        assert_eq!(hit_label(&arena, Point::new(20.0, 95.0)), None);
        Ok(())
    }
}
