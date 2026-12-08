//! Opt-in WebAssembly backend: the CPU rasterizer presented on a 2D
//! `<canvas>`, with DOM pointer/wheel/keyboard bridging and a
//! `requestAnimationFrame` loop that only runs while the app wants frames.
//!
//! This crate is a leaf: desktop builds never compile it, and it pulls in no
//! windowing stack — `Runtime::handle_app_event` is the whole input seam.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{
    CanvasRenderingContext2d, Event, HtmlCanvasElement, KeyboardEvent, PointerEvent, WheelEvent,
};
use web_time::Instant;
use zelo::app::{App, AppEvent, Runtime};
#[cfg(target_arch = "wasm32")]
use zelo::catalog::Catalog;
use zelo::platform::PointerButton;
use zelo_core::{Key, KeyChord, Point, Size};
use zelo_cpu::{CpuRenderer, SurfaceBuffer};

/// Bundled SIL-OFL font (Inter; see `assets/Inter-OFL.txt`).
const INTER_FONT: &[u8] = include_bytes!("../assets/Inter-Regular.ttf");
/// Canvas element id the harness page provides.
const CANVAS_ID: &str = "zelo-canvas";

fn js_err(value: wasm_bindgen::JsValue) -> String {
    value
        .as_string()
        .unwrap_or_else(|| "web canvas error".to_owned())
}

/// Presents CPU surfaces on a 2D canvas context, dirty-rectangle first.
pub struct CanvasPresenter {
    context: CanvasRenderingContext2d,
    canvas: HtmlCanvasElement,
}

impl std::fmt::Debug for CanvasPresenter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CanvasPresenter").finish_non_exhaustive()
    }
}

impl CanvasPresenter {
    pub fn new(canvas: HtmlCanvasElement) -> Result<Self, String> {
        let context = canvas
            .get_context("2d")
            .map_err(js_err)?
            .ok_or_else(|| "2d canvas context unavailable".to_owned())?
            .dyn_into::<CanvasRenderingContext2d>()
            .map_err(|_| "2d canvas context has the wrong type".to_owned())?;
        Ok(Self { context, canvas })
    }

    /// Blits `surface`, restricted to `dirty` (physical pixels) when given.
    pub fn present(
        &self,
        surface: &SurfaceBuffer,
        dirty: Option<(i32, i32, u32, u32)>,
    ) -> Result<(), String> {
        let width = surface.width();
        let height = surface.height();
        if width == 0 || height == 0 {
            return Ok(());
        }
        let image = web_sys::ImageData::new_with_u8_clamped_array_and_sh(
            wasm_bindgen::Clamped(surface.pixels()),
            width,
            height,
        )
        .map_err(js_err)?;
        match dirty {
            Some((x, y, w, h)) if w > 0 && h > 0 && (w < width || h < height) => {
                self.context
                    .put_image_data_with_dirty_x_and_dirty_y_and_dirty_width_and_dirty_height(
                        &image,
                        0.0,
                        0.0,
                        f64::from(x),
                        f64::from(y),
                        f64::from(w),
                        f64::from(h),
                    )
                    .map_err(js_err)?;
            }
            _ => {
                self.context
                    .put_image_data(&image, 0.0, 0.0)
                    .map_err(js_err)?;
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn canvas(&self) -> &HtmlCanvasElement {
        &self.canvas
    }
}

struct WebState<A: App> {
    runtime: Runtime<A>,
    presenter: CanvasPresenter,
    window: web_sys::Window,
    last_tick: Instant,
    frame_callback: Option<Rc<Closure<dyn FnMut()>>>,
}

impl<A: App> WebState<A> {
    fn physical_size(&self) -> (u32, u32) {
        (
            self.presenter.canvas.width().max(1),
            self.presenter.canvas.height().max(1),
        )
    }

    fn wants_more_frames(&self) -> bool {
        self.runtime.wants_frame()
    }

    fn frame(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick);
        self.last_tick = now;
        if self
            .runtime
            .next_timer_in()
            .is_some_and(|remaining| remaining.is_zero())
        {
            let _ = self.runtime.advance_timers(dt);
        }
        let (width, height) = self.physical_size();
        let dt_secs = dt.as_secs_f32();
        self.runtime.frame_with_dt(width, height, dt_secs);
        let _ = self.present_dirty();
        if self.wants_more_frames() {
            self.schedule();
        }
    }

    fn present_dirty(&mut self) -> Result<(), String> {
        let surface = self.runtime.renderer().surface();
        let scale = self.runtime.scale_factor().max(1.0);
        let dirty = self.runtime.last_dirty();
        let region = if dirty.is_empty() {
            None
        } else {
            let bounds = dirty.bounding_rect();
            Some((
                (bounds.x * scale).floor() as i32,
                (bounds.y * scale).floor() as i32,
                (bounds.width * scale).ceil() as u32,
                (bounds.height * scale).ceil() as u32,
            ))
        };
        self.presenter.present(surface, region)
    }

    fn schedule(&mut self) {
        let Some(callback) = self.frame_callback.clone() else {
            return;
        };
        let function: &js_sys::Function = (*callback).as_ref().unchecked_ref();
        let _ = self.window.request_animation_frame(function);
    }
}

/// Live web handle: keeps the runtime, listeners, and frame loop alive.
pub struct WebHandle<A: App> {
    state: Rc<RefCell<WebState<A>>>,
    listeners: Vec<Closure<dyn FnMut(Event)>>,
}

impl<A: App> WebHandle<A> {
    /// True while the shared web state is still referenced by the page loop.
    #[must_use]
    pub fn is_alive(&self) -> bool {
        Rc::strong_count(&self.state) > 0 && !self.listeners.is_empty()
    }
}

impl<A: App> std::fmt::Debug for WebHandle<A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebHandle").finish_non_exhaustive()
    }
}

