//! AccessKit `SetTextSelection` handling (T24e): character indices in
//! the request become byte offsets in the delivered event; malformed
//! or inoperable requests are refused without dispatching.

use accesskit::{
    Action, ActionData, ActionRequest, NodeId as AccessNodeId, TextPosition, TextSelection, TreeId,
};
use zelo::platform::PlatformApp;
use zelo::prelude::*;

/// "héllo": character indices h=0, é=1, l=2, l=3, o=4 (end=5);
/// byte offsets h=0, é=1, l=3, l=4, o=5 (end=6).
struct SelectionApp {
    seen: Vec<(usize, usize)>,
    range: (usize, usize),
}

impl SelectionApp {
    fn new() -> Self {
        Self {
            seen: Vec::new(),
            range: (0, 0),
        }
    }
}

impl App for SelectionApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(300.0).h(200.0).children([
            El::new()
                .role(SemanticRole::TextInput)
                .key("name")
                .label("Name")
                .focusable(true)
                .text_display("héllo")
                .selection(Some(self.range))
                .w(160.0)
                .h(24.0),
            El::new()
                .role(SemanticRole::TextInput)
                .key("off")
                .label("Off")
                .focusable(false)
                .disabled(true)
                .text_display("héllo")
                .selection(Some((0, 0)))
                .w(160.0)
                .h(24.0),
            El::button("Plain").key("plain").w(120.0).h(24.0),
        ])
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        match event {
            AppEvent::SetTextSelection { anchor, focus, .. } => {
                self.seen.push((anchor, focus));
                self.range = (anchor.min(focus), anchor.max(focus));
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

fn selection_request(
    target: NodeId,
    anchor_node: NodeId,
    anchor: usize,
    focus: usize,
) -> ActionRequest {
    ActionRequest {
        action: Action::SetTextSelection,
        target_tree: TreeId::ROOT,
        target_node: AccessNodeId(target.raw()),
        data: Some(ActionData::SetTextSelection(TextSelection {
            anchor: TextPosition {
                node: AccessNodeId(anchor_node.raw()),
                character_index: anchor,
            },
            focus: TextPosition {
                node: AccessNodeId(anchor_node.raw()),
                character_index: focus,
            },
        })),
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
fn character_indices_become_byte_offsets() {
    let mut rt = Runtime::new(SelectionApp::new(), Size::new(300.0, 200.0));
    frame(&mut rt);
    let name = node_id_by_label(rt.arena(), "Name");
    // Characters 1..4 ("éll") are bytes 1..5.
    assert!(PlatformApp::on_access_action(
        &mut rt,
        selection_request(name, name, 1, 4)
    ));
    assert_eq!(rt.app().seen, vec![(1, 5)], "event carries byte offsets");
    frame(&mut rt);
    let name = node_id_by_label(rt.arena(), "Name");
    assert_eq!(
        rt.arena().get(name).map(|n| n.selection),
        Some(Some((1, 5))),
        "rebuilt view publishes the applied range"
    );
}

#[test]
fn direction_is_preserved_and_indices_clamp() {
    let mut rt = Runtime::new(SelectionApp::new(), Size::new(300.0, 200.0));
    frame(&mut rt);
    let name = node_id_by_label(rt.arena(), "Name");
    assert!(PlatformApp::on_access_action(
        &mut rt,
        selection_request(name, name, 4, 1)
    ));
    assert_eq!(
        rt.app().seen,
        vec![(5, 1)],
        "anchor after focus stays reversed in bytes"
    );
    let name = node_id_by_label(rt.arena(), "Name");
    assert!(PlatformApp::on_access_action(
        &mut rt,
        selection_request(name, name, 0, 999)
    ));
    assert_eq!(rt.app().seen, vec![(5, 1), (0, 6)], "past-the-end clamps");
}

#[test]
fn malformed_and_inoperable_requests_are_refused() {
    let mut rt = Runtime::new(SelectionApp::new(), Size::new(300.0, 200.0));
    frame(&mut rt);
    let name = node_id_by_label(rt.arena(), "Name");
    let plain = node_id_by_label(rt.arena(), "Plain");
    let off = node_id_by_label(rt.arena(), "Off");

    // Selection positions must address the target node itself
    // (single-run text model).
    assert!(!PlatformApp::on_access_action(
        &mut rt,
        selection_request(name, plain, 0, 2)
    ));
    // Missing ActionData.
    assert!(!PlatformApp::on_access_action(
        &mut rt,
        ActionRequest {
            action: Action::SetTextSelection,
            target_tree: TreeId::ROOT,
            target_node: AccessNodeId(name.raw()),
            data: None,
        }
    ));
    // Non-text target.
    assert!(!PlatformApp::on_access_action(
        &mut rt,
        selection_request(plain, plain, 0, 2)
    ));
    // Disabled text input.
    assert!(!PlatformApp::on_access_action(
        &mut rt,
        selection_request(off, off, 0, 2)
    ));
    assert!(
        rt.app().seen.is_empty(),
        "no event dispatched for refused requests"
    );
}
