//! R07 layout-retry tests: a failed layout independently requests one
//! bounded retry frame, and the retry succeeds without new input.

use zelo_core::Size;
use zelo_core::{DirtyFlags, NodeKey, OverlaySide, Point};
use zelo_kit::{El, button, col, text};

use super::super::{App, AppEvent, Cx, PresentScope, Update};
use super::Runtime;

struct Simple;

impl App for Simple {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(100.0).h(50.0).child(text("hi"))
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn runtime_layout_failure_requests_another_frame() {
    let mut rt = Runtime::new(Simple, Size::new(200.0, 100.0));
    rt.layout.inject_layout_failure_for_test(true);
    rt.frame(200, 100);
    assert!(
        rt.last_error().is_some_and(|e| e.contains("layout")),
        "the failed layout is reported"
    );
    assert!(
        rt.wants_frame(),
        "a failed layout independently requests a retry frame (R07)"
    );
    assert_eq!(
        rt.last_present(),
        PresentScope::None,
        "a failed layout frame presents nothing new"
    );
    // Bounded: a persistent failure stops demanding retries.
    rt.frame(200, 100);
    assert!(
        !rt.wants_frame(),
        "the retry is bounded, never a permanent failure loop"
    );
}

#[test]
fn layout_retry_succeeds_without_new_input() {
    let mut rt = Runtime::new(Simple, Size::new(200.0, 100.0));
    rt.layout.inject_layout_failure_for_test(true);
    rt.frame(200, 100);
    assert!(rt.wants_frame());
    rt.layout.inject_layout_failure_for_test(false);
    rt.frame(200, 100);
    assert!(
        rt.last_error().is_none(),
        "the retry clears the error with no new input"
    );
    assert!(!rt.wants_frame(), "the successful retry settles");
}

#[test]
fn failed_layout_preserves_required_dirty_state() {
    let mut rt = Runtime::new(Simple, Size::new(200.0, 100.0));
    rt.layout.inject_layout_failure_for_test(true);
    rt.frame(200, 100);
    // The layout cache was not published: the retry recomputes the same
    // inputs and lands the geometry a clean pass produces.
    rt.layout.inject_layout_failure_for_test(false);
    rt.frame(200, 100);
    let bounds = rt
        .root()
        .and_then(|id| rt.arena().get(id))
        .map(|node| node.bounds);
    let mut fresh = Runtime::new(Simple, Size::new(200.0, 100.0));
    fresh.frame(200, 100);
    let expected = fresh
        .root()
        .and_then(|id| fresh.arena().get(id))
        .map(|node| node.bounds);
    assert!(bounds.is_some(), "the retry laid the tree out");
    assert_eq!(bounds, expected, "the retry restores the expected geometry");
}

#[test]
fn stalled_layout_retries_after_viewport_work() {
    let mut rt = Runtime::new(Simple, Size::new(200.0, 100.0));
    rt.layout.inject_layout_failure_for_test(true);
    for _ in 0..3 {
        rt.frame(200, 100);
    }
    assert!(!rt.wants_frame(), "persistent failures reach the retry cap");
    rt.layout.inject_layout_failure_for_test(false);
    rt.set_viewport(Size::new(210.0, 100.0), 1.0);
    rt.frame(210, 100);
    assert!(
        rt.last_error().is_none(),
        "new viewport work retries layout"
    );
    assert!(
        !rt.layout_stalled,
        "successful transaction clears stalled state"
    );
}

#[test]
fn stalled_layout_retries_after_layout_epoch_changes() {
    let mut rt = Runtime::new(Simple, Size::new(200.0, 100.0));
    rt.layout.inject_layout_failure_for_test(true);
    for _ in 0..3 {
        rt.frame(200, 100);
    }
    assert!(rt.layout_stalled);
    rt.layout.inject_layout_failure_for_test(false);
    let root = rt.root();
    assert!(root.is_some(), "the simple app has a root");
    let Some(root) = root else { return };
    assert!(
        rt.arena
            .mark_dirty(root, zelo_core::DirtyFlags::LAYOUT)
            .is_ok(),
        "outside a frame, layout dirt is accepted"
    );
    assert!(
        rt.wants_frame(),
        "new layout epoch re-arms frame demand immediately"
    );
    rt.frame(200, 100);
    assert!(!rt.layout_stalled, "changed layout epoch re-arms layout");
    assert!(rt.last_error().is_none(), "new work completes successfully");
}

struct Anchored;

impl App for Anchored {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col()
            .key("root")
            .w(240.0)
            .h(120.0)
            .child(button("anchor").key("anchor").w(70.0).h(28.0))
            .child(
                col()
                    .key("tip")
                    .w(80.0)
                    .h(36.0)
                    .anchor(NodeKey::path(&["root", "anchor"]), OverlaySide::Below),
            )
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn anchor_relayout_failure_fails_transaction_and_recovers() {
    let mut rt = Runtime::new(Anchored, Size::new(240.0, 120.0));
    rt.frame(240, 120);
    let anchor_key = NodeKey::path(&["root", "anchor"]);
    let anchor = rt.node_by_key(anchor_key);
    assert!(anchor.is_some(), "the initial anchored tree is mounted");
    let Some(anchor) = anchor else {
        return;
    };
    let epoch = rt.arena.layout_epoch();
    assert!(rt.surface_valid());
    let prior_surface = rt.renderer.surface().pixels().to_vec();
    if let Ok(Some(node)) = rt.arena.get_mut(anchor) {
        node.offset = Point::new(45.0, 0.0);
    }
    assert!(rt.arena.mark_dirty(anchor, DirtyFlags::TRANSFORM).is_ok());
    assert_eq!(
        rt.arena.layout_epoch(),
        epoch,
        "transform dirt skips main layout"
    );
    rt.layout.inject_layout_failure_for_test(true);
    rt.frame(240, 120);
    assert_eq!(
        rt.layout_failures, 1,
        "anchor failure counts once per transaction"
    );
    assert_eq!(
        rt.last_present(),
        PresentScope::None,
        "failed transaction paints nothing"
    );
    assert!(
        !rt.surface_valid(),
        "a pending upload must wait for recovery"
    );
    assert_eq!(
        rt.renderer.surface().pixels(),
        prior_surface,
        "previous pixels remain intact"
    );

    rt.layout.inject_layout_failure_for_test(false);
    rt.frame(240, 120);
    assert_eq!(
        rt.layout_failures, 0,
        "successful anchor retry resets the budget"
    );
    assert!(rt.surface_valid());
    assert_ne!(
        rt.last_present(),
        PresentScope::None,
        "recovery repaints the moved overlay"
    );
}
