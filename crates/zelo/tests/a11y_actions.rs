//! AccessKit action handling (T24b/T24c): Increment/Decrement step the
//! focused range control; Expand/Collapse activate only on a state
//! change.

use accesskit::{Action, ActionRequest, NodeId as AccessNodeId, TreeId};
use zelo::platform::PlatformApp;
use zelo::prelude::*;

struct A11yApp {
    steps: Vec<i32>,
    activations: usize,
    expanded: bool,
}

impl App for A11yApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(300.0).h(200.0).children([
            El::new()
                .role(SemanticRole::Slider)
                .key("vol")
                .label("Volume")
                .focusable(true)
                .numeric(0.5, 0.0, 1.0)
                .w(120.0)
                .h(20.0),
            El::button("Folder")
                .key("folder")
                .expanded(self.expanded)
                .w(120.0)
                .h(20.0),
        ])
    }
    fn on_event(&mut self, e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        match e {
            AppEvent::Step { direction, .. } => {
                self.steps.push(direction);
                Update::Rebuild
            }
            AppEvent::Activate { .. } => {
                self.activations += 1;
                self.expanded = !self.expanded;
                Update::Rebuild
            }
            _ => Update::None,
        }
    }
}

fn node_id_by_label(arena: &Arena, label: &str) -> NodeId {
    arena
        .iter()
        .find(|(_, n)| n.label.as_deref() == Some(label))
        .map(|(id, _)| id)
        .unwrap_or(NodeId::from_raw(0))
}

fn request(node: NodeId, action: Action) -> ActionRequest {
    ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: AccessNodeId(node.raw()),
        data: None,
    }
}

fn frame<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    let s = rt.viewport();
    let k = rt.scale_factor();
    rt.frame_with_dt(
        (s.width * k).round() as u32,
        (s.height * k).round() as u32,
        1.0 / 60.0,
    );
}

#[test]
fn increment_and_decrement_produce_step_events() {
    let mut rt = Runtime::new(
        A11yApp {
            steps: vec![],
            activations: 0,
            expanded: false,
        },
        Size::new(300.0, 200.0),
    );
    frame(&mut rt);
    let slider = node_id_by_label(rt.arena(), "Volume");
    let _ = PlatformApp::on_access_action(&mut rt, request(slider, Action::Increment));
    let _ = PlatformApp::on_access_action(&mut rt, request(slider, Action::Decrement));
    assert_eq!(rt.app().steps, vec![1, -1]);
}

#[test]
fn expand_and_collapse_are_idempotent() {
    let mut rt = Runtime::new(
        A11yApp {
            steps: vec![],
            activations: 0,
            expanded: false,
        },
        Size::new(300.0, 200.0),
    );
    frame(&mut rt);
    let folder = node_id_by_label(rt.arena(), "Folder");
    // Collapsed: Expand activates once (app flips state), again is a no-op
    // only after the view reflects the new state.
    let _ = PlatformApp::on_access_action(&mut rt, request(folder, Action::Expand));
    assert_eq!(
        rt.app().activations,
        1,
        "Expand on collapsed node activates"
    );
    frame(&mut rt);
    let folder = node_id_by_label(rt.arena(), "Folder");
    assert!(
        !PlatformApp::on_access_action(&mut rt, request(folder, Action::Expand)),
        "Expand on an expanded node is a no-op"
    );
    assert_eq!(rt.app().activations, 1);
    let _ = PlatformApp::on_access_action(&mut rt, request(folder, Action::Collapse));
    assert_eq!(rt.app().activations, 2);
}
