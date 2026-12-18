//! R07 layout-retry tests: a failed layout independently requests one
//! bounded retry frame, and the retry succeeds without new input.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use zelo_core::Size;
use zelo_core::{Color, DirtyFlags, NodeKey, OverlaySide, Point};
use zelo_cpu::{CpuRenderer, RenderBackend, RenderResources, SurfaceBuffer};
use zelo_kit::{El, button, col, text};
use zelo_paint::{DirtyRegions, PaintList, Renderer};

use super::super::{App, AppEvent, Cx, PresentScope, Update};
use super::Runtime;

struct Simple;

impl App for Simple {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(100.0).h(50.0).child(text("hi"))
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

struct FlakyRender {
    inner: CpuRenderer,
    failures: Arc<AtomicUsize>,
}

impl Renderer for FlakyRender {
    type Error = String;
    fn render(
        &mut self,
        paint: &PaintList<'_>,
        dirty: &DirtyRegions,
        clear: Color,
    ) -> Result<(), String> {
        if self.failures.load(Ordering::SeqCst) > 0 {
            return Err("injected render failure".to_owned());
        }
        match self.inner.render(paint, dirty, clear) {
            Ok(()) => Ok(()),
            Err(never) => match never {},
        }
    }
}

impl RenderBackend for FlakyRender {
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
fn persistent_render_failure_stops_requesting_frames() {
    let failures = Arc::new(AtomicUsize::new(1000));
    let backend = FlakyRender {
        inner: CpuRenderer::new(200, 100),
        failures: Arc::clone(&failures),
    };
    let mut rt = Runtime::with_backend(Simple, Size::new(200.0, 100.0), backend);
    rt.frame(200, 100);
    assert!(rt.render_retry_pending(), "first failure requests recovery");
    rt.frame(200, 100);
    assert!(
        !rt.render_retry_pending(),
        "persistent render failures exhaust their bounded retries"
    );
    assert!(
        !rt.wants_frame(),
        "a persistent render failure must stop requesting frames"
    );
    // New work rearms bounded recovery; a successful render clears it.
    failures.store(0, Ordering::SeqCst);
    rt.set_viewport(Size::new(210.0, 100.0), 1.0);
    assert!(rt.wants_frame(), "new work re-arms render recovery");
    rt.frame(210.0 as u32, 100);
    assert!(rt.last_error().is_none(), "render recovers on new work");
    assert!(rt.frame_committed());
}

#[test]
fn permanent_initial_render_failure_exits_instead_of_waiting_hidden() {
    let failures = Arc::new(AtomicUsize::new(1000));
    let backend = FlakyRender {
        inner: CpuRenderer::new(200, 100),
        failures: Arc::clone(&failures),
    };
    let mut rt = Runtime::with_backend(Simple, Size::new(200.0, 100.0), backend);
    rt.frame(200, 100);
    rt.frame(200, 100);
    assert!(!rt.render_retry_pending());
    assert!(
        !rt.wants_frame(),
        "exhausted render retries stop frame demand"
    );
    let reason = rt.startup_failure_reason();
    assert!(
        reason
            .as_deref()
            .is_some_and(|message| message.contains("initial render failed")),
        "exhausted initial render must surface a terminal startup failure: {reason:?}"
    );
}

#[test]
fn deferred_first_present_then_render_exhaustion_reports_startup_failure() {
    let failures = Arc::new(AtomicUsize::new(0));
    let backend = FlakyRender {
        inner: CpuRenderer::new(200, 100),
        failures: Arc::clone(&failures),
    };
    let mut rt = Runtime::with_backend(Simple, Size::new(200.0, 100.0), backend);
    rt.frame(200, 100);
    assert!(rt.frame_committed(), "the first frame renders");
    assert!(
        rt.startup_failure_reason().is_none(),
        "a successful initial render has no failure yet"
    );
    // The first present was deferred (the frontend has not confirmed it),
    // so a later render exhaustion must still count as a startup failure.
    failures.store(1000, Ordering::SeqCst);
    rt.set_viewport(Size::new(210.0, 100.0), 1.0);
    rt.frame(210, 100);
    rt.frame(210, 100);
    assert!(!rt.render_retry_pending());
    let reason = rt.startup_failure_reason();
    assert!(
        reason
            .as_deref()
            .is_some_and(|message| message.contains("initial render failed")),
        "render exhaustion before the first confirmed present must report a startup failure: {reason:?}"
    );
}

#[test]
fn runtime_layout_failure_requests_another_frame() {
    let mut rt = Runtime::new(Simple, Size::new(200.0, 100.0));
    rt.layout.inject_layout_failure_for_test(true);
    rt.frame(200, 100);
    assert!(
        rt.last_error().is_some_and(|e| e.contains("layout")),
        "the failed layout is reported"
    );
    assert!(
        rt.wants_frame(),
        "a failed layout independently requests a retry frame (R07)"
    );
    assert_eq!(
        rt.last_present(),
        PresentScope::None,
        "a failed layout frame presents nothing new"
    );
    // Bounded: a persistent failure stops demanding retries.
    rt.frame(200, 100);
    assert!(
        !rt.wants_frame(),
        "the retry is bounded, never a permanent failure loop"
    );
}

#[test]
fn layout_retry_succeeds_without_new_input() {
    let mut rt = Runtime::new(Simple, Size::new(200.0, 100.0));
    rt.layout.inject_layout_failure_for_test(true);
    rt.frame(200, 100);
    assert!(rt.wants_frame());
    rt.layout.inject_layout_failure_for_test(false);
    rt.frame(200, 100);
    assert!(
        rt.last_error().is_none(),
        "the retry clears the error with no new input"
    );
    assert!(!rt.wants_frame(), "the successful retry settles");
}

#[test]
fn failed_layout_preserves_required_dirty_state() {
    let mut rt = Runtime::new(Simple, Size::new(200.0, 100.0));
    rt.layout.inject_layout_failure_for_test(true);
    rt.frame(200, 100);
    // The layout cache was not published: the retry recomputes the same
    // inputs and lands the geometry a clean pass produces.
    rt.layout.inject_layout_failure_for_test(false);
    rt.frame(200, 100);
    let bounds = rt
        .root()
        .and_then(|id| rt.arena().get(id))
        .map(|node| node.bounds);
    let mut fresh = Runtime::new(Simple, Size::new(200.0, 100.0));
    fresh.frame(200, 100);
    let expected = fresh
        .root()
        .and_then(|id| fresh.arena().get(id))
        .map(|node| node.bounds);
    assert!(bounds.is_some(), "the retry laid the tree out");
    assert_eq!(bounds, expected, "the retry restores the expected geometry");
}

#[test]
fn stalled_layout_retries_after_viewport_work() {
    let mut rt = Runtime::new(Simple, Size::new(200.0, 100.0));
    rt.layout.inject_layout_failure_for_test(true);
    for _ in 0..3 {
        rt.frame(200, 100);
    }
    assert!(!rt.wants_frame(), "persistent failures reach the retry cap");
    rt.layout.inject_layout_failure_for_test(false);
    rt.set_viewport(Size::new(210.0, 100.0), 1.0);
    rt.frame(210, 100);
    assert!(
        rt.last_error().is_none(),
        "new viewport work retries layout"
    );
    assert!(
        !rt.layout_stalled,
        "successful transaction clears stalled state"
    );
}

#[test]
fn stalled_layout_retries_after_layout_epoch_changes() {
    let mut rt = Runtime::new(Simple, Size::new(200.0, 100.0));
    rt.layout.inject_layout_failure_for_test(true);
    for _ in 0..3 {
        rt.frame(200, 100);
    }
    assert!(rt.layout_stalled);
    rt.layout.inject_layout_failure_for_test(false);
    let root = rt.root();
    assert!(root.is_some(), "the simple app has a root");
    let Some(root) = root else { return };
    assert!(
        rt.arena
            .mark_dirty(root, zelo_core::DirtyFlags::LAYOUT)
            .is_ok(),
        "outside a frame, layout dirt is accepted"
    );
    assert!(
        rt.wants_frame(),
        "new layout epoch re-arms frame demand immediately"
    );
    rt.frame(200, 100);
    assert!(!rt.layout_stalled, "changed layout epoch re-arms layout");
    assert!(rt.last_error().is_none(), "new work completes successfully");
}

struct Anchored;

impl App for Anchored {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col()
            .key("root")
            .w(240.0)
            .h(120.0)
            .child(button("anchor").key("anchor").w(70.0).h(28.0))
            .child(
                col()
                    .key("tip")
                    .w(80.0)
                    .h(36.0)
                    .anchor(NodeKey::path(&["root", "anchor"]), OverlaySide::Below),
            )
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn anchor_relayout_failure_fails_transaction_and_recovers() {
    let mut rt = Runtime::new(Anchored, Size::new(240.0, 120.0));
    rt.frame(240, 120);
    let anchor_key = NodeKey::path(&["root", "anchor"]);
    let anchor = rt.node_by_key(anchor_key);
    assert!(anchor.is_some(), "the initial anchored tree is mounted");
    let Some(anchor) = anchor else {
        return;
    };
    let epoch = rt.arena.layout_epoch();
    assert!(rt.surface_valid());
    let prior_surface = rt.renderer.surface().pixels().to_vec();
    if let Ok(Some(node)) = rt.arena.get_mut(anchor) {
        node.offset = Point::new(45.0, 0.0);
    }
    assert!(rt.arena.mark_dirty(anchor, DirtyFlags::TRANSFORM).is_ok());
    assert_eq!(
        rt.arena.layout_epoch(),
        epoch,
        "transform dirt skips main layout"
    );
    rt.layout.inject_layout_failure_for_test(true);
    rt.frame(240, 120);
    assert_eq!(
        rt.layout_failures, 1,
        "anchor failure counts once per transaction"
    );
    assert_eq!(
        rt.last_present(),
        PresentScope::None,
        "failed transaction paints nothing"
    );
    assert!(
        !rt.surface_valid(),
        "a pending upload must wait for recovery"
    );
    assert_eq!(
        rt.renderer.surface().pixels(),
        prior_surface,
        "previous pixels remain intact"
    );

    rt.layout.inject_layout_failure_for_test(false);
    rt.frame(240, 120);
    assert_eq!(
        rt.layout_failures, 0,
        "successful anchor retry resets the budget"
    );
    assert!(rt.surface_valid());
    assert_ne!(
        rt.last_present(),
        PresentScope::None,
        "recovery repaints the moved overlay"
    );
}
