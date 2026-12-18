//! Default zero-fork `winit` + `softbuffer` desktop adapter with 0% idle CPU.
#![cfg(not(target_arch = "wasm32"))]

use std::sync::Arc;

use accesskit_winit::Adapter;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{Ime, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};
use zelo_core::{Point, Rect, Size};

mod geometry;
mod menu_action;
mod pacing;
mod present;
#[cfg(test)]
mod present_tests;
mod settings;
mod window_attrs;

use pacing::animation_pacing;

use present::{theme_is_dark, unoccluded_requests_redraw};

use crate::access::{AccessBridge, create_adapter};
use crate::input_map::{map_button, map_cursor, map_key, map_modifiers, should_commit_text};
use crate::presenter::{Presenter, SoftbufferPresenter};
use crate::{
    Clipboard, CursorIcon, PlatformApp, PlatformError, PlatformEvent, PlatformWindow, WindowOptions,
};

/// Paced tick used only while springs are still settling (~120 Hz).
const ANIMATION_FRAME: std::time::Duration = std::time::Duration::from_millis(8);

/// One live native window plus its presentation surface and clipboard.
pub(crate) struct ActiveWindow {
    window: Arc<Window>,
    presenter: Box<dyn Presenter>,
    clipboard: Clipboard,
    cursor: Point,
    modifiers: zelo_core::Modifiers,
    last_ime_area: Option<Rect>,
    /// An IME composition is in progress (key text is suppressed, T11a/c).
    composing: bool,
    /// First-touch ownership (T37e).
    touch_tracker: crate::input_map::TouchTracker,
    /// Last logical size sent to the app; the invariant a pure
    /// scale-factor change must preserve (see `geometry`).
    logical_size: Size,
    /// H9: flipped once the first frame has been presented and the
    /// (initially hidden) window shown.
    shown: bool,
}

type PresenterFactory = Box<
    dyn FnOnce(
        std::sync::Arc<Window>,
        u32,
        u32,
    ) -> Result<Box<dyn Presenter + 'static>, PlatformError>,
>;

pub(crate) struct WinitRunner<A: PlatformApp> {
    options: WindowOptions,
    pub(crate) app: A,
    // The menu drops before the window it was attached to (field order).
    menu: Option<muda::Menu>,
    menu_spec: Option<crate::MenuBarSpec>,
    /// macOS accessibility-display probe (Phase 7/J7).
    settings: Option<settings::SettingsProbe>,
    presenter_factory: Option<PresenterFactory>,
    pub(crate) active: Option<ActiveWindow>,
    pub(crate) access: Option<Adapter>,
    pub(crate) bridge: Arc<AccessBridge>,
    fatal_error: Option<PlatformError>,
    next_animation_frame: Option<std::time::Instant>,
}

