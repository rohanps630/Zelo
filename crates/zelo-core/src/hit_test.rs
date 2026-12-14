//! Hit-testing and keyboard focus traversal reading directly from the post-layout [`Arena`].

use crate::arena::{Arena, Node, NodeId, PhaseError, SemanticRole};
use crate::geometry::Point;
use crate::key::NodeKey;

/// True when `node` behaves as an interactive control for hover and press state.
///
/// A disabled control is inert: the pointer passes through it, the keyboard never
/// reaches it, and assistive technology never activates it, so it is not
/// interactive at all.
fn is_interactive(node: &Node) -> bool {
    !node.disabled
        && (node.focusable || node.role.is_control() || node.role == SemanticRole::Dialog)
}

/// Nearest interactive ancestor of the topmost node under `point`.
///
/// The key-based interaction state of the runtime resolves its hover, press, and
/// activation targets through this walk, so a control without a label still
/// responds while a disabled one stays inert.
#[must_use]
pub fn hit_interactive_node(arena: &Arena, point: Point) -> Option<NodeId> {
    let root = arena.root()?;
    let mut cursor = hit_test(arena, root, point);
    let mut steps = 0usize;
    while let Some(id) = cursor {
        steps += 1;
        if steps > arena.len() + 1 {
            break;
        }
        let node = arena.get(id)?;
        if is_interactive(node) {
            return Some(id);
        }
        cursor = node.parent;
    }
    None
}

/// Nearest interactive ancestor of the topmost node under `point`, with its key.
#[must_use]
pub fn hit_interactive_key(arena: &Arena, point: Point) -> Option<(NodeKey, NodeId)> {
    let id = hit_interactive_node(arena, point)?;
    let key = arena.get(id)?.key?;
    Some((key, id))
}

