//! Restores keyboard focus by stable key after a rebuild.

use zelo_core::{Arena, NodeKey, can_hold_focus, set_focus};

/// Re-applies focus to the node carrying `key`, when it still may hold
/// focus (itself and every ancestor visible and not disabled).
///
/// Returns the `set_focus` result so the caller can record it like any
/// other pipeline step. When no such node qualifies, focus is cleared
/// rather than moved to another control.
pub(super) fn restore_focus(arena: &mut Arena, key: NodeKey) -> Result<(), zelo_core::PhaseError> {
    // Fast path: the previously focused node usually survives the
    // rebuild in place — check it before scanning the whole arena.
    let current = arena.focused().filter(|id| {
        can_hold_focus(arena, *id) && arena.get(*id).is_some_and(|node| node.key == Some(key))
    });
    let target = current.or_else(|| {
        arena
            .iter()
            .find(|(id, node)| node.key == Some(key) && can_hold_focus(arena, *id))
            .map(|(id, _)| id)
    });
    set_focus(arena, target)
}
