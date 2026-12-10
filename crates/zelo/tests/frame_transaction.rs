//! Frame-transaction tests: a failed frame stays invalid and uncommitted,
//! an invalid surface repaints fully, and a removed overflow child leaves
//! no ghost pixels (T3, T4, T6b).

use zelo::cpu::{CpuRenderer, SurfaceBuffer};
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

fn center(arena: &Arena, label: &str) -> Point {
    let b = arena
        .iter()
        .find(|(_, n)| n.label.as_deref() == Some(label))
        .map(|(_, n)| n.bounds)
        .unwrap_or(Rect::ZERO);
    Point::new(b.x + b.width / 2.0, b.y + b.height / 2.0)
}

fn diff(a: &SurfaceBuffer, b: &SurfaceBuffer, tol: u8) -> usize {
    if a.width() != b.width() || a.height() != b.height() {
        return usize::MAX;
    }
    a.pixels()
        .chunks(4)
        .zip(b.pixels().chunks(4))
        .filter(|(x, y)| {
            x.iter()
                .zip(y.iter())
                .take(3)
                .any(|(p, q)| p.abs_diff(*q) > tol)
        })
        .count()
}

struct Flaky {
    inner: CpuRenderer,
    fail_next: usize,
    renders: usize,
}

impl Renderer for Flaky {
    type Error = String;
    fn render(
        &mut self,
        paint: &PaintList<'_>,
        dirty: &DirtyRegions,
        clear: Color,
    ) -> Result<(), String> {
        self.renders += 1;
        if self.fail_next > 0 {
            self.fail_next -= 1;
            return Err("injected failure".to_owned());
        }
        match self.inner.render(paint, dirty, clear) {
            Ok(()) => Ok(()),
            Err(never) => match never {},
        }
    }
}

impl RenderBackend for Flaky {
    fn new_surface(w: u32, h: u32) -> Self {
        Self {
            inner: CpuRenderer::new(w, h),
            fail_next: 0,
            renders: 0,
        }
    }
    fn resources(&mut self) -> &mut RenderResources {
        self.inner.render_resources_mut()
    }
    fn surface(&self) -> &SurfaceBuffer {
        self.inner.surface()
    }
    fn resize_surface(&mut self, w: u32, h: u32) {
        self.inner.resize(w, h);
    }
    fn use_bundled_font(&mut self) {
        self.inner.use_bundled_font();
    }
}

struct Scene {
    label: &'static str,
}

impl App for Scene {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(200.0).h(200.0).bg(Color::WHITE).children([
            El::button(self.label)
                .key("b")
                .w(80.0)
                .h(30.0)
                .bg(Color::rgb(200, 200, 200))
                .hover_bg(Color::rgb(255, 0, 0)),
            El::new().w(120.0).h(60.0).bg(Color::rgb(0, 0, blue())),
        ])
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

const fn blue() -> u8 {
    255
}

#[test]
fn failed_frame_wants_frame_and_records_error() {
    let backend = Flaky {
        inner: CpuRenderer::new(300, 300),
        fail_next: 1,
        renders: 0,
    };
    let mut rt = Runtime::with_backend(Scene { label: "Go" }, Size::new(300.0, 300.0), backend);
    frame(&mut rt);
    assert!(rt.wants_frame(), "failed frame must keep wanting a frame");
    let err = rt.last_error().map(str::to_owned);
    assert!(
        err.as_deref()
            .is_some_and(|e| e.contains("injected failure")),
        "last_error must contain the injected text, got {err:?}"
    );
}

#[test]
fn failed_frame_is_not_committed_and_retries_as_full_repaint() {
    let backend = Flaky {
        inner: CpuRenderer::new(300, 300),
        fail_next: 1,
        renders: 0,
    };
    let mut rt = Runtime::with_backend(Scene { label: "Go" }, Size::new(300.0, 300.0), backend);
    frame(&mut rt);
    frame(&mut rt);
    let mut fresh = Runtime::new(Scene { label: "Go" }, Size::new(300.0, 300.0));
    frame(&mut fresh);
    let d = diff(rt.renderer().surface(), fresh.renderer().surface(), 2);
    assert_eq!(
        d, 0,
        "retry after failure must fully repaint, not patch dirty regions onto a blank surface"
    );
}

#[test]
fn consecutive_failures_eventually_render() {
    let backend = Flaky {
        inner: CpuRenderer::new(300, 300),
        fail_next: 3,
        renders: 0,
    };
    let mut rt = Runtime::with_backend(Scene { label: "Go" }, Size::new(300.0, 300.0), backend);
    for _ in 0..6 {
        frame(&mut rt);
    }
    assert_eq!(
        rt.renderer().renders,
        4,
        "one render call per frame until success"
    );
    let lit = rt
        .renderer()
        .surface()
        .pixels()
        .chunks(4)
        .filter(|p| p[0] != 0 || p[1] != 0 || p[2] != 0)
        .count();
    assert!(lit > 0, "surface must be lit after retries succeed");
    assert!(!rt.wants_frame(), "valid surface goes idle");
}

struct OverflowChild {
    show: bool,
}

impl App for OverflowChild {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let parent = if self.show {
            El::new()
                .key("parent")
                .w(100.0)
                .h(100.0)
                .bg(Color::rgb(240, 240, 240))
                .child(
                    El::new()
                        .key("child")
                        .at(150.0, 150.0)
                        .w(60.0)
                        .h(30.0)
                        .bg(Color::rgb(255, 0, 0)),
                )
        } else {
            El::new()
                .key("parent")
                .w(100.0)
                .h(100.0)
                .bg(Color::rgb(240, 240, 240))
        };
        col().w(300.0).h(300.0).bg(Color::WHITE).child(parent)
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn removed_overflow_child_leaves_no_ghost_pixels() {
    let mut rt = Runtime::new(OverflowChild { show: true }, Size::new(300.0, 300.0));
    frame(&mut rt);
    rt.app_mut().show = false;
    rt.rebuild();
    frame(&mut rt);

    let mut fresh = Runtime::new(OverflowChild { show: false }, Size::new(300.0, 300.0));
    frame(&mut fresh);
    let d = diff(rt.renderer().surface(), fresh.renderer().surface(), 2);
    assert_eq!(
        d, 0,
        "removed overflow child's pixels must not ghost on the surface"
    );
}

#[test]
fn viewport_resize_with_concurrent_hover_matches_fresh_render() {
    let mut rt = Runtime::new(Scene { label: "Hover" }, Size::new(300.0, 300.0));
    frame(&mut rt);
    let p = center(rt.arena(), "Hover");
    let _ = rt.handle_app_event(AppEvent::PointerMoved(p));
    rt.set_viewport(Size::new(400.0, 300.0), 1.0);
    frame(&mut rt);

    let mut fresh = Runtime::new(Scene { label: "Hover" }, Size::new(400.0, 300.0));
    frame(&mut fresh);
    let _ = fresh.handle_app_event(AppEvent::PointerMoved(p));
    frame(&mut fresh);
    let d = diff(rt.renderer().surface(), fresh.renderer().surface(), 2);
    assert_eq!(
        d, 0,
        "resize with concurrent dirt must match a fresh render"
    );
}
