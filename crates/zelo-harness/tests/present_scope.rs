//! R12 harness present-scope tests: the agent's frame result comes from
//! `last_present()` (a background-only full repaint has an empty dirty
//! list) and from pending layout retries, never from dirty rectangles.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use zelo::cpu::{CpuRenderer, SurfaceBuffer};
use zelo::prelude::*;
use zelo_harness::{Agent, HarnessTarget};

struct BgApp {
    dark: bool,
}

impl App for BgApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(200.0).h(200.0).child(text("hi"))
    }

    fn background(&self) -> Color {
        if self.dark {
            Color::rgb(10, 10, 10)
        } else {
            Color::rgb(250, 250, 250)
        }
    }
}

fn bg_agent() -> Agent<Runtime<BgApp>> {
    let mut agent = Agent::new(
        Runtime::new(BgApp { dark: false }, Size::new(200.0, 200.0)),
        1.0,
    );
    agent.frame();
    agent.frame();
    agent
}

#[test]
fn harness_reports_background_only_full_repaint() {
    let mut agent = bg_agent();
    let clean = agent.frame();
    assert!(!clean, "an unchanged frame reports clean");
    agent.target_mut().app_mut().dark = true;
    agent.target_mut().rebuild();
    let painted = agent.frame();
    assert!(
        painted,
        "a background-only full repaint is a painted frame (R12)"
    );
}

#[test]
fn harness_unchanged_frame_reports_clean() {
    let mut agent = bg_agent();
    assert!(!agent.frame(), "a repeated unchanged frame is clean");
    assert!(agent.is_quiescent());
}

#[test]
fn harness_does_not_settle_during_pending_layout_retry() {
    let mut agent = bg_agent();
    agent.target_mut().inject_layout_failure_for_test(true);
    // A viewport change forces a layout pass for the injected failure.
    agent
        .target_mut()
        .set_viewport(Size::new(210.0, 200.0), 1.0);
    assert!(
        agent.frame(),
        "a failed layout frame reports work pending, never clean"
    );
    assert!(agent.target().layout_retry_pending());
    agent.target_mut().inject_layout_failure_for_test(false);
    agent.frame();
    assert!(agent.target().last_error().is_none(), "the retry clears");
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

#[test]
fn harness_reports_recovery_full_repaint() {
    let failures = Arc::new(AtomicUsize::new(0));
    let backend = Flaky {
        inner: CpuRenderer::new(200, 200),
        failures: Arc::clone(&failures),
    };
    let mut agent = Agent::new(
        Runtime::with_backend(BgApp { dark: false }, Size::new(200.0, 200.0), backend),
        1.0,
    );
    agent.frame();
    agent.frame();
    agent.target_mut().app_mut().dark = true;
    agent.target_mut().rebuild();
    failures.store(1, Ordering::SeqCst);
    let failed = agent.frame();
    assert!(
        failed,
        "a failed render still requests recovery, so the harness must not settle (F06)"
    );
    let recovered = agent.frame();
    assert!(
        recovered,
        "the recovery frame is a full repaint the harness must report (R12)"
    );
}

#[test]
fn wait_settled_does_not_accept_pending_render_recovery() {
    let failures = Arc::new(AtomicUsize::new(0));
    let backend = Flaky {
        inner: CpuRenderer::new(200, 200),
        failures: Arc::clone(&failures),
    };
    let mut agent = Agent::new(
        Runtime::with_backend(BgApp { dark: false }, Size::new(200.0, 200.0), backend),
        1.0,
    );
    assert!(
        agent.wait_until_quiescent(16).is_ok(),
        "initial settle succeeds"
    );
    agent.target_mut().app_mut().dark = true;
    agent.target_mut().rebuild();
    // One render failure leaves recovery pending; the next frame recovers.
    failures.store(1, Ordering::SeqCst);
    assert!(agent.frame(), "the failed frame reports pending recovery");
    assert!(
        agent.target().recovery_pending(),
        "the runtime still has pending render recovery"
    );
    assert!(agent.frame(), "the recovery frame is not quiescent");
    assert!(!agent.target().recovery_pending());
    assert!(
        agent.wait_until_quiescent(16).is_ok(),
        "settles only after recovery completes"
    );
}

#[test]
fn persistent_render_failure_cannot_settle_successfully() {
    let failures = Arc::new(AtomicUsize::new(0));
    let backend = Flaky {
        inner: CpuRenderer::new(200, 200),
        failures: Arc::clone(&failures),
    };
    let mut agent = Agent::new(
        Runtime::with_backend(BgApp { dark: false }, Size::new(200.0, 200.0), backend),
        1.0,
    );
    assert!(agent.wait_until_quiescent(16).is_ok());
    agent.target_mut().app_mut().dark = true;
    agent.target_mut().rebuild();
    failures.store(1000, Ordering::SeqCst);
    let outcome = agent.wait_until_quiescent(16);
    assert!(
        outcome.is_err(),
        "exhausted render recovery must return a harness error, got {outcome:?}"
    );
}

#[test]
fn persistent_layout_failure_cannot_settle_successfully() {
    let mut agent = bg_agent();
    agent.target_mut().inject_layout_failure_for_test(true);
    agent
        .target_mut()
        .set_viewport(Size::new(210.0, 200.0), 1.0);
    let outcome = agent.wait_until_quiescent(16);
    assert!(
        outcome.is_err(),
        "exhausted layout recovery must return a harness error, got {outcome:?}"
    );
}
