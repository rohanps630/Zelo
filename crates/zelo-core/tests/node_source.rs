//! D10 storage proof: a default node carries no source location, and reuse
//! replaces the location without dirtying paint or layout.

use std::panic::Location;

use zelo_core::{DirtyFlags, Node};

#[test]
fn a_default_node_has_no_source() {
    assert!(
        Node::default().source().is_none(),
        "hand-built nodes have no construction site"
    );
}

#[cfg(debug_assertions)]
#[test]
fn reuse_replaces_the_location_and_dirties_nothing() {
    let here = Location::caller();
    let mut live = Node {
        source_location: Some(here),
        ..Node::default()
    };
    assert_eq!(live.source(), Some(here), "the stamped site round-trips");

    let mut next = live.clone();
    next.source_location = None;
    assert_eq!(
        live.reuse(next),
        DirtyFlags::NONE,
        "a new source location alone must not dirty paint or layout"
    );
    assert!(
        live.source().is_none(),
        "the rebuild's (absent) site replaced it"
    );
}