fn document() -> Result<web_sys::Document, String> {
    web_sys::window()
        .ok_or_else(|| "no window".to_owned())?
        .document()
        .ok_or_else(|| "no document".to_owned())
}

fn element_point(canvas: &HtmlCanvasElement, client_x: f64, client_y: f64) -> Point {
    let rect = canvas.get_bounding_client_rect();
    Point::new(
        (client_x - rect.left()) as f32,
        (client_y - rect.top()) as f32,
    )
}

fn pointer_button(button: i16) -> PointerButton {
    match button {
        2 => PointerButton::Secondary,
        1 => PointerButton::Middle,
        _ => PointerButton::Primary,
    }
}

fn map_key(key: &str) -> Option<Key> {
    Some(match key {
        "Escape" => Key::Escape,
        "Enter" => Key::Enter,
        "Tab" => Key::Tab,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "ArrowLeft" => Key::ArrowLeft,
        "ArrowRight" => Key::ArrowRight,
        "ArrowUp" => Key::ArrowUp,
        "ArrowDown" => Key::ArrowDown,
        "Home" => Key::Home,
        "End" => Key::End,
        " " => Key::Space,
        _ => {
            let mut chars = key.chars();
            let first = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            Key::Character(first)
        }
    })
}

/// Mounts `app` onto the `#zelo-canvas` element with a bundled font.
pub fn mount<A: App>(app: A) -> Result<WebHandle<A>, String> {
    let window = web_sys::window().ok_or_else(|| "no window".to_owned())?;
    let doc = document()?;
    let canvas = doc
        .get_element_by_id(CANVAS_ID)
        .ok_or_else(|| format!("missing #{CANVAS_ID} canvas element"))?
        .dyn_into::<HtmlCanvasElement>()
        .map_err(|_| format!("#{CANVAS_ID} is not a canvas"))?;

    let dpr = window.device_pixel_ratio().max(1.0) as f32;
    let client_w = canvas.client_width().max(1) as f32;
    let client_h = canvas.client_height().max(1) as f32;
    canvas.set_width((client_w * dpr) as u32);
    canvas.set_height((client_h * dpr) as u32);

    let mut renderer = CpuRenderer::new((client_w * dpr) as u32, (client_h * dpr) as u32);
    renderer
        .text_engine_mut()
        .register_font_data(INTER_FONT.to_vec());
    let mut runtime = Runtime::with_backend(app, Size::new(client_w, client_h), renderer);
    runtime.set_viewport(Size::new(client_w, client_h), dpr);

    let presenter = CanvasPresenter::new(canvas.clone())?;
    let state = Rc::new(RefCell::new(WebState {
        runtime,
        presenter,
        window: window.clone(),
        last_tick: Instant::now(),
        frame_callback: None,
    }));

    // Frame loop callback (kept alive inside the shared state).
    let frame_state = Rc::clone(&state);
    let frame_callback = Closure::wrap(Box::new(move || {
        frame_state.borrow_mut().frame();
    }) as Box<dyn FnMut()>);
    state.borrow_mut().frame_callback = Some(Rc::new(frame_callback));

    let mut listeners: Vec<Closure<dyn FnMut(Event)>> = Vec::new();
    let mut listen =
        |target: &web_sys::EventTarget, kind: &str, handler: Closure<dyn FnMut(Event)>| {
            let _ = target.add_event_listener_with_callback(kind, handler.as_ref().unchecked_ref());
            listeners.push(handler);
        };

    // Pointer bridge.
    {
        let moved = Rc::clone(&state);
        listen(
            canvas.unchecked_ref::<web_sys::EventTarget>(),
            "pointermove",
            Closure::wrap(Box::new(move |event: Event| {
                let Ok(event) = event.dyn_into::<PointerEvent>() else {
                    return;
                };
                let mut state = moved.borrow_mut();
                let canvas = state.presenter.canvas().clone();
                let point = element_point(
                    &canvas,
                    f64::from(event.client_x()),
                    f64::from(event.client_y()),
                );
                state
                    .runtime
                    .handle_app_event(AppEvent::PointerMoved(point));
            }) as Box<dyn FnMut(Event)>),
        );
        let down = Rc::clone(&state);
        listen(
            canvas.unchecked_ref::<web_sys::EventTarget>(),
            "pointerdown",
            Closure::wrap(Box::new(move |event: Event| {
                let Ok(event) = event.dyn_into::<PointerEvent>() else {
                    return;
                };
                event.prevent_default();
                let mut state = down.borrow_mut();
                let canvas = state.presenter.canvas().clone();
                let point = element_point(
                    &canvas,
                    f64::from(event.client_x()),
                    f64::from(event.client_y()),
                );
                let button = pointer_button(event.button());
                state.runtime.handle_app_event(AppEvent::PointerDown {
                    button,
                    position: point,
                });
                if state.runtime.wants_frame() {
                    state.frame();
                }
            }) as Box<dyn FnMut(Event)>),
        );
        let up = Rc::clone(&state);
        listen(
            canvas.unchecked_ref::<web_sys::EventTarget>(),
            "pointerup",
            Closure::wrap(Box::new(move |event: Event| {
                let Ok(event) = event.dyn_into::<PointerEvent>() else {
                    return;
                };
                let mut state = up.borrow_mut();
                let canvas = state.presenter.canvas().clone();
                let point = element_point(
                    &canvas,
                    f64::from(event.client_x()),
                    f64::from(event.client_y()),
                );
                let button = pointer_button(event.button());
                state.runtime.handle_app_event(AppEvent::PointerUp {
                    button,
                    position: point,
                });
                if state.runtime.wants_frame() {
                    state.frame();
                }
            }) as Box<dyn FnMut(Event)>),
        );
        let context = Rc::clone(&state);
        listen(
            canvas.unchecked_ref::<web_sys::EventTarget>(),
            "contextmenu",
            Closure::wrap(Box::new(move |event: Event| {
                event.prevent_default();
                let _ = &context;
            }) as Box<dyn FnMut(Event)>),
        );
        let wheel = Rc::clone(&state);
        listen(
            canvas.unchecked_ref::<web_sys::EventTarget>(),
            "wheel",
            Closure::wrap(Box::new(move |event: Event| {
                let Ok(event) = event.dyn_into::<WheelEvent>() else {
                    return;
                };
                event.prevent_default();
                let factor = if event.delta_mode() == 1 { 16.0 } else { 1.0 };
                let mut state = wheel.borrow_mut();
                state.runtime.handle_app_event(AppEvent::Scroll {
                    delta_x: (event.delta_x() * factor) as f32,
                    delta_y: (event.delta_y() * factor) as f32,
                });
                if state.runtime.wants_frame() {
                    state.frame();
                }
            }) as Box<dyn FnMut(Event)>),
        );
    }

    // Keyboard bridge on the window.
    {
        let down = Rc::clone(&state);
        listen(
            window.unchecked_ref::<web_sys::EventTarget>(),
            "keydown",
            Closure::wrap(Box::new(move |event: Event| {
                let Ok(event) = event.dyn_into::<KeyboardEvent>() else {
                    return;
                };
                let key_name = event.key();
                if matches!(key_name.as_str(), "Tab" | " " | "ArrowUp" | "ArrowDown") {
                    event.prevent_default();
                }
                let mut state = down.borrow_mut();
                if let Some(key) = map_key(&key_name) {
                    let mut chord = KeyChord::new(key);
                    if event.ctrl_key() {
                        chord.modifiers.ctrl = true;
                    }
                    if event.meta_key() {
                        chord.modifiers.meta = true;
                    }
                    if event.shift_key() {
                        chord.modifiers.shift = true;
                    }
                    if event.alt_key() {
                        chord.modifiers.alt = true;
                    }
                    state
                        .runtime
                        .handle_app_event(AppEvent::KeyDown { key: chord });
                    if key_name.chars().count() == 1
                        && !event.ctrl_key()
                        && !event.meta_key()
                        && !event.alt_key()
                    {
                        state.runtime.handle_app_event(AppEvent::Text(key_name));
                    }
                }
                if state.runtime.wants_frame() {
                    state.frame();
                }
            }) as Box<dyn FnMut(Event)>),
        );
        let up = Rc::clone(&state);
        listen(
            window.unchecked_ref::<web_sys::EventTarget>(),
            "keyup",
            Closure::wrap(Box::new(move |event: Event| {
                let Ok(event) = event.dyn_into::<KeyboardEvent>() else {
                    return;
                };
                let mut state = up.borrow_mut();
                if let Some(key) = map_key(&event.key()) {
                    state.runtime.handle_app_event(AppEvent::KeyUp {
                        key: KeyChord::new(key),
                    });
                }
            }) as Box<dyn FnMut(Event)>),
        );
    }

    // First frame, then keep the loop alive only while the app wants frames.
    state.borrow_mut().frame();

    Ok(WebHandle { state, listeners })
}

/// Browser entry point: mounts the component catalog on `#zelo-canvas`.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    match mount(Catalog::new()) {
        Ok(handle) => {
            // The handle owns the frame loop; forgetting it keeps the app
            // alive for the page's lifetime.
            std::mem::forget(handle);
        }
        Err(error) => {
            web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&error));
        }
    }
}
