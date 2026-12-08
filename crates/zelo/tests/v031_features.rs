//! End-to-end tests for v0.3.1 features: declarative `El::action` routing,
//! the deterministic timer queue, and OS theme/drop/context-menu events.

use std::path::PathBuf;
use std::time::Duration;

use zelo::app::{App, AppEvent, Cx, Runtime, Update, WorkerMessage};
use zelo::cpu::{CpuRenderer, RenderBackend, RenderResources, SurfaceBuffer};
use zelo::platform::{PlatformApp, PlatformEvent, PointerButton};
use zelo::prelude::*;
use zelo_harness::Agent;

const SAVE: ActionId = ActionId::new("v031.save");

#[derive(Default)]
struct ErgonomicsApp {
    actions: u32,
    activations: u32,
    fired: u32,
    dark: Option<bool>,
    dropped: Option<PathBuf>,
    context: Option<(Point, NodeKey, NodeId)>,
    context_menus: u32,
    pointer_downs: u32,
}

impl App for ErgonomicsApp {
    fn init(&mut self, cx: &mut Cx<'_>) {
        cx.after(Duration::from_millis(50), "tick".to_owned());
    }

    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(320.0).h(160.0).children([
            button("Save").action(SAVE).w(120.0).h(36.0),
            button("Plain").w(120.0).h(36.0),
            button("Blocked")
                .action(SAVE)
                .disabled(true)
                .w(120.0)
                .h(36.0),
        ])
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        match event {
            AppEvent::ThemeChanged(dark) => {
                self.dark = Some(dark);
                Update::Rebuild
            }
            AppEvent::FileDropped(path) => {
                self.dropped = Some(path);
                Update::Rebuild
            }
            AppEvent::Activate { .. } => {
                self.activations = self.activations.saturating_add(1);
                Update::Rebuild
            }
            AppEvent::PointerDown {
                button: PointerButton::Primary,
                ..
            } => {
                self.pointer_downs = self.pointer_downs.saturating_add(1);
                Update::None
            }
            AppEvent::ContextMenu {
                position,
                key,
                node,
            } => {
                self.context = Some((position, key, node));
                self.context_menus = self.context_menus.saturating_add(1);
                Update::Rebuild
            }
            _ => Update::None,
        }
    }

    fn on_action(&mut self, action: ActionId, _cx: &mut Cx<'_>) -> Update {
        if action == SAVE {
            self.actions = self.actions.saturating_add(1);
            return Update::Rebuild;
        }
        Update::None
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if let Ok(text) = message.downcast::<String>()
            && text.as_str() == "tick"
        {
            self.fired = self.fired.saturating_add(1);
            return Update::Rebuild;
        }
        Update::None
    }
}

fn app() -> Runtime<ErgonomicsApp> {
    Runtime::new(ErgonomicsApp::default(), Size::new(320.0, 160.0))
}

#[test]
fn declarative_action_routes_activation_to_on_action() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(app(), 1.0);
    agent.wait_until_quiescent(8)?;

    // A node declaring .action() routes to on_action ONLY (no Activate).
    agent.click_label("Save")?;
    assert_eq!(agent.target().app().actions, 1);
    assert_eq!(
        agent.target().app().activations,
        0,
        "action nodes skip Activate"
    );

    // A plain button raises Activate only.
    agent.click_label("Plain")?;
    assert_eq!(agent.target().app().actions, 1);
    assert_eq!(agent.target().app().activations, 1);

    // A disabled action node never fires either path.
    agent.click_label("Blocked")?;
    assert_eq!(agent.target().app().actions, 1);
    assert_eq!(agent.target().app().activations, 1);

    // Keyboard route: Tab focuses Save, Enter fires its action exactly once.
    let _ = agent.target_mut().on_event(PlatformEvent::KeyDown {
        key: Key::Tab,
        modifiers: Modifiers::NONE,
        repeat: false,
    });
    agent.wait_until_quiescent(8)?;
    let _ = agent.target_mut().on_event(PlatformEvent::KeyDown {
        key: Key::Enter,
        modifiers: Modifiers::NONE,
        repeat: false,
    });
    agent.wait_until_quiescent(8)?;
    assert_eq!(agent.target().app().actions, 2);
    assert_eq!(agent.target().app().activations, 1);
    Ok(())
}

#[test]
fn menu_action_routes_through_on_menu_action() {
    let mut runtime = app();
    assert!(runtime.on_menu_action(SAVE));
    assert_eq!(runtime.app().actions, 1);
}

#[test]
fn timers_fire_deterministically_and_expose_a_deadline() {
    let mut runtime = app();
    assert!(runtime.next_timer_deadline().is_some());
    let remaining = runtime
        .next_timer_in()
        .ok_or("timer pending")
        .unwrap_or(Duration::ZERO);
    assert!(remaining > Duration::ZERO && remaining <= Duration::from_millis(50));

    // 49ms is too early; the next millisecond reaches the deadline.
    let _ = runtime.advance_timers(Duration::from_millis(49));
    assert_eq!(runtime.app().fired, 0);
    assert!(runtime.advance_timers(Duration::from_millis(1)));
    assert_eq!(runtime.app().fired, 1);
    assert!(runtime.next_timer_deadline().is_none());
}

