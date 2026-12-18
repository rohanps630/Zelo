//! Ancestor-aware gating for keyboard focus and activation.
//!
//! A control's own `visible`/`disabled` flags are not the whole
//! story: a panel that is hidden or disabled makes every descendant
//! inert, even when the descendant's own flags look fine. These
//! helpers walk the `parent` chain so every focus and activation
//! decision agrees on that.

use crate::arena::{Arena, NodeId};

/// True when `id` and every ancestor are `visible` and not `disabled`.
///
/// The walk is iterative and capped at the arena length, so a corrupt
/// parent cycle terminates (reporting `false`) instead of looping.
#[must_use]
pub fn is_effectively_visible(arena: &Arena, id: NodeId) -> bool {
    let mut cursor = Some(id);
    let mut steps = 0usize;
    while let Some(current) = cursor {
        steps += 1;
        if steps > arena.len() {
            return false;
        }
        let Some(node) = arena.get(current) else {
            return false;
        };
        if !node.visible || node.disabled {
            return false;
        }
        cursor = node.parent;
    }
    true
}

/// True when `id` or any ancestor is `disabled` (F12, F17): a shared
/// effective-disabled rule for native accessibility, web accessibility
/// and verification. The bounded walk treats a corrupt parent cycle or
/// missing node as disabled.
#[must_use]
pub fn is_effectively_disabled(arena: &Arena, id: NodeId) -> bool {
    let mut cursor = Some(id);
    let mut steps = 0usize;
    while let Some(current) = cursor {
        steps += 1;
        if steps > arena.len() {
            return true;
        }
        let Some(node) = arena.get(current) else {
            return true;
        };
        if node.disabled {
            return true;
        }
        cursor = node.parent;
    }
    false
}

/// True when the node at `id` may hold keyboard focus.
///
/// The node must exist, be `focusable`, and be effectively visible
/// (itself and every ancestor `visible` and not `disabled`).
#[must_use]
pub fn can_hold_focus(arena: &Arena, id: NodeId) -> bool {
    arena.get(id).is_some_and(|node| node.focusable) && is_effectively_visible(arena, id)
}
