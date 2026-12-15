//! D9: the only required `App` method is `view`. An app that implements
//! `view` alone must mount, run a frame, and answer an input event with
//! `Update::None` (through the runtime's default `on_event` body).

use zelo::app::{App, Cx, Runtime};
use zelo::platform::{PlatformApp, PlatformEvent};
use zelo::prelude::*;

struct ViewOnlyApp;

impl App for ViewOnlyApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col()
            .key("root")
            .p(8.0)
            .children([text("view only").font_size(14.0)])
    }
}

fn frame<A: App>(rt: &mut Runtime<A>) {
    let size = rt.viewport();
    let scale = rt.scale_factor();
    rt.frame_with_dt(
        (size.width * scale).round() as u32,
        (size.height * scale).round() as u32,
        1.0 / 60.0,
    );
}

#[test]
fn an_app_that_implements_only_view_runs() {
    let mut rt = Runtime::new(ViewOnlyApp, Size::new(320.0, 200.0));
    frame(&mut rt);
    assert!(
        rt.arena()
            .iter()
            .any(|(_, node)| node.text.as_deref() == Some("view only")),
        "the view mounted"
    );
    // The default `on_event` is `Update::None`, so a foreign input event
    // schedules no rebuild and reports no error.
    rt.on_event(PlatformEvent::PointerMoved(Point::new(1.0, 1.0)));
    frame(&mut rt);
    assert!(
        rt.last_error().is_none(),
        "no diagnostic for a default handler"
    );
}
