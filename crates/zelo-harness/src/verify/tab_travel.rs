//! Tab-travel verification for [`super::verify_app`]: every Tab stop
//! must be reached, and the cycle must not close early while no dialog
//! is open (pure-move extraction from `verify.rs` for the LOC ratchet).

use zelo_core::{Diagnostic, Key, NodeId, SemanticRole, Severity};

use super::issue;
use crate::driver::{Agent, HarnessTarget};

/// Roles whose group members share one Tab stop (mirrors
/// `keyboard/roving.rs::is_roving_role` in the runtime).
fn is_roving_role(role: SemanticRole) -> bool {
    matches!(
        role,
        SemanticRole::Radio
            | SemanticRole::Tab
            | SemanticRole::MenuItem
            | SemanticRole::ListItem
            | SemanticRole::TableRow
            | SemanticRole::TreeItem
    )
}

/// Tab stops in document order, mirroring the runtime's
/// `collect_tab_stops`: roving groups collapse to their active member
/// (checked, else focused, else first), hidden/disabled hold no stops.
fn tab_stops(arena: &zelo_core::Arena) -> Vec<NodeId> {
    let Some(root) = arena.root() else {
        return Vec::new();
    };
    let mut stops = Vec::new();
    let mut active: Vec<((Option<NodeId>, SemanticRole), NodeId)> = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let Some(node) = arena.get(id) else {
            continue;
        };
        if !node.visible || node.disabled {
            continue;
        }
        if node.focusable && !node.bounds.is_empty() {
            if is_roving_role(node.role) {
                let group = (node.parent, node.role);
                let chosen = match active.iter().find(|(g, _)| *g == group) {
                    Some((_, chosen)) => *chosen,
                    None => {
                        let pick = node
                            .parent
                            .and_then(|parent| arena.get(parent))
                            .map(|parent| {
                                parent
                                    .children
                                    .iter()
                                    .copied()
                                    .filter(|member| {
                                        arena.get(*member).is_some_and(|child| {
                                            child.visible
                                                && !child.disabled
                                                && child.role == node.role
                                        })
                                    })
                                    .collect::<Vec<NodeId>>()
                            })
                            .unwrap_or_default();
                        let pick = pick
                            .iter()
                            .copied()
                            .find(|member| {
                                arena.get(*member).is_some_and(|n| n.checked == Some(true))
                            })
                            .or_else(|| pick.iter().copied().find(|m| Some(*m) == arena.focused()))
                            .or_else(|| pick.first().copied())
                            .unwrap_or(id);
                        active.push((group, pick));
                        pick
                    }
                };
                if chosen == id {
                    stops.push(id);
                }
            } else {
                stops.push(id);
            }
        }
        for &child in node.children.iter().rev() {
            stack.push(child);
        }
    }
    stops
}

/// Most Tab stops the press-by-press travel check will walk. Past this,
/// travel is skipped with a `focus.travel_skipped` warning (hidden stops
/// are still condemned); the cap bounds verify time on huge trees, where
/// every press is a full frame.
const MAX_TAB_TRAVEL: usize = 2048;

/// Tab through every stop: all must be reached, and the cycle must not
/// close early (a trap) while a dialog is not open. Focusable nodes in
/// effectively-invisible subtrees are unreachable by construction.
pub(super) fn check_tab_travel<T: HarnessTarget>(agent: &mut Agent<T>, out: &mut Vec<Diagnostic>) {
    let arena = agent.arena();
    let dialog_open = arena
        .iter()
        .any(|(_, node)| node.visible && node.role == SemanticRole::Dialog);
    if dialog_open {
        return;
    }
    let stops = tab_stops(arena);
    // Disabled descendants (itself or an ancestor disabled) are excluded
    // from unreachable false positives, matching runtime focus rules (F17).
    let hidden: Vec<NodeId> = arena
        .iter()
        .filter(|(id, node)| {
            node.focusable
                && node.visible
                && !zelo_core::is_effectively_disabled(arena, *id)
                && !zelo_core::is_effectively_visible(arena, *id)
        })
        .map(|(id, _)| id)
        .collect();
    // Past the cap the press-by-press cycle check is skipped — loudly:
    // a warning names the skip instead of a silent pass, and the hidden
    // stops below are still reported (they need no presses to condemn).
    let travel = stops.len() <= MAX_TAB_TRAVEL;
    if !travel {
        out.push(issue(
            "focus.travel_skipped",
            Severity::Warning,
            format!(
                "Tab travel skipped for {} focusable controls (cap {MAX_TAB_TRAVEL} presses)",
                stops.len()
            ),
            "verify reachability on a smaller surface (one panel or screen              at a time) when an app exceeds the travel cap",
            arena,
            stops.first().copied(),
        ));
    }

    let mut order: Vec<NodeId> = Vec::new();
    let mut cycle_closed = false;
    let mut traversal_aborted = false;
    if travel {
        let presses = stops.len().saturating_add(2);
        for _ in 0..presses {
            if let Err(error) = agent.press_key(Key::Tab) {
                // A Tab press that cannot settle is a verification failure,
                // never a silently skipped visit (F11).
                let arena = agent.arena();
                out.push(issue(
                    "focus.tab_failed",
                    Severity::Error,
                    format!("Tab traversal failed to settle: {error}"),
                    "make Tab focus transitions settle cleanly (no stuck frame demand or animation)",
                    arena,
                    None,
                ));
                traversal_aborted = true;
                break;
            }
            let Some(focused) = agent.arena().focused() else {
                break;
            };
            if order.contains(&focused) {
                cycle_closed = true;
                break;
            }
            order.push(focused);
        }
    }

    let arena = agent.arena();
    if cycle_closed && order.len() < stops.len() {
        let first = order.first().copied();
        out.push(issue(
            "focus.trap",
            Severity::Error,
            "Tab cycles before reaching every focusable control".to_owned(),
            "keep Tab cycling through all controls unless a dialog is open; \
             check for a focusable control hidden from traversal",
            arena,
            first,
        ));
    }
    // V07: an aborted traversal established no reachability, so never
    // conclude that unvisited controls are unreachable from it.
    let targets: Vec<NodeId> = if traversal_aborted {
        hidden.clone()
    } else if travel {
        stops.iter().chain(hidden.iter()).copied().collect()
    } else {
        hidden.clone()
    };
    for id in &targets {
        if !order.contains(id) {
            out.push(issue(
                "focus.unreachable",
                Severity::Error,
                "focusable control is never reached by Tab".to_owned(),
                "make the control focusable and effectively visible (.visible(..) \
                 on every ancestor) so keyboard users can reach it",
                arena,
                Some(*id),
            ));
        }
    }
}
