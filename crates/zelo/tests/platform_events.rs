//! Headless platform-event routing pins (Phase 9): the mapping from
//! `PlatformEvent` (what the winit adapter emits) into the `Runtime`
//! must replace — never combine with — stale geometry. Resize/scale
//! changes update the viewport and dispatch the same values to the
//! app; a close veto applies to one request only. Native window
//! behaviour behind these events (real monitor hot-plug, OS resize)
//! stays NOT VERIFIED — see `docs/PLATFORMS.md`.

use zelo::platform::{PlatformApp, PlatformEvent};
use zelo::prelude::*;

fn frame<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    let s = rt.viewport();
    let k = rt.scale_factor();
    rt.frame_with_dt(
        (s.width * k).round() as u32,
        (s.height * k).round() as u32,
        1.0 / 60.0,
    );
}

#[derive(Default)]
struct PlatformProbe {
    resized: Vec<(Size, f32)>,
    veto_close: bool,
    close_requests: usize,
    shutdowns: usize,
}

impl App for PlatformProbe {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col()
            .w(300.0)
            .h(300.0)
            .child(El::button("Go").key("go").w(80.0).h(30.0))
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        match event {
            AppEvent::Resized { size, scale_factor } => self.resized.push((size, scale_factor)),
            AppEvent::CloseRequested => {
                self.close_requests += 1;
                if self.veto_close {
                    cx.cancel_close();
                }
            }
            AppEvent::Shutdown => self.shutdowns += 1,
            _ => {}
        }
        Update::None
    }
}

fn platform_resized(rt: &mut Runtime<PlatformProbe>, size: Size, scale_factor: f32) {
    let handled = PlatformApp::on_event(rt, PlatformEvent::Resized { size, scale_factor });
    assert!(handled, "a resize must request a redraw");
}

#[test]
fn platform_resized_updates_viewport_scale_and_dispatches() {
    let mut rt = Runtime::new(PlatformProbe::default(), Size::new(800.0, 600.0));
    frame(&mut rt);

    platform_resized(&mut rt, Size::new(640.0, 480.0), 1.5);
    frame(&mut rt);

    assert_eq!(rt.viewport(), Size::new(640.0, 480.0));
    assert_eq!(rt.scale_factor(), 1.5);
    assert_eq!(
        rt.app().resized,
        vec![(Size::new(640.0, 480.0), 1.5)],
        "the app must see the same size/scale the runtime stored"
    );
}

#[test]
fn platform_scale_change_replaces_stale_scale_without_resizing() {
    // A window dragged across mixed-DPI monitors: the adapter reports
    // the same logical size at each new scale (see the geometry pin in
    // zelo-platform). The runtime must replace the scale outright —
    // a stale scale would render the surface at the wrong DPI — and
    // must not shrink/grow the logical surface.
    let mut rt = Runtime::new(PlatformProbe::default(), Size::new(800.0, 600.0));
    frame(&mut rt);
    assert_eq!(rt.scale_factor(), 1.0);

    for scale in [1.25_f32, 1.5, 2.0, 1.5, 1.25, 1.0] {
        platform_resized(&mut rt, Size::new(800.0, 600.0), scale);
        assert_eq!(rt.scale_factor(), scale, "stale scale after change");
        assert_eq!(
            rt.viewport(),
            Size::new(800.0, 600.0),
            "logical size drifted at scale {scale}"
        );
    }
    assert_eq!(
        rt.app().resized,
        vec![
            (Size::new(800.0, 600.0), 1.25),
            (Size::new(800.0, 600.0), 1.5),
            (Size::new(800.0, 600.0), 2.0),
            (Size::new(800.0, 600.0), 1.5),
            (Size::new(800.0, 600.0), 1.25),
            (Size::new(800.0, 600.0), 1.0),
        ],
        "every dispatch must carry the new scale, none the previous one"
    );

    // A genuine resize afterwards still lands at the current scale.
    platform_resized(&mut rt, Size::new(1024.0, 640.0), 2.0);
    frame(&mut rt);
    assert_eq!(rt.viewport(), Size::new(1024.0, 640.0));
    assert_eq!(rt.scale_factor(), 2.0);
}

#[test]
fn platform_sub_unit_scale_is_clamped_not_stored_stale() {
    // The renderer requires scale >= 1.0 (Phase 2 contract): a
    // sub-1.0 report is clamped at the viewport, and the app still
    // receives the event that arrived.
    let mut rt = Runtime::new(PlatformProbe::default(), Size::new(800.0, 600.0));
    frame(&mut rt);

    platform_resized(&mut rt, Size::new(800.0, 600.0), 0.5);
    assert_eq!(rt.scale_factor(), 1.0, "sub-1.0 scale must clamp to 1.0");
    assert_eq!(
        rt.app().resized.last(),
        Some(&(Size::new(800.0, 600.0), 0.5)),
        "the dispatched event keeps the reported scale"
    );

    // Recovery: the next honest scale replaces the clamp outright.
    platform_resized(&mut rt, Size::new(800.0, 600.0), 1.5);
    assert_eq!(rt.scale_factor(), 1.5);
}

#[test]
fn platform_close_veto_does_not_stick_to_later_requests() {
    let mut rt = Runtime::new(PlatformProbe::default(), Size::new(800.0, 600.0));
    frame(&mut rt);

    // Vetoed: the runner must keep the window (on_event returns false).
    rt.app_mut().veto_close = true;
    assert!(!PlatformApp::on_event(
        &mut rt,
        PlatformEvent::CloseRequested
    ));
    // Not vetoed any more: the very next request must close. A veto
    // latched from the previous request would strand the window open.
    rt.app_mut().veto_close = false;
    assert!(PlatformApp::on_event(
        &mut rt,
        PlatformEvent::CloseRequested
    ));
    // And vetoing again works after an allowed request.
    rt.app_mut().veto_close = true;
    assert!(!PlatformApp::on_event(
        &mut rt,
        PlatformEvent::CloseRequested
    ));
    assert_eq!(rt.app().close_requests, 3, "one dispatch per request");
}

#[test]
fn platform_shutdown_is_dispatched_once() {
    let mut rt = Runtime::new(PlatformProbe::default(), Size::new(800.0, 600.0));
    frame(&mut rt);

    let _ = PlatformApp::on_event(&mut rt, PlatformEvent::Shutdown);
    assert_eq!(rt.app().shutdowns, 1, "the final event must reach the app");
}
