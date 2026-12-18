//! P1-10 accessibility ancestor gating: a disabled or hidden ancestor
//! suppresses every descendant action (Click, Focus, Increment,
//! SetTextSelection) in the published tree and at dispatch, and
//! re-enabling restores them.

use accesskit::{Action, ActionData, ActionRequest, TextPosition, TextSelection, TreeId};
use zelo::platform::PlatformApp;
use zelo::prelude::*;

#[derive(Clone, Copy)]
struct Pressed;

struct AncestorApp {
    disabled: bool,
    hidden: bool,
    messages: usize,
    activations: usize,
    steps: Vec<i32>,
}

impl AncestorApp {
    fn new() -> Self {
        Self {
            disabled: true,
            hidden: false,
            messages: 0,
            activations: 0,
            steps: vec![],
        }
    }
}

impl App for AncestorApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let ancestor = col()
            .key("ancestor")
            .w(220.0)
            .h(140.0)
            .disabled(self.disabled)
            .visible(!self.hidden)
            .children([
                El::button("Go")
                    .key("go")
                    .label("Go")
                    .w(80.0)
                    .h(24.0)
                    .on_press(Pressed),
                El::new()
                    .key("range")
                    .role(SemanticRole::Slider)
                    .label("Range")
                    .focusable(true)
                    .numeric(0.5, 0.0, 1.0)
                    .w(80.0)
                    .h(20.0),
                El::text("hello")
                    .key("note")
                    .role(SemanticRole::TextInput)
                    .label("Note")
                    .focusable(true)
                    .selection(Some((0, 5)))
                    .w(120.0)
                    .h(24.0),
            ]);
        col().key("root").child(ancestor)
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if message.downcast_ref::<Pressed>().is_some() {
            self.messages += 1;
        }
        Update::None
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        match event {
            AppEvent::Activate { .. } => self.activations += 1,
            AppEvent::Step { direction, .. } => self.steps.push(direction),
            _ => {}
        }
        Update::None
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
    rt.mark_frame_presented();
}

fn by_label(rt: &Runtime<AncestorApp>, label: &str) -> NodeId {
    rt.arena()
        .iter()
        .find(|(_, n)| n.label.as_deref() == Some(label))
        .map(|(id, _)| id)
        .unwrap_or(NodeId::from_raw(0))
}

fn supports(rt: &Runtime<AncestorApp>, node: NodeId, action: Action) -> bool {
    let Some(tree) = rt.access_tree(1.0) else {
        return false;
    };
    let access = zelo::paint::access::access_node_id(node);
    tree.nodes
        .iter()
        .find(|(id, _)| *id == access)
        .is_some_and(|(_, entry)| entry.supports_action(action))
}

fn request(node: NodeId, action: Action, data: Option<ActionData>) -> ActionRequest {
    ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: zelo::paint::access::access_node_id(node),
        data,
    }
}

fn selection_request(node: NodeId, text: &str) -> ActionRequest {
    let access = zelo::paint::access::access_node_id(node);
    let data = ActionData::SetTextSelection(TextSelection {
        anchor: TextPosition {
            node: access,
            character_index: 0,
        },
        focus: TextPosition {
            node: access,
            character_index: text.len().min(2),
        },
    });
    request(node, Action::SetTextSelection, Some(data))
}

#[test]
fn disabled_ancestor_suppresses_descendant_actions() {
    let mut rt = Runtime::new(AncestorApp::new(), Size::new(240.0, 160.0));
    frame(&mut rt);
    let go = by_label(&rt, "Go");
    let range = by_label(&rt, "Range");
    let note = by_label(&rt, "Note");
    assert!(!supports(&rt, go, Action::Click), "no Click under disabled");
    assert!(!supports(&rt, go, Action::Focus), "no Focus under disabled");
    assert!(!supports(&rt, range, Action::Increment));
    assert!(!supports(&rt, note, Action::SetTextSelection));
    // Dispatch agrees with the published tree.
    assert!(!PlatformApp::on_access_action(
        &mut rt,
        request(go, Action::Click, None)
    ));
    assert!(rt.app().messages == 0 && rt.app().activations == 0);
    assert!(!PlatformApp::on_access_action(
        &mut rt,
        request(range, Action::Increment, None)
    ));
    assert!(rt.app().steps.is_empty());
}

#[test]
fn disabled_ancestor_rejects_text_selection_request() {
    let mut rt = Runtime::new(AncestorApp::new(), Size::new(240.0, 160.0));
    frame(&mut rt);
    let note = by_label(&rt, "Note");
    assert!(
        !PlatformApp::on_access_action(&mut rt, selection_request(note, "hello")),
        "a locally enabled field under a disabled ancestor refuses selection"
    );
}

#[test]
fn hidden_ancestor_rejects_stale_selection_request() {
    let mut app = AncestorApp::new();
    app.disabled = false;
    app.hidden = true;
    let mut rt = Runtime::new(app, Size::new(240.0, 160.0));
    frame(&mut rt);
    let note = by_label(&rt, "Note");
    assert!(
        !PlatformApp::on_access_action(&mut rt, selection_request(note, "hello")),
        "a hidden ancestor rejects a stale selection request"
    );
}

#[test]
fn reenabled_ancestor_restores_actions() {
    let mut rt = Runtime::new(AncestorApp::new(), Size::new(240.0, 160.0));
    frame(&mut rt);
    let go = by_label(&rt, "Go");
    assert!(!PlatformApp::on_access_action(
        &mut rt,
        request(go, Action::Click, None)
    ));
    rt.app_mut().disabled = false;
    rt.rebuild();
    frame(&mut rt);
    let go = by_label(&rt, "Go");
    assert!(supports(&rt, go, Action::Click), "Click is back");
    assert!(PlatformApp::on_access_action(
        &mut rt,
        request(go, Action::Click, None)
    ));
    assert_eq!(rt.app().messages, 1, "the restored action activates once");
}

#[test]
fn disabled_subtree_pointer_keyboard_and_access_agree() {
    let mut rt = Runtime::new(AncestorApp::new(), Size::new(240.0, 160.0));
    frame(&mut rt);
    let go = by_label(&rt, "Go");
    let bounds = rt.arena().get(go).map(|n| n.bounds).unwrap_or(Rect::ZERO);
    let point = Point::new(
        bounds.x + bounds.width / 2.0,
        bounds.y + bounds.height / 2.0,
    );
    // Pointer: press and release on the disabled descendant does nothing.
    let _ = PlatformApp::on_event(
        &mut rt,
        zelo::platform::PlatformEvent::PointerDown {
            button: zelo::platform::PointerButton::Primary,
            position: point,
        },
    );
    let _ = PlatformApp::on_event(
        &mut rt,
        zelo::platform::PlatformEvent::PointerUp {
            button: zelo::platform::PointerButton::Primary,
            position: point,
        },
    );
    assert_eq!(rt.app().messages, 0, "pointer cannot activate it");
    // Keyboard: Tab does not land on a control under a disabled ancestor.
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::new(Key::Tab),
    });
    assert_eq!(rt.arena().focused(), None, "Tab skips the disabled subtree");
    // Accessibility: the action is not advertised and is refused.
    assert!(!supports(&rt, go, Action::Click));
    assert!(!PlatformApp::on_access_action(
        &mut rt,
        request(go, Action::Click, None)
    ));
}
