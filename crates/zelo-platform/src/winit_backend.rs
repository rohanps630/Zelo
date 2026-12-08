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

use crate::access::{AccessBridge, create_adapter};
use crate::input_map::{map_button, map_cursor, map_key, map_modifiers};
use crate::presenter::{Presenter, SoftbufferPresenter};
use crate::{
    Clipboard, CursorIcon, PlatformApp, PlatformError, PlatformEvent, PlatformWindow,
    PointerButton, WindowOptions,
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
    live_resize: bool,
    last_ime_area: Option<Rect>,
}

impl PlatformWindow for ActiveWindow {
    fn logical_size(&self) -> Size {
        let phys = self.window.inner_size();
        let scale = self.scale_factor();
        Size::new(phys.width as f32 / scale, phys.height as f32 / scale)
    }

    fn scale_factor(&self) -> f32 {
        self.window.scale_factor() as f32
    }

    fn in_live_resize(&self) -> bool {
        self.live_resize
    }

    fn request_redraw(&mut self) {
        self.window.request_redraw();
    }

    fn set_title(&mut self, title: &str) {
        self.window.set_title(title);
    }

    fn set_cursor(&mut self, icon: CursorIcon) {
        self.window.set_cursor(map_cursor(icon));
    }

    fn set_ime_cursor_area(&mut self, rect: Rect) {
        self.window.set_ime_cursor_area(
            LogicalPosition::new(f64::from(rect.x), f64::from(rect.y)),
            LogicalSize::new(f64::from(rect.width), f64::from(rect.height)),
        );
    }

    fn clipboard_get(&mut self) -> Result<String, PlatformError> {
        self.clipboard.get()
    }

    fn clipboard_set(&mut self, text: &str) -> Result<(), PlatformError> {
        self.clipboard.set(text)
    }

    fn present_rgba(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), PlatformError> {
        self.presenter.resize(width, height)?;
        self.presenter.present(rgba)
    }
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
    #[cfg(feature = "menu-bar")]
    menu: Option<muda::Menu>,
    #[cfg(feature = "menu-bar")]
    menu_spec: Option<crate::MenuBarSpec>,
    presenter_factory: Option<PresenterFactory>,
    pub(crate) active: Option<ActiveWindow>,
    pub(crate) access: Option<Adapter>,
    pub(crate) bridge: Arc<AccessBridge>,
    fatal_error: Option<PlatformError>,
}

impl<A: PlatformApp> WinitRunner<A> {
    fn present_frame(&mut self) {
        let Some(active) = self.active.as_mut() else {
            return;
        };
        let phys = active.window.inner_size();
        let scale = active.scale_factor();
        let rgba = self.app.render(phys.width, phys.height, scale);
        if let Err(err) = active.present_rgba(phys.width, phys.height, rgba) {
            self.fatal_error = Some(err);
            return;
        }

        // The frame is on screen; a live drag no longer needs the resize fast path.
        if active.live_resize {
            active.live_resize = false;
            let _ = self.app.on_event(PlatformEvent::LiveResizeChanged(false));
        }
    }

    /// Routes queued native menu clicks into typed app actions.
    #[cfg(feature = "menu-bar")]
    fn drain_menu_actions(&mut self) {
        let Some(spec) = self.menu_spec.as_ref() else {
            return;
        };
        let actions = crate::menu_bar::drain_menu_events(spec);
        let mut redraw = false;
        for action in actions {
            redraw |= self.app.on_menu_action(action);
        }
        if redraw && let Some(active) = self.active.as_mut() {
            active.request_redraw();
        }
    }
}

