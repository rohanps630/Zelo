//! D1 payload identity: reconcile replaces the message on the live node, so a
//! rebuilt control delivers the newest payload instead of a stale one.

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

fn center<A: App>(rt: &Runtime<A>, label: &str) -> Point {
    rt.arena()
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))
        .map(|(_, node)| {
            Point::new(
                node.bounds.x + node.bounds.width / 2.0,
                node.bounds.y + node.bounds.height / 2.0,
            )
        })
        .unwrap_or_default()
}

fn click<A: App>(rt: &mut Runtime<A>, label: &str) {
    let position = center(rt, label);
    let _ = rt.handle_app_event(AppEvent::PointerMoved(position));
    frame(rt);
    let _ = rt.handle_app_event(AppEvent::PointerDown {
        button: PointerButton::Primary,
        position,
    });
    let _ = rt.handle_app_event(AppEvent::PointerUp {
        button: PointerButton::Primary,
        position,
    });
    frame(rt);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    SetBase(u64),
    Send(u64),
}

struct PayloadApp {
    base: u64,
    delivered: Vec<u64>,
}

impl App for PayloadApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().key("root").p(8.0).gap(8.0).children([
            button("Bump base").on_press(Msg::SetBase(2)),
            button("Send").on_press(Msg::Send(self.base)),
        ])
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        match message.downcast_ref::<Msg>() {
            Some(Msg::SetBase(base)) => self.base = *base,
            Some(Msg::Send(value)) => self.delivered.push(*value),
            None => {}
        }
        Update::None
    }
}

#[test]
fn a_rebuild_replaces_the_payload_on_the_live_node() {
    let mut rt = Runtime::new(
        PayloadApp {
            base: 1,
            delivered: Vec::new(),
        },
        Size::new(240.0, 160.0),
    );
    frame(&mut rt);

    click(&mut rt, "Bump base");
    assert_eq!(rt.app().base, 2, "the first click rebuilt the view");

    click(&mut rt, "Send");
    assert_eq!(
        rt.app().delivered,
        vec![2],
        "the reused node carries Msg::Send(2), never the stale Msg::Send(1)"
    );
}
