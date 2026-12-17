//! Role-driven keyboard navigation (T28): roving Tab stops and
//! WAI-ARIA-style arrow/typeahead movement for radio groups, tab
//! strips, menus, lists, trees, and table rows.

use zelo_core::{Arena, Key, KeyChord, NodeId, NodeKey, SemanticRole, can_hold_focus, set_focus};

use super::Runtime;
use crate::app::AppEvent;
use zelo_cpu::RenderBackend;

/// Roles whose group members share one Tab stop (the active member).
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

/// All visible, enabled nodes of `role` under `scope`, in preorder.
fn preorder_items(arena: &Arena, scope: NodeId, role: SemanticRole) -> Vec<NodeId> {
    let mut out = Vec::new();
    let mut stack = vec![scope];
    while let Some(id) = stack.pop() {
        let Some(node) = arena.get(id) else {
            continue;
        };
        if !node.visible || node.disabled {
            continue;
        }
        if node.role == role {
            out.push(id);
        }
        for &child in node.children.iter().rev() {
            stack.push(child);
        }
    }
    out
}

/// All visible, enabled members of `role` under `parent`, in order.
fn group_members(arena: &Arena, parent: Option<NodeId>, role: SemanticRole) -> Vec<NodeId> {
    let Some(parent) = parent else {
        return Vec::new();
    };
    let Some(node) = arena.get(parent) else {
        return Vec::new();
    };
    node.children
        .iter()
        .copied()
        .filter(|id| {
            arena
                .get(*id)
                .is_some_and(|child| child.visible && !child.disabled && child.role == role)
        })
        .collect()
}

/// First child of a flat (kit-style) tree row: the next visible,
/// enabled sibling TreeItem after `focused`, when it sits exactly one
/// `level` deeper. `group_members` already filters hidden/disabled
/// rows, so a disabled first child is skipped for the next candidate.
fn flat_first_child(
    arena: &Arena,
    focused: NodeId,
    parent: Option<NodeId>,
    level: u32,
) -> Option<NodeId> {
    let child_level = level.checked_add(1)?;
    let members = group_members(arena, parent, SemanticRole::TreeItem);
    let index = members.iter().position(|id| *id == focused)?;
    let candidate = *members.get(index + 1)?;
    arena
        .get(candidate)
        .filter(|node| node.level == Some(child_level))
        .map(|_| candidate)
}

/// Parent of a flat tree row: the nearest previous sibling TreeItem
/// one `level` shallower than `focused`. The search is structural over
/// ALL sibling TreeItems (hidden/disabled rows included), so a
/// disabled parent row stops the search instead of being skipped for
/// an unrelated row further back; the parent is returned only when it
/// can hold focus. Rows deeper than the parent level (siblings, their
/// subtrees) are skipped; a row shallower than the parent level means
/// no parent row exists.
fn flat_parent(
    arena: &Arena,
    focused: NodeId,
    parent: Option<NodeId>,
    level: u32,
) -> Option<NodeId> {
    let parent_level = level.checked_sub(1)?;
    let parent = parent?;
    let members: Vec<NodeId> = arena
        .get(parent)?
        .children
        .iter()
        .copied()
        .filter(|id| {
            arena
                .get(*id)
                .is_some_and(|child| child.role == SemanticRole::TreeItem)
        })
        .collect();
    let index = members.iter().position(|id| *id == focused)?;
    for candidate in members[..index].iter().rev() {
        let Some(candidate_level) = arena.get(*candidate).and_then(|node| node.level) else {
            continue;
        };
        if candidate_level == parent_level {
            return can_hold_focus(arena, *candidate).then_some(*candidate);
        }
        if candidate_level < parent_level {
            break;
        }
    }
    None
}

/// A node the tab-stop collector can actually emit. The roving picker must
/// use the same predicate, or it can choose a member the collector skips and
/// orphan the whole group.
fn eligible_tab_stop(arena: &Arena, id: NodeId) -> bool {
    arena
        .get(id)
        .is_some_and(|node| node.focusable && !node.bounds.is_empty())
}

