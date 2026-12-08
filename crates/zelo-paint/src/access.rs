//! Direct `NodeId` -> `AccessKit` tree sync built from the retained post-layout arena.

use accesskit::{
    Action, Node as AccessNode, NodeId as AccessNodeId, Rect as AccessRect, Role, Toggled, TreeId,
    TreeInfo, TreeUpdate,
};
use zelo_core::{Arena, NodeId, Rect, SemanticRole};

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
    let mut stack = vec![root];

    while let Some(id) = stack.pop() {
        let Some(node) = arena.get(id) else {
            continue;
        };
        if !node.visible {
            continue;
        }

        let mut access = AccessNode::new(access_role(node.role));
        // Name: the node's own label, or (for unlabeled controls wrapping
        // text children) a synthesis of descendant text, so a screen reader
        // never announces an empty name for a visible control.
        if let Some(ref label) = node.label {
            access.set_label(label.clone());
        } else if node.role.is_control()
            && let Some(synthesised) = descendant_text(arena, id)
        {
            access.set_label(synthesised);
        }
        // Value: only input-like roles carry a *value*; for buttons and
        // labels the same string is already the name, and announcing it
        // twice ("Add one, button, value Add one") is pure noise.
        if matches!(node.role, SemanticRole::TextInput | SemanticRole::Slider)
            && let Some(ref text) = node.text
        {
            access.set_value(text.clone());
        }
        access.set_bounds(access_bounds(node.bounds, scale_factor));

        let children: Vec<AccessNodeId> = node
            .children
            .iter()
            .filter(|child| arena.get(**child).is_some_and(|child| child.visible))
            .map(|child| access_node_id(*child))
            .collect();
        if !children.is_empty() {
            access.set_children(children);
        }

        if node.focusable && !node.disabled {
            access.add_action(Action::Focus);
        }
        if node.role.is_control() && node.role != SemanticRole::TextInput && !node.disabled {
            access.add_action(Action::Click);
        }
        if let Some(checked) = node.checked {
            // Toggled state is for on/off controls; selection state is for
            // choose-one rows. Announcing a tab as "toggle on" is wrong.
            match node.role {
                SemanticRole::Tab
                | SemanticRole::MenuItem
                | SemanticRole::TableRow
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
        if node.disabled {
            access.set_disabled();
        }

        nodes.push((access_node_id(id), access));
        for &child in node.children.iter().rev() {
            stack.push(child);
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

/// Concatenates visible descendant `Text` nodes (depth-first, space-joined,
/// capped) into a synthesised accessible name for an unlabeled control.
fn descendant_text(arena: &Arena, root: NodeId) -> Option<String> {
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
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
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
mod tests {
    use super::*;
    use zelo_core::{
        Edges, FlexDirection, FramePhase, LayoutStyle, Node, SemanticRole, Size, compute_layout,
    };

    #[test]
    fn accesskit_tree_mirrors_arena_ids_roles_and_bounds() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut arena = Arena::new();
        let root = arena.insert(Node {
            layout: LayoutStyle {
                direction: FlexDirection::Column,
                padding: Edges::all(10.0),
                gap: 8.0,
                ..LayoutStyle::default()
            },
            role: SemanticRole::Container,
            label: Some("Root".to_owned()),
            ..Node::default()
        })?;
        let button = arena.insert(Node {
            role: SemanticRole::Button,
            focusable: true,
            focused: true,
            label: Some("Save".to_owned()),
            text: Some("Save".to_owned()),
            layout: LayoutStyle {
                height: Some(32.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        let hidden = arena.insert(Node {
            visible: false,
            label: Some("Hidden".to_owned()),
            ..Node::default()
        })?;
        arena.append_child(root, button)?;
        arena.append_child(root, hidden)?;

        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(200.0, 100.0))?;
        arena.transition_phase(FramePhase::PaintReadOnly)?;

        let update = build_tree_update(&arena, root, 2.0, Some(button));
        assert_eq!(update.nodes.len(), 2, "hidden nodes stay out of the tree");
        assert_eq!(update.focus, access_node_id(button));

        let tree = update.tree.as_ref();
        assert_eq!(tree.map(|tree| tree.root), Some(access_node_id(root)));
        assert_eq!(
            tree.and_then(|tree| tree.toolkit_name.clone()),
            Some("Zelo".to_owned())
        );

        let root_access = update
            .nodes
            .iter()
            .find(|(id, _)| *id == access_node_id(root))
            .map(|(_, node)| node);
        assert_eq!(
            root_access.map(|node| node.role()),
            Some(Role::GenericContainer)
        );
        assert_eq!(
            root_access.map(|node| node.children()),
            Some(&[access_node_id(button)][..])
        );

        let button_access = update
            .nodes
            .iter()
            .find(|(id, _)| *id == access_node_id(button))
            .map(|(_, node)| node)
            .ok_or("button missing from tree")?;
        assert_eq!(button_access.role(), Role::Button);
        assert_eq!(button_access.label(), Some("Save"));
        assert_eq!(
            button_access.bounds(),
            Some(access_bounds(
                arena.get(button).map(|n| n.bounds).unwrap_or(Rect::ZERO),
                2.0
            ))
        );
        assert!(button_access.supports_action(Action::Click));
        assert!(button_access.supports_action(Action::Focus));
        Ok(())
    }

    #[test]
    fn accesskit_tree_carries_checked_numeric_expanded_and_disabled()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut arena = Arena::new();
        let root = arena.insert(Node {
            layout: LayoutStyle {
                direction: FlexDirection::Column,
                gap: 4.0,
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        let checkbox = arena.insert(Node {
            role: SemanticRole::Checkbox,
            focusable: true,
            label: Some("Checkbox".to_owned()),
            checked: Some(true),
            layout: LayoutStyle {
                height: Some(24.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        let slider = arena.insert(Node {
            role: SemanticRole::Slider,
            focusable: true,
            label: Some("Slider".to_owned()),
            numeric: Some(zelo_core::NumericValue::between(0.25, 0.0, 1.0)),
            layout: LayoutStyle {
                height: Some(24.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        let toggle = arena.insert(Node {
            role: SemanticRole::Switch,
            focusable: true,
            label: Some("Switch".to_owned()),
            checked: Some(false),
            expanded: Some(true),
            layout: LayoutStyle {
                height: Some(24.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        let disabled = arena.insert(Node {
            role: SemanticRole::Button,
            focusable: true,
            disabled: true,
            label: Some("Disabled".to_owned()),
            layout: LayoutStyle {
                height: Some(24.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        for child in [checkbox, slider, toggle, disabled] {
            arena.append_child(root, child)?;
        }

        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(200.0, 200.0))?;
        arena.transition_phase(FramePhase::PaintReadOnly)?;

        let update = build_tree_update(&arena, root, 2.0, None);
        let find = |id: NodeId| {
            update
                .nodes
                .iter()
                .find(|(node, _)| *node == access_node_id(id))
                .map(|(_, node)| node)
        };

        let check = find(checkbox).ok_or("checkbox missing from tree")?;
        assert_eq!(check.role(), Role::CheckBox);
        assert_eq!(check.toggled(), Some(Toggled::True));
        assert!(check.supports_action(Action::Click));

        let range = find(slider).ok_or("slider missing from tree")?;
        assert_eq!(range.role(), Role::Slider);
        assert_eq!(range.numeric_value(), Some(0.25));
        assert_eq!(range.min_numeric_value(), Some(0.0));
        assert_eq!(range.max_numeric_value(), Some(1.0));

        let switch = find(toggle).ok_or("switch missing from tree")?;
        assert_eq!(switch.role(), Role::Switch);
        assert_eq!(switch.toggled(), Some(Toggled::False));
        assert_eq!(switch.is_expanded(), Some(true));

        let summary = summarize(&update);
        assert_eq!(summary.nodes, 5);
        assert_eq!(
            summary.toggled, 2,
            "checkbox and switch announce a toggled state"
        );
        assert_eq!(summary.numeric, 1, "the slider announces its value");
        assert_eq!(
            summary.expanded, 1,
            "the switch announces its expanded state"
        );
        assert_eq!(summary.disabled, 1, "the disabled button announces it");

        let inert = find(disabled).ok_or("disabled button missing from tree")?;
        assert!(inert.is_disabled(), "disabled state reaches assistive tech");
        assert!(
            !inert.supports_action(Action::Click),
            "a disabled control offers no click action"
        );
        assert!(
            !inert.supports_action(Action::Focus),
            "a disabled control takes no focus"
        );
        Ok(())
    }

    #[test]
    fn selection_roles_announce_selected_not_toggled_and_names_synthesise()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut arena = Arena::new();
        let root = arena.insert(Node {
            role: SemanticRole::Container,
            layout: LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        // A checked tab: selected, never toggled.
        let tab = arena.insert(Node {
            role: SemanticRole::Tab,
            checked: Some(true),
            label: Some("Details".to_owned()),
            ..Node::default()
        })?;
        // A checked checkbox: toggled, never selected.
        let checkbox = arena.insert(Node {
            role: SemanticRole::Checkbox,
            checked: Some(false),
            label: Some("Accept".to_owned()),
            ..Node::default()
        })?;
        // An unlabeled button wrapping a text child: the name synthesises,
        // and the text is not duplicated as a value.
        let button = arena.insert(Node {
            role: SemanticRole::Button,
            focusable: true,
            ..Node::default()
        })?;
        let caption = arena.insert(Node {
            role: SemanticRole::Text,
            text: Some("Delete file".to_owned()),
            ..Node::default()
        })?;
        arena.append_child(button, caption)?;
        // A text input keeps its content as the value.
        let input = arena.insert(Node {
            role: SemanticRole::TextInput,
            label: Some("Email".to_owned()),
            text: Some("a@b.c".to_owned()),
            ..Node::default()
        })?;
        for child in [tab, checkbox, button, input] {
            arena.append_child(root, child)?;
        }

        let update = build_tree_update(&arena, root, 1.0, None);
        let find = |id: NodeId| {
            update
                .nodes
                .iter()
                .find(|(node_id, _)| *node_id == access_node_id(id))
                .map(|(_, node)| node)
        };
        let tab = find(tab).ok_or("tab missing")?;
        assert_eq!(tab.is_selected(), Some(true));
        assert_eq!(tab.toggled(), None, "tabs never announce toggled");

        let checkbox = find(checkbox).ok_or("checkbox missing")?;
        assert_eq!(checkbox.toggled(), Some(Toggled::False));
        assert_eq!(checkbox.is_selected(), None);

        let button = find(button).ok_or("button missing")?;
        assert_eq!(
            button.label(),
            Some("Delete file"),
            "unlabeled controls take their name from descendant text"
        );
        assert_eq!(
            button.value(),
            None,
            "button text is not duplicated as value"
        );

        let input = find(input).ok_or("input missing")?;
        assert_eq!(input.value(), Some("a@b.c"), "inputs keep their value");
        Ok(())
    }
}
