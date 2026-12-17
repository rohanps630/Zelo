//! P1-03 / P1-04 frame-damage regression tests: a failed render
//! repaints the whole surface on retry (detached damage is never
//! lost), and a changed clear colour repaints even with no dirty node.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use zelo::cpu::{CpuRenderer, SurfaceBuffer};
use zelo::prelude::*;

/// Frames until the 90 ms paint-only colour transition has settled.
fn settle<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    for _ in 0..12 {
        frame(rt);
    }
}

fn frame<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    let s = rt.viewport();
    let k = rt.scale_factor();
    rt.frame_with_dt(
        (s.width * k).round() as u32,
        (s.height * k).round() as u32,
        1.0 / 60.0,
    );
}

/// A CPU renderer whose next `failures` renders fail (injected through a
/// shared counter so a test can arm it at any point).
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

/// Transparent root (the clear colour shows through) with one small
/// child whose fill the test can change.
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

fn pixel(rt: &Runtime<BgScene, Flaky>, x: u32, y: u32) -> Color {
    rt.renderer()
        .surface()
        .pixel_at(x, y)
        .unwrap_or(Color::TRANSPARENT)
}

#[test]
fn background_only_change_repaints_transparent_root() {
    let (mut rt, _) = bg_runtime(BgScene {
        dark: false,
        child: Color::rgb(200, 30, 30),
    });
    frame(&mut rt);
    assert_eq!(pixel(&rt, 150, 150), Color::rgb(250, 250, 250));
    // Only the background changes: no node is dirty.
    rt.app_mut().dark = true;
    rt.rebuild();
    frame(&mut rt);
    assert_eq!(
        pixel(&rt, 150, 150),
        Color::rgb(10, 10, 10),
        "a clear-colour change must repaint the transparent root"
    );
}

#[test]
fn background_change_with_small_dirty_child_repaints_full_surface() {
    let (mut rt, _) = bg_runtime(BgScene {
        dark: false,
        child: Color::rgb(200, 30, 30),
    });
    frame(&mut rt);
    rt.app_mut().dark = true;
    rt.app_mut().child = Color::rgb(30, 200, 30);
    rt.rebuild();
    // The colour change eases over 90 ms (paint-only transition): the
    // background repaints on the first frame, the fill settles after.
    frame(&mut rt);
    assert_eq!(
        pixel(&rt, 150, 150),
        Color::rgb(10, 10, 10),
        "the whole surface repaints, not only the dirty child"
    );
    settle(&mut rt);
    assert_eq!(pixel(&rt, 6, 6), Color::rgb(30, 200, 30));
}

#[test]
fn unchanged_background_keeps_incremental_damage() {
    let (mut rt, _) = bg_runtime(BgScene {
        dark: false,
        child: Color::rgb(200, 30, 30),
    });
    frame(&mut rt);
    rt.app_mut().child = Color::rgb(30, 200, 30);
    rt.rebuild();
    frame(&mut rt);
    let dirty = rt.last_dirty().as_slice();
    assert!(!dirty.is_empty(), "the changed child repaints");
    let area: f32 = dirty.iter().map(|r| r.width * r.height).sum();
    assert!(
        area < 200.0 * 200.0,
        "an unchanged background keeps the repaint incremental: {area}"
    );
}

#[test]
fn failed_background_change_retries_until_committed() {
    let (mut rt, failures) = bg_runtime(BgScene {
        dark: false,
        child: Color::rgb(200, 30, 30),
    });
    frame(&mut rt);
    rt.app_mut().dark = true;
    rt.rebuild();
    failures.store(1, Ordering::SeqCst);
    frame(&mut rt);
    assert!(
        rt.last_error()
            .is_some_and(|e| e.contains("injected failure")),
        "the injected failure is reported"
    );
    frame(&mut rt);
    assert_eq!(
        pixel(&rt, 150, 150),
        Color::rgb(10, 10, 10),
        "the retry commits the new background"
    );
}

/// A parent with a small bounds and a large child overflowing far past
/// it; the child is removed when `child` is false.
struct OverflowScene {
    child: bool,
}

impl App for OverflowScene {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let mut parent = col()
            .key("parent")
            .at(10.0, 10.0)
            .w(40.0)
            .h(40.0)
            .bg(Color::rgb(250, 250, 250));
        if self.child {
            parent = parent.child(
                El::new()
                    .key("big")
                    .at(60.0, 60.0)
                    .w(120.0)
                    .h(120.0)
                    .bg(Color::rgb(220, 20, 20)),
            );
        }
        col().w(200.0).h(200.0).child(parent)
    }

    fn background(&self) -> Color {
        Color::rgb(240, 240, 240)
    }
}

fn overflow_runtime(scene: OverflowScene) -> (Runtime<OverflowScene, Flaky>, Arc<AtomicUsize>) {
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

fn overflow_pixel(rt: &Runtime<OverflowScene, Flaky>, x: u32, y: u32) -> Color {
    rt.renderer()
        .surface()
        .pixel_at(x, y)
        .unwrap_or(Color::TRANSPARENT)
}

#[test]
fn failed_render_after_overflow_removal_retries_cleanly() {
    let (mut rt, failures) = overflow_runtime(OverflowScene { child: true });
    frame(&mut rt);
    assert_eq!(
        overflow_pixel(&rt, 100, 100),
        Color::rgb(220, 20, 20),
        "the overflowing child painted"
    );
    // Remove the child and fail that render: the detached damage was
    // consumed by the failed frame, so only a full retry clears it.
    rt.app_mut().child = false;
    rt.rebuild();
    failures.store(1, Ordering::SeqCst);
    frame(&mut rt);
    frame(&mut rt);
    assert_eq!(
        overflow_pixel(&rt, 100, 100),
        Color::rgb(240, 240, 240),
        "the retry repaints every pixel the removed child painted"
    );
}

#[test]
fn retry_after_detach_matches_fresh_scene() {
    let (mut rt, failures) = overflow_runtime(OverflowScene { child: true });
    frame(&mut rt);
    rt.app_mut().child = false;
    rt.rebuild();
    failures.store(1, Ordering::SeqCst);
    frame(&mut rt);
    frame(&mut rt);
    let (mut fresh, _) = overflow_runtime(OverflowScene { child: false });
    frame(&mut fresh);
    frame(&mut fresh);
    let differing = rt
        .renderer()
        .surface()
        .pixels()
        .chunks(4)
        .zip(fresh.renderer().surface().pixels().chunks(4))
        .filter(|(a, b)| {
            a.iter()
                .zip(b.iter())
                .take(3)
                .any(|(p, q)| p.abs_diff(*q) > 2)
        })
        .count();
    assert_eq!(differing, 0, "the recovered frame matches a fresh scene");
}