/// Nearest interactive ancestor of the topmost node under `point`, with its label.
///
/// The runtime uses this for hover and press tracking, so an app never writes
/// the same walk from a raw [`hit_test`] over and over.
#[must_use]
pub fn hit_interactive(arena: &Arena, point: Point) -> Option<(String, NodeId)> {
    let root = arena.root()?;
    let mut cursor = hit_test(arena, root, point);
    let mut steps = 0usize;
    while let Some(id) = cursor {
        steps += 1;
        if steps > arena.len() + 1 {
            break;
        }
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
    let mut steps = 0usize;
    while let Some(id) = cursor {
        steps += 1;
        if steps > arena.len() + 1 {
            break;
        }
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

/// On-screen bounds of `node`, including every ancestor's paint offset.
#[must_use]
pub fn effective_bounds(arena: &Arena, node: NodeId) -> Option<crate::geometry::Rect> {
    let mut total = Point::ZERO;
    let mut cursor = Some(node);
    let mut steps = 0usize;
    while let Some(id) = cursor {
        steps += 1;
        if steps > arena.len() + 1 {
            return None;
        }
        let current = arena.get(id)?;
        total = total + current.offset;
        cursor = current.parent;
    }
    arena
        .get(node)
        .map(|current| current.bounds.translated(total))
}

/// Finds the topmost visible node containing `point` (back-to-front paint order).
#[must_use]
pub fn hit_test(arena: &Arena, root: NodeId, point: Point) -> Option<NodeId> {
    hit_test_at(arena, root, point, Point::ZERO)
}

fn hit_test_at(arena: &Arena, root: NodeId, point: Point, accum: Point) -> Option<NodeId> {
    // Iterative walk (explicit stack): deep trees must not overflow the
    // call stack. Frame order mirrors the recursive walk exactly:
    // children are searched last-painted first, and a node's own hit is
    // only reported once no child subtree hit.
    struct Frame {
        id: NodeId,
        total: Point,
        entered: bool,
        contains_self: bool,
        next_child: usize,
    }
    let mut stack = vec![Frame {
        id: root,
        total: accum,
        entered: false,
        contains_self: false,
        next_child: 0,
    }];
    while let Some(frame) = stack.last_mut() {
        let id = frame.id;
        let Some(node) = arena.get(id) else {
            stack.pop();
            continue;
        };
        if !frame.entered {
            frame.entered = true;
            frame.total = frame.total + node.offset;
            // A disabled or hidden subtree is inert: the pointer passes
            // through all of it. Paint offsets move the hit area exactly
            // as they move the pixels.
            if !node.visible || node.disabled {
                stack.pop();
                continue;
            }
            let contains = node.bounds.translated(frame.total).contains(point);
            let clips = matches!(
                node.layout.overflow,
                crate::layout::Overflow::Hidden
                    | crate::layout::Overflow::Clip
                    | crate::layout::Overflow::Scroll
            );
            if !contains && clips {
                // A clipping node rejects before its children; a
                // visible-overflow node falls through so its painted
                // children outside its box stay hittable.
                stack.pop();
                continue;
            }
            frame.contains_self = contains && node.pointer_events;
            frame.next_child = node.children.len();
        }
        if frame.next_child > 0 {
            frame.next_child -= 1;
            let index = frame.next_child;
            let total = frame.total;
            let Some(&child_id) = node.children.get(index) else {
                continue;
            };
            stack.push(Frame {
                id: child_id,
                total,
                entered: false,
                contains_self: false,
                next_child: 0,
            });
            continue;
        }
        let contains_self = frame.contains_self;
        stack.pop();
        if contains_self {
            return Some(id);
        }
    }
    None
}

/// Collects all visible focusable nodes in depth-first document order.
#[must_use]
pub fn collect_focusable(arena: &Arena, root: NodeId) -> Vec<NodeId> {
    let mut out = Vec::new();
    collect_focusable_rec(arena, root, &mut out);
    out
}

fn collect_focusable_rec(arena: &Arena, root: NodeId, out: &mut Vec<NodeId>) {
    // Iterative preorder (explicit stack): deep trees must not overflow.
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let Some(node) = arena.get(id) else {
            continue;
        };
        // Hidden and disabled subtrees hold no Tab stops at all.
        if !node.visible || node.disabled {
            continue;
        }
        if node.focusable && !node.bounds.is_empty() {
            out.push(id);
        }
        for &child in node.children.iter().rev() {
            stack.push(child);
        }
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
///
/// Only a visible, focusable, enabled control can take focus, and every
/// ancestor must be visible and enabled too; asking for any other node
/// clears focus instead of leaving a ring on an inert element.
pub fn set_focus(arena: &mut Arena, target: Option<NodeId>) -> Result<(), PhaseError> {
    let eligible = target.is_some_and(|id| crate::focus_gate::can_hold_focus(arena, id));
    let ids: Vec<NodeId> = arena.iter().map(|(id, _)| id).collect();
    for id in ids {
        if let Some(node) = arena.get_mut(id)? {
            node.focused = eligible && Some(id) == target;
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

    /// Row of three keyed buttons laid out at `100px` each, middle one disabled.
    fn three_buttons() -> Result<(Arena, NodeId, Vec<NodeId>), PhaseError> {
        let mut arena = Arena::new();
        let root = arena.insert(Node {
            layout: LayoutStyle {
                direction: FlexDirection::Row,
                height: Some(40.0),
                width: Some(300.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        let mut buttons = Vec::new();
        for index in 0..3 {
            let button = arena.insert(Node {
                role: SemanticRole::Button,
                focusable: true,
                key: Some(NodeKey::of(format!("step {index}"))),
                label: Some(format!("Step {index}")),
                disabled: index == 1,
                layout: LayoutStyle {
                    width: Some(100.0),
                    height: Some(40.0),
                    flex_shrink: 0.0,
                    ..LayoutStyle::default()
                },
                ..Node::default()
            })?;
            arena.append_child(root, button)?;
            buttons.push(button);
        }
        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(300.0, 40.0))?;
        arena.transition_phase(FramePhase::PaintReadOnly)?;
        Ok((arena, root, buttons))
    }

    #[test]
    fn disabled_controls_are_inert_for_the_pointer_and_the_keyboard() -> Result<(), PhaseError> {
        let (mut arena, root, buttons) = three_buttons()?;
        let over_disabled = Point::new(150.0, 20.0);

        // The pointer falls through the disabled button to the row behind it.
        assert_eq!(hit_test(&arena, root, over_disabled), Some(root));
        assert_eq!(hit_interactive_node(&arena, over_disabled), None);
        assert_eq!(hit_interactive(&arena, over_disabled), None);
        assert_eq!(
            hit_interactive(&arena, Point::new(50.0, 20.0)).map(|(label, _)| label),
            Some("Step 0".to_owned())
        );

        // Tab traversal skips it, so the third button follows the first directly.
        assert_eq!(
            collect_focusable(&arena, root),
            vec![buttons[0], buttons[2]]
        );
        assert_eq!(
            next_focusable(&arena, root, Some(buttons[0])),
            Some(buttons[2])
        );

        // Focus never lands on the disabled button, whatever is asked for.
        arena.transition_phase(FramePhase::InputMutation)?;
        assert_eq!(
            focus_next(&mut arena, root, Some(buttons[0]))?,
            Some(buttons[2])
        );
        assert!(arena.get(buttons[1]).is_some_and(|node| !node.focused));
        Ok(())
    }

    #[test]
    fn interactive_targets_expose_their_stable_key() -> Result<(), PhaseError> {
        let (arena, _, buttons) = three_buttons()?;
        assert_eq!(
            hit_interactive_key(&arena, Point::new(50.0, 20.0)),
            Some((NodeKey::of("step 0"), buttons[0]))
        );
        assert_eq!(
            hit_interactive_key(&arena, Point::new(250.0, 20.0)),
            Some((NodeKey::of("step 2"), buttons[2]))
        );
        assert_eq!(hit_interactive_key(&arena, Point::new(150.0, 20.0)), None);
        Ok(())
    }
}
