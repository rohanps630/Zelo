//! Direct `NodeId` -> `AccessKit` tree sync built from the retained post-layout arena.

use accesskit::{
    Action, Node as AccessNode, NodeId as AccessNodeId, Rect as AccessRect, Role, TextPosition,
    TextSelection, Toggled, TreeId, TreeInfo, TreeUpdate,
};
use zelo_core::{Arena, Live, NodeId, Point, Rect, SemanticRole};

/// Maps an arena [`NodeId`] one-to-one onto its AccessKit identity.
#[must_use]
pub fn access_node_id(id: NodeId) -> AccessNodeId {
    AccessNodeId(id.raw())
}

/// Maps a Zelo semantic role onto its AccessKit counterpart.
#[must_use]
pub fn access_role(role: SemanticRole) -> Role {
    match role {
        SemanticRole::Container => Role::GenericContainer,
        SemanticRole::Text => Role::Label,
        SemanticRole::Button => Role::Button,
        SemanticRole::Checkbox => Role::CheckBox,
        SemanticRole::Radio => Role::RadioButton,
        SemanticRole::Switch => Role::Switch,
        SemanticRole::Slider => Role::Slider,
        SemanticRole::Tab => Role::Tab,
        SemanticRole::Menu => Role::Menu,
        SemanticRole::MenuItem => Role::MenuItem,
        SemanticRole::TextInput => Role::TextInput,
        SemanticRole::ScrollView => Role::ScrollView,
        SemanticRole::Dialog => Role::Dialog,
        SemanticRole::Heading => Role::Heading,
        SemanticRole::TreeItem => Role::TreeItem,
        SemanticRole::TableRow => Role::Row,
        SemanticRole::ProgressBar => Role::ProgressIndicator,
        SemanticRole::ComboBox => Role::ComboBox,
        SemanticRole::RadioGroup => Role::RadioGroup,
        SemanticRole::List => Role::List,
        SemanticRole::ListItem => Role::ListItem,
        SemanticRole::Table => Role::Table,
        SemanticRole::Cell => Role::Cell,
        SemanticRole::ColumnHeader => Role::ColumnHeader,
        SemanticRole::Group => Role::Group,
        SemanticRole::Popover => Role::Dialog,
    }
}

/// Scales a logical rect into physical pixels, which is what AccessKit expects.
#[must_use]
pub fn access_bounds(bounds: Rect, scale_factor: f32) -> AccessRect {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    AccessRect {
        x0: f64::from(bounds.x * scale),
        y0: f64::from(bounds.y * scale),
        x1: f64::from(bounds.right() * scale),
        y1: f64::from(bounds.bottom() * scale),
    }
}

