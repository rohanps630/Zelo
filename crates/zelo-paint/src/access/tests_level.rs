//! Tree level publication (T28e): a node's `level` reaches the
//! AccessKit node as its zero-based `level` property; nodes without
//! a level publish none.

use super::*;
use zelo_core::{FramePhase, Node, SemanticRole, Size, compute_layout};

struct Fixture {
    arena: Arena,
    root: NodeId,
    deep: NodeId,
    plain: NodeId,
}

fn fixture() -> Result<Fixture, Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        role: SemanticRole::Container,
        ..Node::default()
    })?;
    let deep = arena.insert(Node {
        role: SemanticRole::TreeItem,
        label: Some("deep".to_owned()),
        level: Some(2),
        expanded: Some(true),
        ..Node::default()
    })?;
    let plain = arena.insert(Node {
        role: SemanticRole::TreeItem,
        label: Some("plain".to_owned()),
        ..Node::default()
    })?;
    for child in [deep, plain] {
        arena.append_child(root, child)?;
    }
    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(300.0, 200.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    Ok(Fixture {
        arena,
        root,
        deep,
        plain,
    })
}

fn access_level(fixture: &Fixture, id: NodeId) -> Option<usize> {
    let update = build_tree_update(&fixture.arena, fixture.root, 1.0, None);
    update
        .nodes
        .iter()
        .find(|(node_id, _)| *node_id == access_node_id(id))
        .and_then(|(_, node)| node.level())
}

#[test]
fn node_level_publishes_to_accesskit() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = fixture()?;
    assert_eq!(
        access_level(&fixture, fixture.deep),
        Some(2),
        "the node's zero-based level reaches the access node"
    );
    Ok(())
}

#[test]
fn unset_level_publishes_nothing() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = fixture()?;
    assert_eq!(
        access_level(&fixture, fixture.plain),
        None,
        "no level set, no level published"
    );
    Ok(())
}
