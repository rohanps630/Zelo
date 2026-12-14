//! Paths are app-owned and are not released by subtree removal
//! (PL-0003 phase 2): `remove_subtree` drops the nodes carrying
//! `Node::path` ids, but the uploaded paths stay in the app's store so
//! re-showing the same `PathId` later still paints. Apps release a path
//! explicitly (see `Cx::remove_path` in `zelo`).

use zelo_core::{Arena, Color, Node, PathData, PathSegment, PathStyle, Point};

fn triangle() -> PathData {
    PathData {
        segments: vec![
            PathSegment::MoveTo(Point::new(0.0, 0.0)),
            PathSegment::LineTo(Point::new(10.0, 0.0)),
            PathSegment::LineTo(Point::new(0.0, 10.0)),
            PathSegment::Close,
        ],
        style: PathStyle::Fill(Color::WHITE),
    }
}

#[test]
fn removing_a_subtree_with_paths_removes_the_nodes_but_not_the_paths()
-> Result<(), zelo_core::PhaseError> {
    let mut store = zelo_core::PathStore::new();
    let first = store.insert(triangle());
    let second = store.insert(triangle());
    let (first, second) = match (first, second) {
        (Some(a), Some(b)) => (a, b),
        _ => return Err(zelo_core::PhaseError::CycleOrDepthLimit),
    };

    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    let child = arena.insert(Node {
        path: Some(first),
        ..Node::default()
    })?;
    let grandchild = arena.insert(Node {
        path: Some(second),
        ..Node::default()
    })?;
    arena.append_child(root, child)?;
    arena.append_child(child, grandchild)?;
    assert_eq!(arena.len(), 3);

    let removed = arena.remove_subtree(child)?;
    assert_eq!(removed, 2, "child and grandchild nodes are removed");
    assert_eq!(arena.len(), 1, "only the root remains");
    assert!(arena.get(child).is_none());
    assert!(arena.get(grandchild).is_none());

    // App-owned paths survive the unmount untouched.
    assert!(store.get(first).is_some(), "first path survives removal");
    assert!(store.get(second).is_some(), "second path survives removal");
    assert_eq!(store.len(), 2);
    Ok(())
}
