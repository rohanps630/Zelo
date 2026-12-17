//! Regression for write-back over a wide parent: walking child IDs must
//! remain correct without cloning each node's child list.

use zelo_core::{Arena, FlexDirection, LayoutEngine, LayoutStyle, Node, PhaseError, Size};

#[test]
fn wide_layout_writes_back_every_child() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            width: Some(640.0),
            height: Some(480.0),
            direction: FlexDirection::Row,
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let mut children = Vec::new();
    for _ in 0..256 {
        let child = arena.insert(Node {
            layout: LayoutStyle {
                width: Some(10.0),
                height: Some(12.0),
                flex_shrink: 0.0,
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        arena.append_child(root, child)?;
        children.push(child);
    }

    let mut engine = LayoutEngine::new();
    engine.compute(&mut arena, root, Size::new(640.0, 480.0))?;
    assert!(children.iter().all(|id| arena.get(*id).is_some()));
    for (index, id) in children.iter().enumerate() {
        let node = arena.get(*id).ok_or(PhaseError::CycleOrDepthLimit)?;
        assert_eq!(node.bounds.x, index as f32 * 10.0);
        assert_eq!(node.bounds.y, 0.0);
        assert_eq!(node.bounds.width, 10.0);
        assert_eq!(node.bounds.height, 12.0);
    }
    Ok(())
}
