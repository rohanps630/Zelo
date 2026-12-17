//! R06 present-scope tests: the runtime states what the last frame needs
//! presented — whole-surface repaints (background-only changes, recovery
//! after a failed frame) report `Full` even with an empty dirty list.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use zelo::app::PresentScope;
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

struct Flaky {
    inner: CpuRenderer,
    failures: Arc<AtomicUsize>,
}

impl Renderer for Flaky {
    type Error = String;
    fn render(
        &mut self,
        paint: &PaintList<'_>,
        dirty: &DirtyRegions,
        clear: Color,
    ) -> Result<(), String> {
        let armed = self.failures.load(Ordering::SeqCst);
        if armed > 0 {
            self.failures.store(armed - 1, Ordering::SeqCst);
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
            failures: Arc::new(AtomicUsize::new(0)),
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

struct BgScene {
    dark: bool,
    child: Color,
}

impl App for BgScene {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(200.0).h(200.0).child(
            El::new()
                .key("dot")
                .at(4.0, 4.0)
                .w(10.0)
                .h(10.0)
                .bg(self.child),
        )
    }
    fn background(&self) -> Color {
        if self.dark {
            Color::rgb(10, 10, 10)
        } else {
            Color::rgb(250, 250, 250)
        }
    }
}

fn bg_runtime(scene: BgScene) -> (Runtime<BgScene, Flaky>, Arc<AtomicUsize>) {
    let failures = Arc::new(AtomicUsize::new(0));
    let backend = Flaky {
        inner: CpuRenderer::new(200, 200),
        failures: Arc::clone(&failures),
    };
    (
        Runtime::with_backend(scene, Size::new(200.0, 200.0), backend),
        failures,
    )
}

#[test]
fn web_background_only_change_uploads_full_surface() {
    let (mut rt, _) = bg_runtime(BgScene {
        dark: false,
        child: Color::rgb(200, 30, 30),
    });
    frame(&mut rt);
    assert_eq!(
        rt.last_present(),
        PresentScope::Full,
        "the first frame is full"
    );
    rt.app_mut().dark = true;
    rt.rebuild();
    frame(&mut rt);
    assert_eq!(
        rt.last_present(),
        PresentScope::Full,
        "a background-only change must be reported as a full repaint"
    );
}

#[test]
fn web_partial_damage_remains_partial() {
    let (mut rt, _) = bg_runtime(BgScene {
        dark: false,
        child: Color::rgb(200, 30, 30),
    });
    frame(&mut rt);
    rt.app_mut().child = Color::rgb(30, 200, 30);
    rt.rebuild();
    frame(&mut rt);
    assert_eq!(
        rt.last_present(),
        PresentScope::Partial,
        "a dirty region on an unchanged background stays partial"
    );
    // Once the paint transition settles, a frame that paints nothing
    // presents nothing.
    for _ in 0..12 {
        frame(&mut rt);
    }
    frame(&mut rt);
    assert_eq!(rt.last_present(), PresentScope::None);
}

#[test]
fn web_full_recovery_repaint_uploads_every_pixel() {
    let (mut rt, failures) = bg_runtime(BgScene {
        dark: false,
        child: Color::rgb(200, 30, 30),
    });
    frame(&mut rt);
    rt.app_mut().child = Color::rgb(30, 200, 30);
    rt.rebuild();
    failures.store(1, Ordering::SeqCst);
    frame(&mut rt);
    assert_eq!(
        rt.last_present(),
        PresentScope::None,
        "a failed render presents nothing new"
    );
    frame(&mut rt);
    assert_eq!(
        rt.last_present(),
        PresentScope::Full,
        "the recovery frame repaints (and presents) the whole surface"
    );
}
