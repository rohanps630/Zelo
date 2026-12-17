use super::{App, AppEvent, Cx, Runtime, Update};
use zelo_core::Size;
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

fn render(runtime: &mut Runtime<Simple>) -> bool {
    runtime.render_with_status(200, 100, 1.0).0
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
