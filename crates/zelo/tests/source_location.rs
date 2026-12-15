//! D10 source-located elements: `text` and widget constructors stamp the
//! caller's `file:line` on the planned node (debug builds), the stamp
//! propagates through the kit to the app's line, a rebuild from a different
//! call site replaces it, and it never reaches semantic JSON. Release builds
//! carry no field, so these tests are debug-only.

use zelo::app::{App, AppEvent, Cx, Runtime};
use zelo::prelude::*;
#[cfg(debug_assertions)]
use zelo_harness::dump_semantic_json;

#[cfg(debug_assertions)]
fn frame<A: App>(rt: &mut Runtime<A>) {
    let size = rt.viewport();
    let scale = rt.scale_factor();
    rt.frame_with_dt(
        (size.width * scale).round() as u32,
        (size.height * scale).round() as u32,
        1.0 / 60.0,
    );
}

#[cfg(debug_assertions)]
#[test]
fn text_reports_this_file_and_line() {
    let here = line!();
    let el = text("x");
    assert!(
        el.node().source().is_some(),
        "text() stamps a source location in debug builds"
    );
    let Some(source) = el.node().source() else {
        return;
    };
    assert_eq!(source.line(), here + 1, "the line that called text()");
    assert!(
        source.file().ends_with("source_location.rs"),
        "got {}:{}",
        source.file(),
        source.line()
    );
}

#[cfg(debug_assertions)]
#[test]
fn button_auto_reports_the_tests_line_not_the_kits() {
    let here = line!();
    let el = button_auto(&Theme::dark(), "Go", ButtonVariant::Primary, true);
    assert!(
        el.node().source().is_some(),
        "button_auto stamps a source location in debug builds"
    );
    let Some(source) = el.node().source() else {
        return;
    };
    assert_eq!(
        source.line(),
        here + 1,
        "track_caller propagates through the kit to this call site"
    );
    assert!(
        source.file().ends_with("source_location.rs"),
        "got {}:{}",
        source.file(),
        source.line()
    );
}

/// Two construction sites for the same keyed button; site B sits below A.
#[cfg(debug_assertions)]
fn site_a() -> (El, u32) {
    let here = line!();
    (button("dyn").key("b"), here + 1)
}

#[cfg(debug_assertions)]
fn site_b() -> (El, u32) {
    let here = line!();
    (button("dyn").key("b"), here + 1)
}

#[cfg(debug_assertions)]
struct SiteApp {
    alt: bool,
}

#[cfg(debug_assertions)]
impl App for SiteApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let el = if self.alt { site_b().0 } else { site_a().0 };
        col().key("root").child(el)
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if matches!(event, AppEvent::KeyDown { key } if key.key == Key::Character('a')) {
            self.alt = true;
            return Update::Rebuild;
        }
        Update::None
    }
}

#[cfg(debug_assertions)]
fn dyn_source(rt: &Runtime<SiteApp>) -> Option<(String, u32)> {
    rt.arena()
        .iter()
        .find(|(_, node)| node.label.as_deref() == Some("dyn"))
        .and_then(|(_, node)| node.source())
        .map(|source| (source.file().to_owned(), source.line()))
}

#[cfg(debug_assertions)]
#[test]
fn a_rebuild_from_a_new_callsite_replaces_the_location() {
    let (_, line_a) = site_a();
    let (_, line_b) = site_b();
    assert_ne!(line_a, line_b, "the two sites really are different lines");

    let mut rt = Runtime::new(SiteApp { alt: false }, Size::new(320.0, 200.0));
    frame(&mut rt);
    assert_eq!(
        dyn_source(&rt).map(|(_, line)| line),
        Some(line_a),
        "the first frame stamps site A"
    );
    if let Ok(json) = dump_semantic_json(rt.arena()) {
        assert!(
            !json.contains("source_location.rs"),
            "the location stays out of semantic JSON"
        );
    }

    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(Key::Character('a'), Modifiers::NONE),
    });
    frame(&mut rt);
    assert_eq!(
        dyn_source(&rt).map(|(_, line)| line),
        Some(line_b),
        "the same keyed node, rebuilt from site B, reports site B"
    );
}
