//! D3 storage proof: a reused node carries the rebuilt field-instance id,
//! clears it when the view stops stamping one, and never dirties paint or
//! layout just because the id changed.

use zelo_core::{DirtyFlags, FieldId, Node};

fn id(raw: u64) -> FieldId {
    FieldId::from_raw(raw)
}

fn node_with(field_id: FieldId) -> Node {
    let mut node = Node::default();
    node.set_field_id(Some(field_id));
    node
}

#[test]
fn a_reused_node_carries_the_new_field_id() {
    let mut live = node_with(id(1));

    let mut next = live.clone();
    next.set_field_id(Some(id(2)));

    assert_eq!(
        live.reuse(next),
        DirtyFlags::NONE,
        "a new field id alone must not dirty paint or layout"
    );
    assert_eq!(
        live.field_id(),
        Some(id(2)),
        "the rebuilt id replaced the stale one"
    );
}

#[test]
fn a_rebuild_that_drops_the_stamp_clears_it() {
    let mut live = node_with(id(7));

    let mut next = live.clone();
    next.set_field_id(None);

    assert_eq!(live.reuse(next), DirtyFlags::NONE);
    assert!(
        live.field_id().is_none(),
        "a node that stops painting a TextEdit stops routing to it"
    );
}

#[test]
fn the_raw_counter_round_trips() {
    assert_eq!(FieldId::from_raw(42).raw(), 42);
}