impl<A: PlatformApp> ApplicationHandler<()> for WinitRunner<A> {
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, (): ()) {
        let mut redraw = self.app.on_event(PlatformEvent::Wakeup);
        // Phase 6: a wake landing here is either app work or an AccessKit
        // connection/action on an idle window. Publish a queued initial
        // tree now (guarded to post-first-frame inside `publish_access`)
        // so a new AX client gets the full tree without input; AX actions
        // drained below still request their usual redraw + republish.
        if self.bridge.wants_tree() {
            self.publish_access();
        }
        redraw |= self.drain_access_actions();
        let title = self.app.take_title_update();
        if let Some(active) = self.active.as_mut() {
            if let Some(title) = title {
                active.set_title(&title);
            }
            if redraw || self.app.wants_animation() {
                active.request_redraw();
            }
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.active.is_some() {
            return;
        }
        let mut attrs = Window::default_attributes()
            .with_title(self.options.title.clone())
            .with_visible(false);
        // J4: centre on the primary monitor, clamped to its visible
        // frame (documented choice — no remembered frame; see geometry).
        let (size, position) =
            geometry::initial_placement(event_loop, self.options.size, self.options.min_size);
        if let Some(position) = position {
            attrs = attrs.with_position(LogicalPosition::new(
                f64::from(position.x),
                f64::from(position.y),
            ));
        }
        attrs = attrs.with_inner_size(LogicalSize::new(
            f64::from(size.width),
            f64::from(size.height),
        ));
        attrs = window_attrs::apply(attrs, &self.options);

        let window = match event_loop.create_window(attrs) {
            Ok(window) => Arc::new(window),
            Err(err) => {
                self.fatal_error = Some(PlatformError::WindowCreateFailed(err.to_string()));
                event_loop.exit();
                return;
            }
        };

        // AccessKit must attach before the window is shown for the first time.
        self.access = Some(create_adapter(event_loop, &window, &self.bridge));
        window.set_ime_allowed(true);
        // H9: stays hidden until the first frame is presented
        // (`present_frame` calls `set_visible(true)`), so a slow first
        // frame cannot flash an empty/black window.

        let phys = window.inner_size();
        let presenter: Box<dyn Presenter> = match self.presenter_factory.take() {
            Some(factory) => match factory(Arc::clone(&window), phys.width, phys.height) {
                Ok(presenter) => presenter,
                Err(err) => {
                    // Decided once at startup (T19): a failed GPU
                    // presenter falls back to the CPU presenter fed by
                    // the renderer's CPU mirror — never a live switch,
                    // never an exit with a working CPU path available.
                    let _ = self.app.note_runtime_error(&format!(
                        "gpu presenter failed ({err}); falling back to CPU presenter"
                    ));
                    if crate::presenter::startup_presenter(false)
                        == crate::presenter::StartupPresenter::CpuFallback
                    {
                        match SoftbufferPresenter::new(Arc::clone(&window)) {
                            Ok(fallback) => Box::new(fallback),
                            Err(fallback_err) => {
                                self.fatal_error = Some(fallback_err);
                                event_loop.exit();
                                return;
                            }
                        }
                    } else {
                        self.fatal_error = Some(err);
                        event_loop.exit();
                        return;
                    }
                }
            },
            None => match SoftbufferPresenter::new(Arc::clone(&window)) {
                Ok(presenter) => Box::new(presenter),
                Err(err) => {
                    self.fatal_error = Some(err);
                    event_loop.exit();
                    return;
                }
            },
        };

        let scale = window.scale_factor() as f32;
        let phys = window.inner_size();
        let logical = geometry::logical_size(phys.width, phys.height, scale);
        let _ = self
            .app
            .on_event(geometry::resized_event(phys.width, phys.height, scale));
        // Initial OS theme (T34c): deliver once at startup so apps learn
        // the system preference without waiting for a change. Reduced
        // motion has no winit desktop API (deferred; `Cx::set_reduced_motion`
        // remains the documented path).
        let _ = self.app.on_event(PlatformEvent::ThemeChanged(theme_is_dark(
            window.theme().unwrap_or(winit::window::Theme::Light),
        )));
        // J7: deliver the initial accessibility-display snapshot once.
        let probe = settings::SettingsProbe::new();
        let _ = self
            .app
            .on_event(PlatformEvent::AccessibilityChanged(probe.current()));
        self.settings = Some(probe);

        self.install_menu(&window);

        window.request_redraw();
        self.active = Some(ActiveWindow {
            window,
            presenter,
            clipboard: Clipboard::new(),
            cursor: Point::ZERO,
            modifiers: zelo_core::Modifiers::NONE,
            last_ime_area: None,
            composing: false,
            touch_tracker: crate::input_map::TouchTracker::default(),
            logical_size: logical,
            shown: false,
        });
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        let _ = self.app.on_event(PlatformEvent::Shutdown);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        if self.active.is_none() {
            return;
        }

        #[cfg(target_os = "macos")]
        if let Some(probe) = self.settings.as_mut() {
            probe.observe(&event);
        }

        // Translate the native event first, so the app is never called while the
        // window state is borrowed.
        let mut events: Vec<PlatformEvent> = Vec::new();
        let mut close_requested = false;
        {
            let Some(active) = self.active.as_mut() else {
                return;
            };
            if let Some(adapter) = self.access.as_mut() {
                adapter.process_event(&active.window, &event);
            }
            let scale = active.scale_factor();

            match &event {
                WindowEvent::CloseRequested => close_requested = true,
                WindowEvent::ModifiersChanged(modifiers) => {
                    active.modifiers = map_modifiers(modifiers.state());
                }
                WindowEvent::Resized(phys) => {
                    active.logical_size = geometry::logical_size(phys.width, phys.height, scale);
                    events.push(geometry::resized_event(phys.width, phys.height, scale));
                }
                WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                    // `inner_size()` is still the old physical size here on
                    // Windows/X11/Wayland, so the tracked logical size is
                    // the only portable invariant; winit's following
                    // `Resized` delivers the exact size at the new scale.
                    events.push(geometry::scale_factor_changed_event(
                        active.logical_size,
                        *scale_factor as f32,
                    ));
                }
                WindowEvent::CursorLeft { .. } => {
                    events.push(PlatformEvent::PointerLeft);
                }
                WindowEvent::CursorMoved { position, .. } => {
                    let point = Point::new(position.x as f32 / scale, position.y as f32 / scale);
                    active.cursor = point;
                    events.push(PlatformEvent::PointerMoved(point));
                }
                WindowEvent::MouseInput { state, button, .. } => {
                    if let Some(button) = map_button(*button) {
                        let position = active.cursor;
                        let mapped = match state {
                            winit::event::ElementState::Pressed => {
                                PlatformEvent::PointerDown { button, position }
                            }
                            winit::event::ElementState::Released => {
                                PlatformEvent::PointerUp { button, position }
                            }
                        };
                        events.push(mapped);
                    }
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    // Positive delta_y means scroll down (increasing content offset),
                    // matching VirtualList::scroll_by and headless harness conventions.
                    let (delta_x, delta_y) = match delta {
                        MouseScrollDelta::LineDelta(x, y) => (-x * 24.0, -y * 24.0),
                        MouseScrollDelta::PixelDelta(p) => {
                            (-(p.x as f32) / scale, -(p.y as f32) / scale)
                        }
                    };
                    events.push(PlatformEvent::Scroll { delta_x, delta_y });
                }
                WindowEvent::Touch(touch) => {
                    // Touch taps/drags arrive as touch on 2-in-1s and tablets;
                    // map them onto the pointer path so controls just work.
                    // Only the first active touch owns the pointer (T37e).
                    if let Some((mapped, point)) = active.touch_tracker.accept(touch, scale) {
                        active.cursor = point;
                        events.push(mapped);
                    }
                }
                WindowEvent::KeyboardInput { event, .. } => {
                    let modifiers = active.modifiers;
                    if let Some(key) = map_key(&event.logical_key) {
                        match event.state {
                            winit::event::ElementState::Pressed => {
                                events.push(PlatformEvent::KeyDown {
                                    key,
                                    modifiers,
                                    repeat: event.repeat,
                                });
                            }
                            winit::event::ElementState::Released => {
                                events.push(PlatformEvent::KeyUp { key, modifiers });
                            }
                        }
                    }
                    // Text commit is independent of key mapping: dead,
                    // unidentified, and modifier-composed characters
                    // (Option/AltGr) still produce text (T11a).
                    if event.state == winit::event::ElementState::Pressed
                        && should_commit_text(event.text.as_deref(), modifiers, active.composing)
                        && let Some(text) = event.text.as_deref()
                    {
                        events.push(PlatformEvent::TextCommitted(text.to_string()));
                    }
                }
                WindowEvent::Ime(Ime::Preedit(text, cursor)) => {
                    active.composing = !text.is_empty();
                    let preedit = if text.is_empty() {
                        None
                    } else {
                        Some(text.clone())
                    };
                    events.push(PlatformEvent::ImePreedit {
                        text: preedit,
                        cursor: *cursor,
                    });
                }
                WindowEvent::Ime(Ime::Commit(text)) => {
                    active.composing = false;
                    events.push(PlatformEvent::TextCommitted(text.clone()));
                }
                WindowEvent::Ime(Ime::Disabled) => {
                    active.composing = false;
                }
                WindowEvent::Focused(focused) => {
                    events.push(PlatformEvent::FocusChanged(*focused));
                }
                WindowEvent::ThemeChanged(theme) => {
                    events.push(PlatformEvent::ThemeChanged(theme_is_dark(*theme)));
                }
                WindowEvent::DroppedFile(path) => {
                    events.push(PlatformEvent::FileDropped(path.clone()));
                }
                WindowEvent::HoveredFile(path) => {
                    events.push(PlatformEvent::HoveredFile(path.clone()));
                }
                WindowEvent::HoveredFileCancelled => {
                    events.push(PlatformEvent::HoveredFileCancelled);
                }
                _ => {}
            }
        }

        if close_requested {
            // The app may veto the close (T22a); only an allowed close exits.
            if self.app.on_event(PlatformEvent::CloseRequested) {
                event_loop.exit();
            }
            return;
        }

        let is_redraw = matches!(&event, WindowEvent::RedrawRequested);
        let became_unoccluded = matches!(&event, WindowEvent::Occluded(occluded) if unoccluded_requests_redraw(*occluded));
        if is_redraw {
            self.present_frame();
            // Layout and caret geometry are now fresh; re-anchor the IME popup if moved.
            let ime_area = self.app.ime_cursor_area();
            if let Some(active) = self.active.as_mut()
                && ime_area != active.last_ime_area
            {
                active.last_ime_area = ime_area;
                if let Some(area) = ime_area {
                    active.set_ime_cursor_area(area);
                }
            }
        }
        let mut request_redraw = became_unoccluded;
        for event in events {
            request_redraw |= self.app.on_event(event);
        }
        request_redraw |= self.drain_access_actions();

        let cursor_icon = self.app.cursor_icon();
        let title = self.app.take_title_update();
        if let Some(active) = self.active.as_mut() {
            if matches!(&event, WindowEvent::CursorMoved { .. }) {
                active.set_cursor(cursor_icon);
            }
            if let Some(title) = title {
                active.set_title(&title);
            }
            if request_redraw {
                active.request_redraw();
            }
        }

        if is_redraw {
            self.publish_access();
            if self.fatal_error.is_some() {
                event_loop.exit();
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // J7 (macOS): poll the accessibility-display probe on its own
        // adaptive cadence — a stat, not a spawn; see `settings`.
        if let Some(changed) = self.settings.as_mut().and_then(|probe| probe.tick())
            && self
                .app
                .on_event(PlatformEvent::AccessibilityChanged(changed))
            && let Some(active) = self.active.as_mut()
        {
            active.request_redraw();
        }
        // Idle costs ~0% CPU: block on input, pace frames only while animating,
        // and wake at the earliest timer deadline instead of polling.
        let now = std::time::Instant::now();
        if self
            .app
            .next_timer_deadline()
            .is_some_and(|deadline| deadline <= now)
            && self.app.on_event(PlatformEvent::TimerFired)
            && let Some(active) = self.active.as_mut()
        {
            active.request_redraw();
        }
        let mut wake: Option<std::time::Instant> = None;
        if self.app.wants_animation() {
            let frame = crate::power::recommended_frame_interval(crate::power::power_snapshot())
                .max(ANIMATION_FRAME);
            let (due, redraw) = animation_pacing(self.next_animation_frame, now, frame);
            self.next_animation_frame = Some(due);
            if redraw && let Some(active) = self.active.as_mut() {
                active.request_redraw();
            }
            wake = Some(wake.map_or(due, |current| current.min(due)));
        } else {
            self.next_animation_frame = None;
        }
        if let Some(deadline) = self.app.next_timer_deadline() {
            wake = Some(wake.map_or(deadline, |current| current.min(deadline)));
        }
        if let Some(poll) = self.settings.as_ref().and_then(|probe| probe.deadline()) {
            wake = Some(wake.map_or(poll, |current| current.min(poll)));
        }
        match wake {
            Some(when) => event_loop.set_control_flow(ControlFlow::WaitUntil(when)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
        if self.drain_access_actions()
            && let Some(active) = self.active.as_mut()
        {
            active.request_redraw();
        }
        self.drain_menu_actions(event_loop);
    }
}

/// Runs a native desktop window using `winit` + `softbuffer` with 0% idle CPU.
pub fn run_winit_app<A: PlatformApp>(options: WindowOptions, app: A) -> Result<(), PlatformError> {
    run_winit_app_inner(options, app, None)
}

/// Runs a native desktop window with a caller-supplied presenter factory
/// (invoked once with the created window and its physical size).
pub fn run_winit_app_with_presenter<A: PlatformApp, P, F>(
    options: WindowOptions,
    app: A,
    factory: F,
) -> Result<(), PlatformError>
where
    P: Presenter + 'static,
    F: FnOnce(std::sync::Arc<Window>, u32, u32) -> Result<P, PlatformError> + 'static,
{
    let boxed: PresenterFactory = Box::new(move |window, width, height| {
        factory(window, width, height)
            .map(|presenter| -> Box<dyn Presenter + 'static> { Box::new(presenter) })
    });
    run_winit_app_inner(options, app, Some(boxed))
}

fn run_winit_app_inner<A: PlatformApp>(
    options: WindowOptions,
    mut app: A,
    presenter_factory: Option<PresenterFactory>,
) -> Result<(), PlatformError> {
    let event_loop = EventLoop::<()>::with_user_event()
        .build()
        .map_err(|err| PlatformError::WindowCreateFailed(err.to_string()))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    app.set_waker(Arc::new(move || {
        let _ = proxy.send_event(());
    }));
    // The AccessKit bridge wakes the same loop when a client connects or
    // sends an action while the window is idle (Phase 6/J1).
    let bridge = AccessBridge::new();
    let access_proxy = event_loop.create_proxy();
    bridge.set_waker(Arc::new(move || {
        let _ = access_proxy.send_event(());
    }));

    let menu_spec = options.menu_bar.clone();
    let mut runner = WinitRunner {
        options,
        app,
        active: None,
        access: None,
        bridge,
        fatal_error: None,
        menu: None,
        menu_spec,
        settings: None,
        presenter_factory,
        next_animation_frame: None,
    };

    event_loop
        .run_app(&mut runner)
        .map_err(|err| PlatformError::PresentFailed(err.to_string()))?;

    if let Some(err) = runner.fatal_error {
        return Err(err);
    }
    Ok(())
}