impl<A: PlatformApp> ApplicationHandler<()> for WinitRunner<A> {
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, (): ()) {
        let redraw = self.app.on_event(PlatformEvent::Wakeup) | self.drain_access_actions();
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
        let attrs = Window::default_attributes()
            .with_title(self.options.title.clone())
            .with_inner_size(LogicalSize::new(
                f64::from(self.options.size.width),
                f64::from(self.options.size.height),
            ))
            .with_visible(false);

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
        window.set_visible(true);

        let phys = window.inner_size();
        let presenter: Box<dyn Presenter> = match self.presenter_factory.take() {
            Some(factory) => match factory(Arc::clone(&window), phys.width, phys.height) {
                Ok(presenter) => presenter,
                Err(err) => {
                    self.fatal_error = Some(err);
                    event_loop.exit();
                    return;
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
        let logical = Size::new(phys.width as f32 / scale, phys.height as f32 / scale);
        let _ = self.app.on_event(PlatformEvent::Resized {
            size: logical,
            scale_factor: scale,
        });

        #[cfg(feature = "menu-bar")]
        if let Some(spec) = &self.options.menu_bar
            && let Some(menu) = crate::menu_bar::build_menu(spec)
        {
            crate::menu_bar::init_platform(&menu, &window);
            self.menu = Some(menu);
        }

        window.request_redraw();
        self.active = Some(ActiveWindow {
            window,
            presenter,
            clipboard: Clipboard::new(),
            cursor: Point::ZERO,
            modifiers: zelo_core::Modifiers::NONE,
            live_resize: false,
            last_ime_area: None,
        });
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
                    if !active.live_resize {
                        active.live_resize = true;
                        events.push(PlatformEvent::LiveResizeChanged(true));
                    }
                    let logical = Size::new(phys.width as f32 / scale, phys.height as f32 / scale);
                    events.push(PlatformEvent::Resized {
                        size: logical,
                        scale_factor: scale,
                    });
                }
                WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                    let phys = active.window.inner_size();
                    let new_scale = *scale_factor as f32;
                    let logical = Size::new(
                        phys.width as f32 / new_scale,
                        phys.height as f32 / new_scale,
                    );
                    events.push(PlatformEvent::Resized {
                        size: logical,
                        scale_factor: new_scale,
                    });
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
                    let point = Point::new(
                        touch.location.x as f32 / scale,
                        touch.location.y as f32 / scale,
                    );
                    active.cursor = point;
                    let mapped = match touch.phase {
                        winit::event::TouchPhase::Started => PlatformEvent::PointerDown {
                            button: PointerButton::Primary,
                            position: point,
                        },
                        winit::event::TouchPhase::Moved => PlatformEvent::PointerMoved(point),
                        winit::event::TouchPhase::Ended | winit::event::TouchPhase::Cancelled => {
                            PlatformEvent::PointerUp {
                                button: PointerButton::Primary,
                                position: point,
                            }
                        }
                    };
                    events.push(mapped);
                }
                WindowEvent::KeyboardInput { event, .. } => {
                    if let Some(key) = map_key(&event.logical_key) {
                        let modifiers = active.modifiers;
                        match event.state {
                            winit::event::ElementState::Pressed => {
                                events.push(PlatformEvent::KeyDown {
                                    key,
                                    modifiers,
                                    repeat: event.repeat,
                                });
                                // Printable keys commit text unless a shortcut modifier is held.
                                let shortcut = modifiers.ctrl || modifiers.meta || modifiers.alt;
                                if !shortcut
                                    && let Some(text) = event.text.as_ref()
                                    && !text.is_empty()
                                    && !text.chars().any(char::is_control)
                                {
                                    events.push(PlatformEvent::TextCommitted(text.to_string()));
                                }
                            }
                            winit::event::ElementState::Released => {
                                events.push(PlatformEvent::KeyUp { key, modifiers });
                            }
                        }
                    }
                }
                WindowEvent::Ime(Ime::Preedit(text, cursor)) => {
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
                    events.push(PlatformEvent::TextCommitted(text.clone()));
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
                _ => {}
            }
        }

        if close_requested {
            let _ = self.app.on_event(PlatformEvent::CloseRequested);
            event_loop.exit();
            return;
        }

        let is_redraw = matches!(&event, WindowEvent::RedrawRequested);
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

        let mut request_redraw = false;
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
        // Idle costs 0% CPU: block on input, pace frames only while animating,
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
            wake = Some(now + ANIMATION_FRAME);
            if let Some(active) = self.active.as_mut() {
                active.request_redraw();
            }
        }
        if let Some(deadline) = self.app.next_timer_deadline() {
            wake = Some(wake.map_or(deadline, |current| current.min(deadline)));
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
        #[cfg(feature = "menu-bar")]
        self.drain_menu_actions();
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

    #[cfg(feature = "menu-bar")]
    let menu_spec = options.menu_bar.clone();
    let mut runner = WinitRunner {
        options,
        app,
        active: None,
        access: None,
        bridge: AccessBridge::new(),
        fatal_error: None,
        #[cfg(feature = "menu-bar")]
        menu: None,
        #[cfg(feature = "menu-bar")]
        menu_spec,
        presenter_factory,
    };

    event_loop
        .run_app(&mut runner)
        .map_err(|err| PlatformError::PresentFailed(err.to_string()))?;

    if let Some(err) = runner.fatal_error {
        return Err(err);
    }
    Ok(())
}

/// Maps a `winit` window theme onto the dark-mode flag apps consume.
fn theme_is_dark(theme: winit::window::Theme) -> bool {
    matches!(theme, winit::window::Theme::Dark)
}

#[cfg(test)]
mod tests {
    use super::theme_is_dark;
    use winit::window::Theme;

    #[test]
    fn theme_mapping() {
        assert!(theme_is_dark(Theme::Dark));
        assert!(!theme_is_dark(Theme::Light));
    }
}
