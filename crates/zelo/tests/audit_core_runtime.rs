//! Audit regression tests (runtime): pointer buttons, frame retry, click clock,
//! timer deadlines/order, and surface invalidation.

use std::time::{Duration, Instant};

use zelo::cpu::{CpuRenderer, SurfaceBuffer};
use zelo::platform::PlatformApp;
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

fn by_label<'a>(arena: &'a Arena, label: &str) -> Option<(NodeId, &'a Node)> {
    arena
        .iter()
        .find(|(_, n)| n.label.as_deref() == Some(label))
}

fn center(arena: &Arena, label: &str) -> Point {
    let b = by_label(arena, label)
        .map(|(_, n)| n.bounds)
        .unwrap_or(Rect::ZERO);
    Point::new(b.x + b.width / 2.0, b.y + b.height / 2.0)
}

#[derive(Default)]
struct Log {
    events: Vec<String>,
    clicks: Vec<u32>,
}

// ---------- E3: non-primary buttons must not activate ----------
struct Btn {
    log: Log,
}
impl App for Btn {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let _ = cx;
        col()
            .w(300.0)
            .h(300.0)
            .child(El::button("Go").key("go").w(80.0).h(30.0))
    }
    fn on_event(&mut self, e: AppEvent, cx: &mut Cx<'_>) -> Update {
        match e {
            AppEvent::Activate { label, .. } => self.log.events.push(format!("activate {label:?}")),
            AppEvent::ContextMenu { .. } => self.log.events.push("contextmenu".into()),
            AppEvent::PointerDown { .. } => self.log.clicks.push(cx.clicks()),
            _ => {}
        }
        Update::None
    }
}

#[test]
fn e3_secondary_and_middle_click_do_not_activate() {
    for button in [PointerButton::Secondary, PointerButton::Middle] {
        let mut rt = Runtime::new(
            Btn {
                log: Log::default(),
            },
            Size::new(300.0, 300.0),
        );
        frame(&mut rt);
        let p = center(rt.arena(), "Go");
        let _ = rt.handle_app_event(AppEvent::PointerDown {
            button,
            position: p,
        });
        let _ = rt.handle_app_event(AppEvent::PointerUp {
            button,
            position: p,
        });
        println!("E3 {button:?}: events={:?}", rt.app().log.events);
        assert!(
            !rt.app()
                .log
                .events
                .iter()
                .any(|e| e.starts_with("activate")),
            "{button:?} click activated a primary control"
        );
    }
}

// ---------- E10: click counting must follow the runtime clock ----------
#[test]
fn e10_double_click_uses_virtual_clock() {
    let mut rt = Runtime::new(
        Btn {
            log: Log::default(),
        },
        Size::new(300.0, 300.0),
    );
    frame(&mut rt);
    let p = center(rt.arena(), "Go");
    let click = |rt: &mut Runtime<Btn>| {
        let _ = rt.handle_app_event(AppEvent::PointerDown {
            button: PointerButton::Primary,
            position: p,
        });
        let _ = rt.handle_app_event(AppEvent::PointerUp {
            button: PointerButton::Primary,
            position: p,
        });
    };
    click(&mut rt);
    // 120 frames at 1/30 s = 4 virtual seconds, far past the 450 ms window.
    for _ in 0..120 {
        rt.frame_with_dt(300, 300, 1.0 / 30.0);
    }
    click(&mut rt);
    println!(
        "E10 click counts seen by the app: {:?}",
        rt.app().log.clicks
    );
    assert_eq!(
        rt.app().log.clicks,
        vec![1, 1],
        "second click 4 virtual s later counted as a double click"
    );
}

