//! P1-09 root-identity tests: a changed scoped root key replaces the
//! root node and tears down the old identity's state; an unchanged key
//! keeps the same root.

use zelo::prelude::*;
use zelo_harness::{Agent, HarnessTarget};

struct RootKeyApp {
    key: &'static str,
    hot: bool,
}

impl RootKeyApp {
    fn new(key: &'static str) -> Self {
        Self { key, hot: true }
    }
}

impl App for RootKeyApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let root = col().key(self.key).w(200.0).h(100.0);
        if self.hot {
            root.child(
                El::button("Go")
                    .key("go")
                    .w(80.0)
                    .h(30.0)
                    .hover_bg(Color::rgb(200, 0, 0)),
            )
        } else {
            root.child(El::new().key("other").w(80.0).h(30.0))
        }
    }
}

fn root_key(agent: &Agent<Runtime<RootKeyApp>>) -> Option<NodeKey> {
    agent
        .target()
        .root()
        .and_then(|root| agent.arena().get(root))
        .and_then(|node| node.key)
}

fn root_agent() -> Agent<Runtime<RootKeyApp>> {
    let mut agent = Agent::new(
        Runtime::new(RootKeyApp::new("a"), Size::new(200.0, 100.0)),
        1.0,
    );
    agent.frame();
    agent
}

#[test]
fn changed_root_key_replaces_root_node() {
    let mut agent = root_agent();
    let first = agent.target().root();
    assert!(first.is_some(), "the root mounted");
    let first_key = root_key(&agent);
    agent.target_mut().app_mut().key = "b";
    agent.target_mut().rebuild();
    agent.frame();
    let second = agent.target().root();
    assert_ne!(second, first, "a changed scoped root key replaces the root");
    assert_ne!(root_key(&agent), first_key);
}

#[test]
fn runtime_root_key_matches_arena_after_every_rebuild() {
    let mut agent = root_agent();
    for key in ["b", "c", "a"] {
        agent.target_mut().app_mut().key = key;
        agent.target_mut().rebuild();
        agent.frame();
        assert_eq!(
            agent.target().root_key(),
            root_key(&agent),
            "the runtime's root key is the arena root's key (key {key})"
        );
    }
}

#[test]
fn root_replacement_drops_old_focus_and_press() -> Result<(), zelo_harness::HarnessError> {
    let mut agent = root_agent();
    agent.press_key(Key::Tab)?;
    assert!(
        agent.target().focused_key().is_some(),
        "Tab focused the button inside the old root"
    );
    agent.target_mut().app_mut().key = "b";
    agent.target_mut().rebuild();
    agent.frame();
    assert_eq!(
        agent.target().focused_key(),
        None,
        "replacing the root drops focus bound to the old identity"
    );
    assert_eq!(agent.target().pressed_label(), None);
    Ok(())
}

#[test]
fn root_replacement_prunes_old_motion_and_transitions() {
    let mut agent = root_agent();
    let point = agent.label_center("Go").unwrap_or(Point::ZERO);
    agent.target_mut().pointer_move(point);
    agent.frame();
    agent.target_mut().app_mut().key = "b";
    agent.target_mut().rebuild();
    agent.frame();
    // Nothing from the old subtree keeps animating or repainting.
    agent.frame();
    assert!(
        agent.is_quiescent(),
        "no stale motion or transition survives the replacement"
    );
}

#[test]
fn unchanged_root_key_preserves_identity() {
    let mut agent = root_agent();
    let first = agent.target().root();
    let first_key = root_key(&agent);
    agent.target_mut().rebuild();
    agent.frame();
    assert_eq!(agent.target().root(), first, "the same root node is reused");
    assert_eq!(root_key(&agent), first_key);
}
