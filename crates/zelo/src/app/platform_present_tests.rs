use super::{App, AppEvent, Cx, Runtime, Update};
use zelo_core::{SemanticRole, Size};
use zelo_kit::{El, col};
use zelo_platform::PlatformApp;

struct Simple;

impl App for Simple {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(100.0).h(100.0)
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

fn render<A: App, R: zelo_cpu::RenderBackend>(runtime: &mut Runtime<A, R>) -> bool {
    let presentable = runtime.render_with_status(200, 100, 1.0).0;
    if presentable {
        runtime.frame_presented();
    }
    presentable
}

#[test]
fn native_render_skips_failed_layout_and_presents_retry() {
    let mut runtime = Runtime::new(Simple, Size::new(200.0, 100.0));
    runtime.inject_layout_failure_for_test(true);
    assert!(
        !render(&mut runtime),
        "failed layout frame must not be presented"
    );

    runtime.inject_layout_failure_for_test(false);
    assert!(render(&mut runtime), "successful retry is presentable");
}

#[test]
fn permanent_initial_layout_failure_exits_instead_of_waiting_hidden() {
    let mut runtime = Runtime::new(Simple, Size::new(200.0, 100.0));
    runtime.inject_layout_failure_for_test(true);
    for _ in 0..3 {
        let _ = render(&mut runtime);
    }
    assert!(runtime.layout_stalled);
    assert!(
        runtime.startup_failure_reason().is_some(),
        "exhausted initial layout must surface a terminal startup failure"
    );
    assert_eq!(
        PlatformApp::startup_failure(&runtime),
        runtime.startup_failure_reason()
    );
    assert!(!render(&mut runtime));
}

struct FieldApp {
    edit: zelo_kit::TextEdit,
}

impl FieldApp {
    fn new() -> Self {
        Self {
            edit: zelo_kit::TextEdit::single_line().with_text("hi"),
        }
    }
}

impl App for FieldApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        zelo_kit::text_input(&self.edit, &zelo_kit::Theme::dark())
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn failed_layout_preserves_committed_accessibility_and_ime_snapshot() {
    let mut runtime = Runtime::new(FieldApp::new(), Size::new(200.0, 100.0));
    assert!(render(&mut runtime));
    let field = runtime
        .arena()
        .iter()
        .find(|(_, node)| node.role == SemanticRole::TextInput)
        .map(|(id, _)| id);
    assert!(field.is_some(), "text input node missing");
    let Some(field) = field else {
        return;
    };
    let focused = runtime.on_access_action(accesskit::ActionRequest {
        action: accesskit::Action::Focus,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(field.raw()),
        data: None,
    });
    assert!(focused, "focus action succeeded");
    assert!(render(&mut runtime));
    assert!(runtime.frame_committed());
    assert!(runtime.access_tree(1.0).is_some());
    assert!(runtime.ime_cursor_area().is_some());

    // A failed layout transaction preserves the last committed snapshot.
    runtime.inject_layout_failure_for_test(true);
    runtime.set_viewport(Size::new(210.0, 100.0), 1.0);
    runtime.frame(210, 100);
    assert!(!runtime.surface_valid());
    assert!(!runtime.frame_committed());
    assert!(runtime.access_tree(1.0).is_none());
    assert!(runtime.ime_cursor_area().is_none());

    runtime.inject_layout_failure_for_test(false);
    runtime.frame(210, 100);
    assert!(runtime.frame_committed());
    PlatformApp::frame_presented(&mut runtime);
    assert!(runtime.access_tree(1.0).is_some());
}

struct DeferredLabelApp {
    label: String,
}

impl App for DeferredLabelApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        zelo_kit::col()
            .w(100.0)
            .h(100.0)
            .child(zelo_kit::text(&self.label))
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn deferred_gpu_present_preserves_previous_accessibility_tree() {
    let mut runtime = Runtime::new(
        DeferredLabelApp {
            label: "Old".to_owned(),
        },
        Size::new(200.0, 100.0),
    );
    runtime.frame(200, 100);
    assert!(
        runtime.access_tree(1.0).is_none(),
        "a rendered but not yet presented frame must not publish accessibility"
    );
    PlatformApp::frame_presented(&mut runtime);
    assert!(
        runtime.access_tree(1.0).is_some(),
        "presented tree publishes"
    );
    runtime.app_mut().label = "New".to_owned();
    runtime.rebuild();
    runtime.frame(200, 100);
    assert!(
        runtime.access_tree(1.0).is_none(),
        "a deferred presentation keeps the previous accessibility tree"
    );
    PlatformApp::frame_presented(&mut runtime);
    assert!(
        runtime.access_tree(1.0).is_some(),
        "presented tree advances"
    );
}

#[test]
fn native_render_skips_stalled_layout() {
    let mut runtime = Runtime::new(Simple, Size::new(200.0, 100.0));
    runtime.inject_layout_failure_for_test(true);
    for _ in 0..3 {
        let _ = render(&mut runtime);
    }
    assert!(
        runtime.layout_stalled,
        "test reached the stalled layout state"
    );
    assert!(
        !render(&mut runtime),
        "stalled layout must not be presented"
    );
}

#[test]
fn native_render_keeps_clean_retained_surface_replay_presentable() {
    let mut runtime = Runtime::new(Simple, Size::new(200.0, 100.0));
    assert!(
        render(&mut runtime),
        "first successful frame is presentable"
    );
    assert!(
        render(&mut runtime),
        "clean retained frame remains presentable"
    );
}