#[test]
fn os_theme_drop_and_context_menu_events_reach_the_app() -> Result<(), Box<dyn std::error::Error>> {
    let mut runtime = app();
    runtime.frame(320, 160);

    assert!(runtime.on_event(PlatformEvent::ThemeChanged(true)));
    assert_eq!(runtime.app().dark, Some(true));
    assert!(runtime.on_event(PlatformEvent::ThemeChanged(false)));
    assert_eq!(runtime.app().dark, Some(false));

    assert!(runtime.on_event(PlatformEvent::FileDropped(PathBuf::from("/tmp/note.txt"))));
    assert_eq!(runtime.app().dropped, Some(PathBuf::from("/tmp/note.txt")));

    let (save_id, save_key, center) = runtime
        .arena()
        .iter()
        .find(|(_, node)| node.label.as_deref() == Some("Save"))
        .map(|(id, node)| {
            (
                id,
                node.key,
                Point::new(
                    node.bounds.x + node.bounds.width * 0.5,
                    node.bounds.y + node.bounds.height * 0.5,
                ),
            )
        })
        .ok_or("the Save button is mounted")?;
    let _ = runtime.on_event(PlatformEvent::PointerDown {
        button: PointerButton::Secondary,
        position: center,
    });
    assert_eq!(runtime.app().context_menus, 1);
    assert_eq!(
        runtime.app().context,
        Some((center, save_key.ok_or("save key")?, save_id))
    );

    // Negatives: secondary press on empty space and primary press on the
    // control never raise ContextMenu (primary still reaches the app).
    let _ = runtime.on_event(PlatformEvent::PointerDown {
        button: PointerButton::Secondary,
        position: Point::new(310.0, 155.0),
    });
    assert_eq!(runtime.app().context_menus, 1);
    let downs_before = runtime.app().pointer_downs;
    let _ = runtime.on_event(PlatformEvent::PointerDown {
        button: PointerButton::Primary,
        position: center,
    });
    assert_eq!(runtime.app().pointer_downs, downs_before + 1);
    assert_eq!(runtime.app().context_menus, 1);
    Ok(())
}

#[test]
fn timer_fired_event_delivers_due_timers_exactly_once() {
    let mut runtime = app();
    std::thread::sleep(Duration::from_millis(70));
    assert!(runtime.on_event(PlatformEvent::TimerFired));
    assert_eq!(runtime.app().fired, 1);
    let _ = runtime.on_event(PlatformEvent::TimerFired);
    assert_eq!(runtime.app().fired, 1, "a fired timer never fires twice");
}

/// A backend that only counts renders — proof the runtime is not hard-wired
/// to the CPU rasterizer.
#[derive(Debug)]
struct CountingRenderer {
    inner: CpuRenderer,
    renders: u32,
}

impl zelo::paint::Renderer for CountingRenderer {
    type Error = std::convert::Infallible;

    fn render(
        &mut self,
        paint: &zelo::paint::PaintList<'_>,
        dirty: &zelo::paint::DirtyRegions,
        clear_color: Color,
    ) -> Result<(), Self::Error> {
        self.renders = self.renders.saturating_add(1);
        self.inner.render(paint, dirty, clear_color)
    }
}

impl RenderBackend for CountingRenderer {
    fn new_surface(physical_width: u32, physical_height: u32) -> Self {
        Self {
            inner: CpuRenderer::new(physical_width, physical_height),
            renders: 0,
        }
    }

    fn resources(&mut self) -> &mut RenderResources {
        self.inner.render_resources_mut()
    }

    fn surface(&self) -> &SurfaceBuffer {
        self.inner.surface()
    }

    fn resize_surface(&mut self, physical_width: u32, physical_height: u32) {
        self.inner.resize(physical_width, physical_height);
    }
}

#[test]
fn runtime_drives_a_custom_renderer_backend() {
    let renderer = CountingRenderer::new_surface(320, 160);
    let mut runtime =
        Runtime::with_backend(ErgonomicsApp::default(), Size::new(320.0, 160.0), renderer);
    runtime.frame(320, 160);
    assert_eq!(runtime.renderer().renders, 1);
    assert_eq!(
        runtime.renderer().surface().pixel_at(2, 2),
        Some(zelo_kit::Theme::dark().bg),
        "the custom backend presented the app clear colour (dark theme canvas)"
    );
    // An idle frame does not re-render through the backend.
    runtime.frame(320, 160);
    assert_eq!(runtime.renderer().renders, 1);
    // A resize reaches the backend surface.
    runtime.frame(160, 80);
    assert_eq!(runtime.renderer().surface().width(), 160);
    assert_eq!(runtime.renderer().surface().height(), 80);
}

#[test]
fn pausing_the_harness_freezes_frames_so_quiescence_cannot_hang()
-> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(app(), 1.0);
    agent.set_paused(true);
    assert!(agent.is_paused());
    let frames_before = agent.frames();
    assert!(!agent.frame(), "a paused frame renders nothing");
    assert_eq!(
        agent.frames(),
        frames_before,
        "paused frames are not counted"
    );
    // Quiescence while paused is an explicit error, not a silent pass.
    assert!(matches!(
        agent.wait_until_quiescent(8),
        Err(zelo_harness::HarnessError::Paused)
    ));
    agent.set_paused(false);
    assert!(!agent.is_paused());
    assert!(agent.frame(), "resuming renders again");
    Ok(())
}