/// Builds a full `AccessKit` tree update from the post-layout arena.
///
/// Every visible arena node maps one-to-one onto an AccessKit node, so assistive
/// technologies, hit-testing, and the harness all read the same node identity.
#[must_use]
pub fn build_tree_update(
    arena: &Arena,
    root: NodeId,
    scale_factor: f32,
    focus: Option<NodeId>,
) -> TreeUpdate {
    let root_id = access_node_id(root);
    let mut nodes: Vec<(AccessNodeId, AccessNode)> = Vec::new();
    // Paint offsets above `root` (only present when the update starts
    // below the arena root) seed the accumulation, so every node's
    // published bounds match `zelo_core::effective_bounds`.
    let mut root_parent_offset = Point::ZERO;
    let mut cursor = arena.get(root).and_then(|node| node.parent);
    let mut steps = 0_usize;
    while let Some(id) = cursor {
        steps += 1;
        if steps > arena.len() + 1 {
            break;
        }
        let Some(parent) = arena.get(id) else {
            break;
        };
        root_parent_offset = root_parent_offset + parent.offset;
        cursor = parent.parent;
    }
    // Each stack entry carries the parent's accumulated paint offset and
    // whether an ancestor was disabled — a disabled ancestor suppresses
    // every descendant action exactly like the disabled node itself
    // (P1-10). A node's own offset is added when it is popped, keeping
    // the whole build O(n) instead of walking ancestors per node.
    let root_inherited_disabled = false;
    let mut stack = vec![(root, root_parent_offset, root_inherited_disabled)];

    while let Some((id, parent_offset, inherited_disabled)) = stack.pop() {
        let Some(node) = arena.get(id) else {
            continue;
        };
        if !node.visible {
            continue;
        }
        let total_offset = parent_offset + node.offset;
        // Inherited enabled state: a disabled ancestor disables the whole
        // subtree, so descendant actions must not be advertised.
        let disabled = inherited_disabled || node.disabled;

        let mut access = AccessNode::new(access_role(node.role));
        // Name: the node's own label, or (for unlabeled controls wrapping
        // text children) a synthesis of descendant text, so a screen reader
        // never announces an empty name for a visible control.
        let accessible_name = match &node.label {
            Some(label) => Some(label.clone()),
            None if node.role.is_control() => descendant_text(arena, id),
            None => None,
        };
        if let Some(ref name) = accessible_name {
            access.set_label(name.clone());
        }
        // Value: only input-like roles carry a *value*; for buttons and
        // labels the same string is already the name, and announcing it
        // twice ("Add one, button, value Add one") is pure noise.
        if matches!(node.role, SemanticRole::TextInput | SemanticRole::Slider)
            && let Some(ref text) = node.text
        {
            access.set_value(text.clone());
        }
        // Text selection (T24e): the node's byte range publishes as
        // character indices addressing the node itself (single-run
        // model — Zelo nodes carry one text string, so there are no
        // TextRun children to address). Collapsed ranges publish as a
        // degenerate caret selection.
        if matches!(node.role, SemanticRole::TextInput | SemanticRole::Text)
            && let (Some(text), Some((start, end))) = (&node.text, node.selection)
        {
            // P2-10: a backward selection publishes anchor at the range's
            // end and focus at its start, so AT sees — and round-trips
            // through `SetTextSelection` — the direction the normalized
            // paint range drops.
            let (anchor, focus) = if node.selection_backward && start != end {
                (end, start)
            } else {
                (start, end)
            };
            access.set_text_selection(TextSelection {
                anchor: TextPosition {
                    node: access_node_id(id),
                    character_index: byte_to_character_index(text, anchor),
                },
                focus: TextPosition {
                    node: access_node_id(id),
                    character_index: byte_to_character_index(text, focus),
                },
            });
        }
        access.set_bounds(access_bounds(
            node.bounds.translated(total_offset),
            scale_factor,
        ));

        // One name per labelled control (V6-22): a `Text` child whose
        // text/label equals its parent control's accessible name is
        // not exposed at all — the arena keeps the node (it paints),
        // but assistive technology announced it twice ("Agree,
        // checkbox, Agree"). The same rule covers an unlabeled
        // control whose synthesised name came from that child.
        let dup_name = node
            .role
            .is_control()
            .then_some(accessible_name.as_deref())
            .flatten();
        let effective: Vec<NodeId> = node
            .children
            .iter()
            .copied()
            .filter(|child| arena.get(*child).is_some_and(|child| child.visible))
            .filter(|child| !is_duplicate_name_child(arena, *child, dup_name))
            .collect();
        let children: Vec<AccessNodeId> = effective
            .iter()
            .map(|child| access_node_id(*child))
            .collect();
        if !children.is_empty() {
            access.set_children(children);
        }

        // Advertised actions follow the role (T24d): every handler below
        // has a matching request path in the runtime — no dead actions.
        if node.focusable && !disabled {
            access.add_action(Action::Focus);
        }
        if node.role.is_control() && node.role != SemanticRole::TextInput && !disabled {
            access.add_action(Action::Click);
        }
        if node.role == SemanticRole::Dialog {
            access.set_modal();
        }
        if node.role == SemanticRole::Slider && !disabled {
            access.add_action(Action::Increment);
            access.add_action(Action::Decrement);
        }
        if node.role == SemanticRole::TextInput && !disabled && node.text.is_some() {
            access.add_action(Action::SetTextSelection);
        }
        if !disabled && let Some(expanded) = node.expanded {
            if expanded {
                access.add_action(Action::Collapse);
            } else {
                access.add_action(Action::Expand);
            }
        }
        if let Some(checked) = node.checked {
            // Toggled state is for on/off controls; selection state is for
            // choose-one rows. Announcing a tab as "toggle on" is wrong.
            match node.role {
                SemanticRole::Tab
                | SemanticRole::MenuItem
                | SemanticRole::TableRow
                | SemanticRole::ListItem
                | SemanticRole::TreeItem => access.set_selected(checked),
                _ => access.set_toggled(Toggled::from(checked)),
            }
        }
        if let Some(numeric) = node.numeric {
            access.set_numeric_value(numeric.value);
            if let Some(min) = numeric.min {
                access.set_min_numeric_value(min);
            }
            if let Some(max) = numeric.max {
                access.set_max_numeric_value(max);
            }
        }
        if let Some(expanded) = node.expanded {
            access.set_expanded(expanded);
        }
        if let Some(level) = node.level {
            access.set_level(level as usize);
        }
        if node.invalid {
            access.set_invalid(accesskit::Invalid::True);
        }
        if node.required {
            access.set_required();
        }
        if let Some(description) = &node.description {
            access.set_description(description.clone());
        }
        if let Some(live) = node.live {
            access.set_live(match live {
                Live::Polite => accesskit::Live::Polite,
                Live::Assertive => accesskit::Live::Assertive,
            });
        }
        if disabled {
            access.set_disabled();
        }

        nodes.push((access_node_id(id), access));
        for &child in effective.iter().rev() {
            stack.push((child, total_offset, disabled));
        }
    }

    let mut tree = TreeInfo::new(root_id);
    tree.toolkit_name = Some("Zelo".to_owned());
    tree.toolkit_version = Some(env!("CARGO_PKG_VERSION").to_owned());

    TreeUpdate {
        nodes,
        tree: Some(tree),
        tree_id: TreeId::ROOT,
        focus: access_node_id(focus.unwrap_or(root)),
    }
}