// ---------- E9: render failure must not mark the surface valid ----------
struct Flaky {
    inner: CpuRenderer,
    fail_next: bool,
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
        if self.fail_next {
            self.fail_next = false;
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
            fail_next: false,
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

#[test]
fn e9_failed_frame_is_retried() {
    let backend = Flaky {
        inner: CpuRenderer::new(300, 300),
        fail_next: true,
        renders: 0,
    };
    let mut rt = Runtime::with_backend(
        Btn {
            log: Log::default(),
        },
        Size::new(300.0, 300.0),
        backend,
    );
    frame(&mut rt);
    let err = rt.last_error().map(str::to_owned);
    for _ in 0..3 {
        frame(&mut rt);
    }
    let renders = rt.renderer().renders;
    let lit = rt
        .renderer()
        .surface()
        .pixels()
        .chunks(4)
        .filter(|p| p[0] != 0 || p[1] != 0 || p[2] != 0)
        .count();
    println!(
        "E9 first-frame error={err:?} total render calls after 4 frames={renders} lit pixels={lit} wants_frame={}",
        rt.wants_frame()
    );
    assert!(
        renders >= 2 && lit > 0,
        "a failed frame was treated as presented and never retried"
    );
}

// ---------- E11: a timer scheduled while another is pending fires early ----------
struct Timed {
    scheduled_b: Option<Instant>,
    fired_b: Option<Instant>,
}
impl App for Timed {
    fn init(&mut self, cx: &mut Cx<'_>) {
        cx.after(Duration::from_secs(10), "A");
    }
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(100.0).h(100.0)
    }
    fn on_event(&mut self, e: AppEvent, cx: &mut Cx<'_>) -> Update {
        if matches!(e, AppEvent::KeyDown { .. }) {
            self.scheduled_b = Some(Instant::now());
            cx.after(Duration::from_secs(2), "B");
        }
        Update::None
    }
    fn on_message(&mut self, m: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if m.downcast_ref::<&str>() == Some(&"B") {
            self.fired_b = Some(Instant::now());
        }
        Update::None
    }
}

#[test]
fn e11_timer_scheduled_later_fires_on_time() {
    let mut rt = Runtime::new(
        Timed {
            scheduled_b: None,
            fired_b: None,
        },
        Size::new(100.0, 100.0),
    );
    std::thread::sleep(Duration::from_millis(1000));
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(Key::Escape, Modifiers::NONE),
    });
    let deadline_in = rt
        .next_timer_deadline()
        .map(|d| d.saturating_duration_since(Instant::now()));
    let start = Instant::now();
    while rt.app().fired_b.is_none() && start.elapsed() < Duration::from_secs(4) {
        if rt
            .next_timer_deadline()
            .is_some_and(|d| d <= Instant::now())
        {
            let _ = PlatformApp::on_event(&mut rt, zelo::platform::PlatformEvent::TimerFired);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let delay = match (rt.app().scheduled_b, rt.app().fired_b) {
        (Some(s), Some(f)) => Some(f.duration_since(s)),
        _ => None,
    };
    println!(
        "E11 2s timer B: reported deadline in {deadline_in:?}, actually fired after {delay:?}"
    );
    assert!(
        delay.is_some_and(|d| d >= Duration::from_millis(1950)),
        "2 s timer fired early"
    );
}

// ---------- E12: timers due in the same tick fire in deadline order ----------
struct Order {
    fired: Vec<&'static str>,
}
impl App for Order {
    fn init(&mut self, cx: &mut Cx<'_>) {
        cx.after(Duration::from_millis(100), "slow");
        cx.after(Duration::from_millis(50), "fast");
    }
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col()
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
    fn on_message(&mut self, m: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if let Some(s) = m.downcast_ref::<&'static str>() {
            self.fired.push(s);
        }
        Update::None
    }
}

#[test]
fn e12_coarse_tick_fires_in_deadline_order() {
    let mut rt = Runtime::new(Order { fired: vec![] }, Size::new(100.0, 100.0));
    let _ = rt.advance_timers(Duration::from_millis(200));
    println!("E12 fire order: {:?}", rt.app().fired);
    assert_eq!(rt.app().fired, vec!["fast", "slow"]);
}

// ---------- E13: DPR/size change + concurrent dirt repaints the whole surface ----------
struct Fixed;
impl App for Fixed {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(200.0).h(200.0).bg(Color::WHITE).children([
            El::button("Hover")
                .key("h")
                .w(80.0)
                .h(30.0)
                .bg(Color::rgb(200, 200, 200))
                .hover_bg(Color::rgb(255, 0, 0)),
            El::new().w(120.0).h(60.0).bg(Color::rgb(0, 0, 255)),
        ])
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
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

#[test]
fn e13_scale_change_with_dirty_node_repaints_everything() {
    let mut rt = Runtime::new(Fixed, Size::new(300.0, 300.0));
    frame(&mut rt);
    let p = center(rt.arena(), "Hover");
    let _ = rt.handle_app_event(AppEvent::PointerMoved(p));
    rt.set_viewport(Size::new(300.0, 300.0), 2.0);
    frame(&mut rt);

    let mut fresh = Runtime::new(Fixed, Size::new(300.0, 300.0));
    fresh.set_viewport(Size::new(300.0, 300.0), 2.0);
    frame(&mut fresh);
    let _ = fresh.handle_app_event(AppEvent::PointerMoved(p));
    frame(&mut fresh);
    let d = diff(rt.renderer().surface(), fresh.renderer().surface(), 2);
    println!(
        "E13 pixels differing from a clean 2x render: {d} of {}",
        600 * 600
    );
    assert_eq!(d, 0, "invalid surface was only partially repainted");
}

#[test]
fn harness_button_seam_primary_activates_secondary_does_not() {
    use zelo_harness::Agent;

    // Primary still activates through the harness seam.
    let mut agent = Agent::new(
        Runtime::new(
            Btn {
                log: Log::default(),
            },
            Size::new(300.0, 300.0),
        ),
        1.0,
    );
    agent.frame();
    let _ = agent.click_label_with(PointerButton::Primary, "Go");
    assert!(
        agent
            .target()
            .app()
            .log
            .events
            .iter()
            .any(|e| e.starts_with("activate")),
        "primary harness click must activate: {:?}",
        agent.target().app().log.events
    );

    // Secondary raises ContextMenu but never activates (T7).
    let mut agent = Agent::new(
        Runtime::new(
            Btn {
                log: Log::default(),
            },
            Size::new(300.0, 300.0),
        ),
        1.0,
    );
    agent.frame();
    let _ = agent.click_label_with(PointerButton::Secondary, "Go");
    let events = &agent.target().app().log.events;
    assert!(
        !events.iter().any(|e| e.starts_with("activate")),
        "secondary harness click activated: {events:?}"
    );
    assert!(
        events.iter().any(|e| e == "contextmenu"),
        "secondary harness click must still raise ContextMenu: {events:?}"
    );
}
