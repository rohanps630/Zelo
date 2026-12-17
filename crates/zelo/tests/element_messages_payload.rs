//! D1 payload identity: reconcile replaces the message on the live node, so a
//! rebuilt control delivers the newest payload instead of a stale one.

use zelo::app::{App, Cx, Runtime, Update};
use zelo::prelude::*;

#[allow(dead_code)]
#[path = "message_common/mod.rs"]
mod common;

use common::{click, frame};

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
