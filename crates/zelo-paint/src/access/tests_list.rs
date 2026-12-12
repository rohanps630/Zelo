//! Phase 6 (J2): list items announce selected, never toggled — a
//! toggled button is what macOS showed for the sidebar as a checkbox.

use super::*;
use zelo_core::{Node, SemanticRole};

#[test]
fn list_items_announce_selected_not_toggled() -> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        role: SemanticRole::Container,
        ..Node::default()
    })?;
    let list = arena.insert(Node {
        role: SemanticRole::List,
        label: Some("Pages".to_owned()),
        ..Node::default()
    })?;
    let item_current = arena.insert(Node {
        role: SemanticRole::ListItem,
        checked: Some(true),
        label: Some("Overview".to_owned()),
        ..Node::default()
    })?;
    let item_other = arena.insert(Node {
        role: SemanticRole::ListItem,
        checked: Some(false),
        label: Some("Text".to_owned()),
        ..Node::default()
    })?;
    arena.append_child(list, item_current)?;
    arena.append_child(list, item_other)?;
    arena.append_child(root, list)?;

    let update = build_tree_update(&arena, root, 1.0, None);
    let find = |id: NodeId| {
        update
            .nodes
            .iter()
            .find(|(node_id, _)| *node_id == access_node_id(id))
            .map(|(_, node)| node)
    };

    let list_node = find(list).ok_or("list missing")?;
    assert_eq!(list_node.role(), Role::List);
    assert_eq!(list_node.label(), Some("Pages"));
    let current = find(item_current).ok_or("current list item missing")?;
    assert_eq!(current.role(), Role::ListItem);
    assert_eq!(current.is_selected(), Some(true));
    assert_eq!(current.toggled(), None, "list items never announce toggled");
    assert!(current.supports_action(Action::Click));
    let other = find(item_other).ok_or("other list item missing")?;
    assert_eq!(other.is_selected(), Some(false));
    assert_eq!(other.toggled(), None);
    Ok(())
}
