//! Removed subtrees release their uploaded path ids for the runtime to
//! free (T37c): `remove_subtree` collects `Node::path` ids and
//! `take_detached_paths` drains them exactly once.

use zelo_core::{Arena, Color, Node, PathData, PathId, PathSegment, PathStyle, Point};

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
fn removing_a_subtree_releases_its_path_ids_once() -> Result<(), zelo_core::PhaseError> {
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

    arena.remove_subtree(child)?;
    let released = arena.take_detached_paths();
    assert_eq!(released, vec![first, second]);
    assert!(
        arena.take_detached_paths().is_empty(),
        "drain is exactly-once"
    );

    // Removing a pathless subtree releases nothing.
    let plain = arena.insert(Node::default())?;
    arena.append_child(root, plain)?;
    arena.remove_subtree(plain)?;
    assert!(arena.take_detached_paths().is_empty());
    let _ = PathId::from_raw(0);
    Ok(())
}
