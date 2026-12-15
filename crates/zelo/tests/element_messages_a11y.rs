//! D15 accessibility by construction: `El::on_press` makes a control focusable,
//! gives it Button semantics when it has no role, keeps an existing role, and
//! advertises Click through the normal role table. Also covers the AccessKit
//! activation path (message first, then action, then `AppEvent::Activate`).

use zelo::app::{App, AppEvent, Cx, Runtime, Update};
use zelo::prelude::*;

fn frame<A: App>(rt: &mut Runtime<A>) {
    let size = rt.viewport();
    let scale = rt.scale_factor();
    rt.frame_with_dt(
        (size.width * scale).round() as u32,
        (size.height * scale).round() as u32,
        1.0 / 60.0,
    );
}

fn key(rt: &mut Runtime<impl App>, key: Key) {
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(key, Modifiers::NONE),
    });
    frame(rt);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Bump,
}

struct A11yApp {
    deliveries: u32,
}

impl App for A11yApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().key("root").p(8.0).gap(8.0).children([
            // A plain container: D15 gives it Button semantics and focus.
            col().key("open").label("Open").p(8.0).on_press(Msg::Bump),
            // An explicit role is kept, not overwritten with Button.
            El::new()
                .key("tab")
                .role(SemanticRole::Tab)
                .label("Tab thing")
                .p(8.0)
                .on_press(Msg::Bump),
        ])
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if message.downcast_ref::<Msg>() == Some(&Msg::Bump) {
            self.deliveries += 1;
        }
        Update::None
    }
}

#[test]
fn on_press_is_focusable_and_announced_as_clickable() -> Result<(), Box<dyn std::error::Error>> {
    let mut rt = Runtime::new(A11yApp { deliveries: 0 }, Size::new(240.0, 160.0));
    frame(&mut rt);

    let find = |label: &str| {
        rt.arena()
            .iter()
            .find(|(_, node)| node.label.as_deref() == Some(label))
            .map(|(id, node)| (id, node.role, node.focusable))
    };
    let (open, role, focusable) = find("Open").ok_or("the plain container is mounted")?;
    assert_eq!(role, SemanticRole::Button, "D15: no role means Button");
    assert!(focusable, "D15: on_press makes the node focusable");
    let (_, tab_role, tab_focusable) =
        find("Tab thing").ok_or("the explicit-role node is mounted")?;
    assert_eq!(tab_role, SemanticRole::Tab, "an existing role is kept");
    assert!(tab_focusable);

    key(&mut rt, Key::Tab);
    assert_eq!(rt.arena().focused(), Some(open), "Tab reaches it first");
    key(&mut rt, Key::Enter);
    assert_eq!(rt.app().deliveries, 1, "Enter activates it");

    // The same role table the native tree uses advertises Click for Button,
    // so assistive technology announces the container as actionable.
    {
        use zelo::platform::PlatformApp as _;
        let update = rt.access_tree(1.0).ok_or("access tree")?;
        let button = update
            .nodes
            .iter()
            .find(|(_, node)| node.label().is_some_and(|label| label == "Open"))
            .map(|(_, node)| node)
            .ok_or("the on_press container is in the AccessKit tree")?;
        assert!(
            button.supports_action(accesskit::Action::Click),
            "D15: the Click action comes from the Button role"
        );
    }
    Ok(())
}

struct AccessApp {
    deliveries: u32,
}

impl App for AccessApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col()
            .key("root")
            .p(8.0)
            .children([button("Bump").on_press(Msg::Bump)])
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if message.downcast_ref::<Msg>() == Some(&Msg::Bump) {
            self.deliveries += 1;
        }
        Update::None
    }
}

#[test]
fn an_accesskit_click_delivers_exactly_once() -> Result<(), zelo_harness::HarnessError> {
    let mut agent = zelo_harness::Agent::new(
        Runtime::new(AccessApp { deliveries: 0 }, Size::new(240.0, 160.0)),
        1.0,
    );
    agent.frame();
    assert!(
        agent.access_action_on("Bump", zelo_harness::AccessActionKind::Click)?,
        "the runtime handled the assistive-technology click"
    );
    assert_eq!(
        agent.target().app().deliveries,
        1,
        "an AccessKit click is the same activation as Enter or a pointer release"
    );
    Ok(())
}
