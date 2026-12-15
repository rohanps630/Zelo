//! D1 web parity: a node carrying `El::on_press` is mirrored as clickable, and
//! the exact event sequence the mirror bridge forwards on a DOM click reaches
//! delivery through `Runtime::handle_app_event` (the whole web input seam).

use super::*;
use zelo::app::{App, Cx, Runtime, Update, WorkerMessage};
use zelo::kit::{El, button, col, text};
use zelo_core::Size;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Bump,
}

#[derive(Default)]
struct WebApp {
    deliveries: u32,
}

impl App for WebApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().key("root").p(8.0).gap(8.0).children([
            text(format!("Delivered: {}", self.deliveries)).font_size(14.0),
            button("Bump").on_press(Msg::Bump),
        ])
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if message.downcast_ref::<Msg>() == Some(&Msg::Bump) {
            self.deliveries += 1;
        }
        Update::None
    }
}

fn frame(rt: &mut Runtime<WebApp>) {
    let size = rt.viewport();
    let scale = rt.scale_factor();
    rt.frame_with_dt(
        (size.width * scale).round() as u32,
        (size.height * scale).round() as u32,
        1.0 / 60.0,
    );
}

#[test]
fn mirror_click_events_reach_an_on_press_node() -> Result<(), Box<dyn std::error::Error>> {
    let mut rt = Runtime::new(WebApp::default(), Size::new(240.0, 160.0));
    frame(&mut rt);

    let root = rt.root().ok_or("no root")?;
    let nodes = mirror_nodes(rt.arena(), root);
    let bump = nodes
        .iter()
        .find(|node| node.name.as_deref() == Some("Bump"))
        .ok_or("Bump missing from the mirror")?;
    assert!(
        bump.supports_click,
        "on_press gives the node a control role, so the mirror advertises Click"
    );

    // Exactly what `activate_mirror` forwards for a DOM click.
    for event in crate::state::click_events(bump) {
        let _ = rt.handle_app_event(event);
    }
    frame(&mut rt);

    assert_eq!(
        rt.app().deliveries,
        1,
        "the mirrored click reached App::on_message exactly once"
    );
    Ok(())
}
