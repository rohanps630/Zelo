//! D1 storage proof: `Node::reuse` carries the rebuilt message onto the live
//! node, replaces a stale payload, and never earns dirty flags on its own.
//!
//! Change detection compares properties, never the message closure: a closure
//! cannot be compared, and a fresh payload is not a visual change.

use zelo_core::{DirtyFlags, ElMessage, Node};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Delete(u64),
}

fn payload(message: &ElMessage) -> Option<Msg> {
    message.instantiate().downcast_ref::<Msg>().cloned()
}

#[test]
fn a_reused_node_carries_the_new_message_not_a_stale_one() -> Result<(), Box<dyn std::error::Error>>
{
    let mut live = Node {
        message: Some(ElMessage::new(Msg::Delete(1))),
        ..Node::default()
    };

    let mut next = live.clone();
    next.message = Some(ElMessage::new(Msg::Delete(2)));

    assert_eq!(
        live.reuse(next),
        DirtyFlags::NONE,
        "a new message alone must not dirty paint or layout"
    );
    let live_message = live
        .message
        .as_ref()
        .ok_or("the message must survive reuse")?;
    assert_eq!(
        payload(live_message),
        Some(Msg::Delete(2)),
        "the rebuilt payload replaced the stale one"
    );
    Ok(())
}

#[test]
fn a_rebuild_that_drops_the_message_clears_it() {
    let mut live = Node {
        message: Some(ElMessage::new(Msg::Delete(1))),
        ..Node::default()
    };

    let mut next = live.clone();
    next.message = None;

    assert_eq!(live.reuse(next), DirtyFlags::NONE);
    assert!(
        live.message.is_none(),
        "removing .on_press from the view removes the delivery"
    );
}

#[test]
fn every_activation_gets_a_fresh_clone() -> Result<(), Box<dyn std::error::Error>> {
    let message = ElMessage::new(Msg::Delete(7));
    let first = payload(&message).ok_or("first clone")?;
    let second = payload(&message).ok_or("second clone")?;
    assert_eq!(first, second);
    assert_eq!(first, Msg::Delete(7));
    Ok(())
}

#[test]
fn debug_never_prints_the_payload() {
    let node = Node {
        message: Some(ElMessage::new(Msg::Delete(99))),
        ..Node::default()
    };
    let rendered = format!("{node:?}");
    assert!(rendered.contains("ElMessage(..)"), "got {rendered}");
    assert!(
        !rendered.contains("Delete"),
        "semantic dumps and goldens must never see the payload: {rendered}"
    );
}