/// True when `child` is a `Text` node repeating its parent control's
/// accessible name (the labelled checkbox/radio row shape: the row
/// carries the label, a text child paints the same words).
pub fn is_duplicate_name_child(arena: &Arena, child: NodeId, parent_name: Option<&str>) -> bool {
    let Some(name) = parent_name else {
        return false;
    };
    arena.get(child).is_some_and(|child| {
        child.role == SemanticRole::Text
            && (child.text.as_deref() == Some(name) || child.label.as_deref() == Some(name))
    })
}

/// Converts a byte offset in `text` to a character index, flooring a
/// mid-character byte to the preceding character boundary and clamping
/// past-the-end offsets to the text length.
fn byte_to_character_index(text: &str, byte: usize) -> usize {
    let mut byte = byte.min(text.len());
    while byte > 0 && !text.is_char_boundary(byte) {
        byte -= 1;
    }
    text[..byte].chars().count()
}

/// Concatenates visible descendant `Text` nodes (depth-first, space-joined,
/// capped) into a synthesised accessible name for an unlabeled control.
pub fn descendant_text(arena: &Arena, root: NodeId) -> Option<String> {
    const MAX_NAME_CHARS: usize = 256;
    let mut parts: Vec<String> = Vec::new();
    let mut total = 0_usize;
    let mut stack: Vec<NodeId> = Vec::new();
    if let Some(node) = arena.get(root) {
        stack.extend(node.children.iter().rev().copied());
    }
    while let Some(id) = stack.pop() {
        let Some(node) = arena.get(id) else {
            continue;
        };
        if !node.visible {
            continue;
        }
        if node.role == SemanticRole::Text {
            let part = node.text.clone().or_else(|| node.label.clone());
            if let Some(part) = part.filter(|part| !part.is_empty()) {
                total += part.chars().count();
                if total <= MAX_NAME_CHARS {
                    parts.push(part);
                }
            }
        }
        for &child in node.children.iter().rev() {
            stack.push(child);
        }
        if total > MAX_NAME_CHARS {
            break;
        }
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// What an `AccessKit` tree update announces, for `zelo check` and `zelo doctor`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct AccessSummary {
    /// Nodes present in the update.
    pub nodes: usize,
    /// Nodes announcing a checked or pressed state.
    pub toggled: usize,
    /// Nodes announcing a numeric value.
    pub numeric: usize,
    /// Nodes announcing an expanded or collapsed state.
    pub expanded: usize,
    /// Nodes announcing that they are disabled.
    pub disabled: usize,
}

/// Counts the accessibility state carried by `update`.
#[must_use]
pub fn summarize(update: &TreeUpdate) -> AccessSummary {
    let mut summary = AccessSummary {
        nodes: update.nodes.len(),
        ..AccessSummary::default()
    };
    for (_, node) in &update.nodes {
        if node.toggled().is_some() {
            summary.toggled = summary.toggled.saturating_add(1);
        }
        if node.numeric_value().is_some() {
            summary.numeric = summary.numeric.saturating_add(1);
        }
        if node.is_expanded().is_some() {
            summary.expanded = summary.expanded.saturating_add(1);
        }
        if node.is_disabled() {
            summary.disabled = summary.disabled.saturating_add(1);
        }
    }
    summary
}

#[cfg(test)]
#[path = "access/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "access/tests_selection.rs"]
mod tests_selection;

#[cfg(test)]
#[path = "access/tests_level.rs"]
mod tests_level;

#[cfg(test)]
#[path = "access/tests_list.rs"]
mod tests_list;