/// Tab stops inside `scope` in document order, with roving groups
/// collapsed to their active member (checked member, else the focused
/// member, else the first).
pub(super) fn collect_tab_stops(arena: &Arena, scope: NodeId) -> Vec<NodeId> {
    let mut stops: Vec<NodeId> = Vec::new();
    let mut stack = vec![scope];
    // (parent, role) -> chosen active member, decided on first encounter.
    let mut active: Vec<((Option<NodeId>, SemanticRole), NodeId)> = Vec::new();
    while let Some(id) = stack.pop() {
        let Some(node) = arena.get(id) else {
            continue;
        };
        if !node.visible || node.disabled {
            continue;
        }
        if eligible_tab_stop(arena, id) {
            if is_roving_role(node.role) {
                let group = (node.parent, node.role);
                let chosen = active.iter().find(|(g, _)| *g == group).map(|(_, id)| *id);
                let chosen = match chosen {
                    Some(id) => id,
                    None => {
                        let members = group_members(arena, node.parent, node.role);
                        let pick = members
                            .iter()
                            .copied()
                            .find(|m| {
                                eligible_tab_stop(arena, *m)
                                    && arena.get(*m).is_some_and(|n| n.checked == Some(true))
                            })
                            .or_else(|| {
                                members.iter().copied().find(|m| {
                                    eligible_tab_stop(arena, *m) && Some(*m) == arena.focused()
                                })
                            })
                            .or_else(|| {
                                members
                                    .iter()
                                    .copied()
                                    .find(|m| eligible_tab_stop(arena, *m))
                            })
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

/// Next Tab stop from the currently focused node, wrapping at both
/// ends of the stops inside the trapping scope. Returns `None` when
/// there is no scope or no stop. Pure: never moves focus.
pub(super) fn next_tab_stop(arena: &Arena, reverse: bool) -> Option<NodeId> {
    let scope = focus_scope(arena)?;
    let stops = collect_tab_stops(arena, scope);
    if stops.is_empty() {
        return None;
    }
    let current = arena.focused();
    let pos = current.and_then(|cur| stops.iter().position(|id| *id == cur));
    let next = match pos {
        Some(index) => {
            if reverse {
                stops[(index + stops.len() - 1) % stops.len()]
            } else {
                stops[(index + 1) % stops.len()]
            }
        }
        None => {
            if reverse {
                stops.last().copied().unwrap_or(scope)
            } else {
                stops[0]
            }
        }
    };
    Some(next)
}

impl<A: crate::app::App, R: RenderBackend> Runtime<A, R> {
    /// Moves focus within `scope` by one roving Tab stop. Returns true
    /// when focus actually moved.
    pub(super) fn traverse_roving(&mut self, reverse: bool) -> bool {
        let Some(next) = next_tab_stop(&self.arena, reverse) else {
            return false;
        };
        let current = self.arena.focused();
        if Some(next) == current {
            // Single-stop scope: focus stays put but Tab is still handled
            // (legacy focus_next wrapped onto the same node).
            self.after_focus_move(current);
            return true;
        }
        let before = current;
        if set_focus(&mut self.arena, Some(next)).is_err() {
            return false;
        }
        self.after_focus_move(before);
        true
    }

    /// Shared post-focus-move bookkeeping (rebuild vs paint-only path).
    pub(super) fn after_focus_move(&mut self, before: Option<NodeId>) {
        let focus_was_read = before.is_some_and(|id| self.node_focus_was_read(id))
            || self
                .arena
                .focused()
                .is_some_and(|id| self.node_focus_was_read(id));
        if focus_was_read {
            self.needs_rebuild = true;
        }
        // B1: mark the old/new focus holders PAINT on *both* paths. The
        // rebuild path alone dirties nothing: reconcile preserves the
        // node's paint attributes (focus is not paint-diffed), so the
        // frame's dirty list stayed empty and the ring never painted
        // until an unrelated full repaint. Pending dirt survives
        // `Node::reuse`, so the mark also lands on the rebuild path.
        self.mark_interaction_paint(None, None, None, None, before, self.arena.focused());
        self.needs_redraw = true;
    }

    /// Focuses `target` (changed from `before`), repainting as needed.
    fn focus_to(&mut self, before: Option<NodeId>, target: NodeId) -> bool {
        if Some(target) == before {
            return false;
        }
        if set_focus(&mut self.arena, Some(target)).is_err() {
            return false;
        }
        self.after_focus_move(before);
        true
    }

    /// Role-driven arrow/Home/End/typeahead handling (T28). Returns
    /// `Some(handled)` when the chord belongs to a roving role pattern.
    pub(crate) fn handle_roving(&mut self, chord: KeyChord) -> Option<bool> {
        if chord.modifiers.ctrl || chord.modifiers.alt || chord.modifiers.meta {
            return None;
        }
        let focused = self.arena.focused()?;
        let (role, parent) = {
            let node = self.arena.get(focused)?;
            if !node.visible || node.disabled {
                return None;
            }
            (node.role, node.parent)
        };
        let step = match chord.key {
            Key::ArrowDown | Key::ArrowRight => Some(1_i32),
            Key::ArrowUp | Key::ArrowLeft => Some(-1_i32),
            Key::Home => Some(i32::MIN),
            Key::End => Some(i32::MAX),
            _ => None,
        };
        // Typeahead for list-like roles.
        if step.is_none()
            && matches!(
                role,
                SemanticRole::MenuItem
                    | SemanticRole::ListItem
                    | SemanticRole::ComboBox
                    | SemanticRole::TreeItem
                    | SemanticRole::TableRow
            )
            && let Key::Character(c) = chord.key
        {
            let members = group_members(&self.arena, parent, role);
            if members.len() <= 1 {
                return None;
            }
            let needle = c.to_lowercase().next().unwrap_or(c);
            let start = members.iter().position(|id| *id == focused).unwrap_or(0);
            for offset in 1..=members.len() {
                let candidate = members[(start + offset) % members.len()];
                let label = self
                    .arena
                    .get(candidate)
                    .and_then(|n| n.label.clone())
                    .unwrap_or_default();
                if label
                    .to_lowercase()
                    .chars()
                    .next()
                    .is_some_and(|first| first == needle)
                {
                    return Some(self.focus_to(Some(focused), candidate));
                }
            }
            return None;
        }
        let step = step?;
        // Key sets per role (T28, minimal WAI-ARIA patterns).
        let horizontal_only = role == SemanticRole::Tab || role == SemanticRole::Radio;
        let vertical_only = matches!(
            role,
            SemanticRole::MenuItem
                | SemanticRole::ListItem
                | SemanticRole::TableRow
                | SemanticRole::TreeItem
                | SemanticRole::ComboBox
        );
        if horizontal_only
            && matches!(chord.key, Key::ArrowDown | Key::ArrowUp)
            && !matches!(chord.key, Key::Home | Key::End)
            && role == SemanticRole::Tab
        {
            // Tabs take Left/Right only; Up/Down stay with the app.
            return None;
        }
        if vertical_only && matches!(chord.key, Key::ArrowLeft | Key::ArrowRight) {
            if role == SemanticRole::TreeItem {
                return Some(self.tree_side_key(focused, chord.key == Key::ArrowRight));
            }
            return None;
        }
        if !is_roving_role(role) && role != SemanticRole::ComboBox {
            return None;
        }
        if role == SemanticRole::ComboBox {
            // Combobox popup options are MenuItem/ListItem rows; the
            // field itself only takes Home/End/Up/Down onto them via the
            // app's Step path (existing behaviour).
            return None;
        }
        // Trees move in document order across nesting levels.
        if role == SemanticRole::TreeItem {
            let scope = focus_scope(&self.arena)?;
            let items = preorder_items(&self.arena, scope, SemanticRole::TreeItem);
            if items.len() <= 1 {
                return Some(false);
            }
            let index = items.iter().position(|id| *id == focused)?;
            let target = match step {
                i32::MIN => items[0],
                i32::MAX => *items.last().unwrap_or(&focused),
                1 => items[(index + 1) % items.len()],
                _ => items[(index + items.len() - 1) % items.len()],
            };
            return Some(self.focus_to(Some(focused), target));
        }
        let members = group_members(&self.arena, parent, role);
        if members.len() <= 1 {
            return Some(false);
        }
        let index = members.iter().position(|id| *id == focused)?;
        let target = match step {
            i32::MIN => members[0],
            i32::MAX => *members.last().unwrap_or(&focused),
            1 => members[(index + 1) % members.len()],
            _ => members[(index + members.len() - 1) % members.len()],
        };
        let moved = self.focus_to(Some(focused), target);
        if moved
            && matches!(
                role,
                SemanticRole::Radio | SemanticRole::Tab | SemanticRole::TableRow
            )
        {
            // Selection follows focus for radio groups and tab strips.
            let (key, label) = self
                .arena
                .get(target)
                .map_or((None, None), |n| (n.key, n.label.clone()));
            let update = self.dispatch(AppEvent::Step {
                node: target,
                key,
                label,
                direction: step,
            });
            self.apply(update);
        }
        Some(moved)
    }

    /// Tree Left/Right: expand/collapse via Activate, else move to the
    /// parent item / first child item. Flat kit rows (siblings carrying
    /// `level`) resolve through their sibling rows; the nested shape
    /// (TreeItem children) remains as the fallback.
    fn tree_side_key(&mut self, focused: NodeId, right: bool) -> bool {
        let (expanded, parent, level) = {
            let Some(node) = self.arena.get(focused) else {
                return false;
            };
            (node.expanded, node.parent, node.level)
        };
        if right {
            if expanded == Some(false) {
                return self.activate_node(focused);
            }
            // Flat rows: an expanded row's first child is the next
            // sibling row one level deeper.
            if expanded == Some(true)
                && let Some(level) = level
                && let Some(child) = flat_first_child(&self.arena, focused, parent, level)
            {
                return self.focus_to(Some(focused), child);
            }
            // Nested fallback: move to the first visible child item.
            let first_child = self.arena.get(focused).and_then(|node| {
                node.children.iter().copied().find(|child| {
                    self.arena.get(*child).is_some_and(|n| {
                        n.visible && !n.disabled && n.role == SemanticRole::TreeItem
                    })
                })
            });
            return first_child.is_some_and(|child| self.focus_to(Some(focused), child));
        }
        if expanded == Some(true) {
            return self.activate_node(focused);
        }
        // Flat rows: a row below the top level moves to its parent row,
        // the nearest previous sibling one level shallower.
        if let Some(level) = level
            && let Some(parent_item) = flat_parent(&self.arena, focused, parent, level)
        {
            return self.focus_to(Some(focused), parent_item);
        }
        // Nested fallback: move focus to the parent tree item.
        let mut cursor = parent;
        let mut steps = 0usize;
        while let Some(id) = cursor {
            steps += 1;
            if steps > self.arena.len() + 1 {
                break;
            }
            let Some(node) = self.arena.get(id) else {
                break;
            };
            if node.role == SemanticRole::TreeItem {
                return self.focus_to(Some(focused), id);
            }
            cursor = node.parent;
        }
        false
    }
}

/// Scope that traps `Tab`: the topmost visible dialog, else the view root.
///
/// "Topmost" is the last visible [`SemanticRole::Dialog`] in paint
/// (tree preorder) order — the one painted last owns the trap, and a
/// nested dialog wins over its parent. While a modal is open the pointer
/// cannot reach the page behind it, so the keyboard must not tab into it
/// either.
#[must_use]
pub(super) fn focus_scope(arena: &Arena) -> Option<NodeId> {
    let root = arena.root()?;
    let mut dialog = None;
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let Some(node) = arena.get(id) else {
            continue;
        };
        // An invisible or disabled subtree owns no scope: do not descend,
        // so an inert dialog cannot trap Tab (matching `collect_tab_stops`
        // and `can_hold_focus`).
        if !node.visible || node.disabled {
            continue;
        }
        if node.role == SemanticRole::Dialog {
            dialog = Some(id);
        }
        for &child in node.children.iter().rev() {
            stack.push(child);
        }
    }
    dialog.or(Some(root))
}

/// Topmost dismissible scope (Dialog/Menu/Popover in paint preorder)
/// for Escape dismissal (T28): the last visible such node, if any.
/// A popover is dismissible here but never becomes a Tab-trapping
/// `focus_scope`, so Escape closes it while Tab still leaves it.
#[must_use]
pub(super) fn dismiss_scope(arena: &Arena) -> Option<(NodeId, Option<NodeKey>)> {
    let root = arena.root()?;
    let mut found = None;
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let Some(node) = arena.get(id) else {
            continue;
        };
        // As in `focus_scope`: never descend into an invisible or disabled
        // subtree, so an inert dialog/menu cannot swallow Escape meant for
        // a visible scope.
        if !node.visible || node.disabled {
            continue;
        }
        if matches!(
            node.role,
            SemanticRole::Dialog | SemanticRole::Menu | SemanticRole::Popover
        ) {
            found = Some((id, node.key));
        }
        for &child in node.children.iter().rev() {
            stack.push(child);
        }
    }
    found
}
