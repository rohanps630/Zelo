//! Task 10: the debug hover inspector paints a magenta outline on the
//! hovered node only when enabled (debug builds, via the runtime setter).

use zelo::app::{App, AppEvent, Cx, Runtime};
use zelo::harness::HarnessTarget as _;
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

struct HoverApp;

impl App for HoverApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col()
            .key("root")
            .p(12.0)
            .children([button("Hover me").key("hover-me")])
    }
}

fn has_magenta<A: App>(rt: &Runtime<A>) -> bool {
    rt.surface()
        .pixels()
        .chunks_exact(4)
        .any(|px| px[0] == 255 && px[1] == 0 && px[2] == 255)
}

#[cfg(debug_assertions)]
#[test]
fn outline_appears_only_when_the_inspector_is_on() {
    let mut rt = Runtime::new(HoverApp, Size::new(320.0, 200.0));
    frame(&mut rt);

    let center = rt
        .arena()
        .iter()
        .find(|(_, node)| node.label.as_deref() == Some("Hover me"))
        .map(|(_, node)| {
            Point::new(
                node.bounds.x + node.bounds.width / 2.0,
                node.bounds.y + node.bounds.height / 2.0,
            )
        })
        .unwrap_or_default();
    let _ = rt.handle_app_event(AppEvent::PointerMoved(center));
    frame(&mut rt);
    assert!(
        !has_magenta(&rt),
        "hover alone paints no outline while the inspector is off"
    );

    rt.set_debug_hover(true);
    assert!(rt.debug_hover());
    frame(&mut rt);
    assert!(
        has_magenta(&rt),
        "the magenta hover outline is painted when enabled"
    );

    rt.set_debug_hover(false);
    frame(&mut rt);
    assert!(
        !has_magenta(&rt),
        "turning the inspector off removes the outline"
    );
}
