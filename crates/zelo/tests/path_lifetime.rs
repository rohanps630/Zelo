//! App-owned vector paths survive unmount: hiding the element that draws
//! a path and showing it again with the same `PathId` still paints, and
//! `Cx::remove_path` is the app's explicit release (PL-0003 phase 2).

use zelo::app::{App, AppEvent, Cx, Runtime, Update};
use zelo::platform::{PlatformApp, PlatformEvent};
use zelo::prelude::*;

const RED: Color = Color::rgb(255, 0, 0);

struct PathApp {
    show: bool,
    path: Option<PathId>,
    removals: Vec<bool>,
}

impl PathApp {
    fn new() -> Self {
        Self {
            show: true,
            path: None,
            removals: Vec::new(),
        }
    }
}

fn square() -> PathData {
    PathData::new(
        vec![
            PathSegment::MoveTo(Point::new(0.0, 0.0)),
            PathSegment::LineTo(Point::new(40.0, 0.0)),
            PathSegment::LineTo(Point::new(40.0, 40.0)),
            PathSegment::LineTo(Point::new(0.0, 40.0)),
            PathSegment::Close,
        ],
        PathStyle::Fill(RED),
    )
}

impl App for PathApp {
    fn init(&mut self, cx: &mut Cx<'_>) {
        if self.path.is_none() {
            self.path = cx.insert_path(square());
        }
    }

    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let mut root = col().w(100.0).h(100.0);
        if self.show
            && let Some(id) = self.path
        {
            root = root.child(El::new().key("square").w(40.0).h(40.0).path(id));
        }
        root
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        if event == AppEvent::Text("remove".to_owned())
            && let Some(id) = self.path
        {
            let first = cx.remove_path(id);
            let second = cx.remove_path(id);
            self.removals.push(first);
            self.removals.push(second);
        }
        Update::None
    }
}

fn pixel_at(runtime: &Runtime<PathApp>, x: u32, y: u32) -> Color {
    runtime
        .renderer()
        .surface()
        .pixel_at(x, y)
        .unwrap_or(Color::BLACK)
}

#[test]
fn path_hidden_and_reshown_with_same_id_still_paints() {
    let mut runtime = Runtime::new(PathApp::new(), Size::new(100.0, 100.0));
    let id = runtime.app().path;
    assert!(id.is_some(), "init uploaded the square path");
    runtime.frame(100, 100);
    assert_eq!(
        pixel_at(&runtime, 20, 20),
        RED,
        "the square paints while shown"
    );

    runtime.app_mut().show = false;
    runtime.rebuild();
    runtime.frame(100, 100);
    assert_ne!(
        pixel_at(&runtime, 20, 20),
        RED,
        "the square is gone while hidden"
    );

    runtime.app_mut().show = true;
    runtime.rebuild();
    runtime.frame(100, 100);
    if let Some(id) = runtime.app().path {
        assert!(
            runtime.renderer().paths().get(id).is_some(),
            "the path store still holds the app-owned id after unmount"
        );
    }
    assert_eq!(
        pixel_at(&runtime, 20, 20),
        RED,
        "the square paints again when re-shown with the same PathId"
    );
}

#[test]
fn remove_path_returns_true_for_a_live_id_and_false_the_second_time() {
    let mut runtime = Runtime::new(PathApp::new(), Size::new(100.0, 100.0));
    let id = runtime.app().path;
    assert!(id.is_some(), "init uploaded the square path");
    runtime.frame(100, 100);
    assert_eq!(pixel_at(&runtime, 20, 20), RED);

    runtime.on_event(PlatformEvent::TextCommitted("remove".to_owned()));
    assert_eq!(
        runtime.app().removals,
        vec![true, false],
        "first removal reports the live id, the second reports it gone"
    );
    if let Some(id) = id {
        assert!(
            runtime.renderer().paths().get(id).is_none(),
            "the explicit removal empties the store slot"
        );
    }
}
