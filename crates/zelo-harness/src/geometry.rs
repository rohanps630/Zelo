//! Invariant geometry helpers (pure-move extraction from `driver.rs`
//! for the per-file LOC ratchet, Task B-final review).

use zelo_core::{Arena, Color, NodeId};

// Pure-move extraction from `lib.rs` (Phase 4 LOC ratchet): the two
// invariant helpers below live here so `lib.rs` stays under 550 lines
// after the semantic-JSON fields landed. Behaviour is unchanged.

/// True when any ancestor clips its subtree (`overflow` other than
/// `Visible`) — text past its box there is clipped by design.
pub(crate) fn clipped_by_ancestor(arena: &Arena, mut current: Option<NodeId>) -> bool {
    let mut depth = 0_usize;
    while let Some(id) = current {
        depth += 1;
        if depth > 64 {
            break;
        }
        let Some(node) = arena.get(id) else {
            break;
        };
        if node.layout.overflow != zelo_core::Overflow::Visible {
            return true;
        }
        current = node.parent;
    }
    false
}

/// The backdrop a node actually paints against: its own `bg_color`
/// composited source-over through ancestor fills until opaque. `None`
/// when no opaque ancestor exists (contrast is not judged, not guessed).
pub(crate) fn effective_background(arena: &Arena, mut current: Option<NodeId>) -> Option<Color> {
    let mut accumulated = Color::TRANSPARENT;
    let mut depth = 0_usize;
    while let Some(id) = current {
        depth += 1;
        if depth > 64 {
            break;
        }
        let node = arena.get(id)?;
        if let Some(bg) = node.bg_color {
            accumulated = accumulated.over(bg);
            if accumulated.is_opaque() {
                return Some(accumulated);
            }
        }
        current = node.parent;
    }
    None
}
