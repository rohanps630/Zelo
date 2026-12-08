//! Opt-in WebAssembly backend: the CPU rasterizer presented on a 2D
//! `<canvas>`, with DOM pointer/wheel/keyboard bridging and a
//! `requestAnimationFrame` loop that only runs while the app wants frames.
//!
//! This crate is a leaf: desktop builds never compile it, and it pulls in no
//! windowing stack — `Runtime::handle_app_event` is the whole input seam.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
mod presenter;

pub use presenter::CanvasPresenter;
pub(crate) use presenter::{js_err, log_error};

use wasm_bindgen::closure::Closure;
use web_sys::{Event, HtmlCanvasElement, KeyboardEvent, PointerEvent, WheelEvent};
use web_time::Instant;
use zelo::app::{App, AppEvent, Runtime};
#[cfg(all(target_arch = "wasm32", feature = "catalog"))]
use zelo::catalog::Catalog;
use zelo_core::{Key, KeyChord, Point, PointerButton, Rect, Size};
use zelo_cpu::CpuRenderer;

/// Bundled SIL-OFL font (Inter; see `assets/Inter-OFL.txt`).
const INTER_FONT: &[u8] = include_bytes!("../assets/Inter-Regular.ttf");
/// Canvas element id the harness page provides.
const CANVAS_ID: &str = "zelo-canvas";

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
            self.presenter.canvas().width().clamp(1, MAX_CANVAS_DIM),
            self.presenter.canvas().height().clamp(1, MAX_CANVAS_DIM),
        )
    }

    fn wants_more_frames(&self) -> bool {
        self.runtime.wants_frame()
    }

    fn frame(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick);
        self.last_tick = now;
        if self.runtime.next_timer_in().is_some() {
            let _ = self.runtime.advance_timers(dt);
        }
        let (width, height) = self.physical_size();
        let dt_secs = dt.as_secs_f32();
        self.runtime.frame_with_dt(width, height, dt_secs);
        if let Err(error) = self.present_dirty() {
            log_error("zelo-web present failed", &error);
        }
        if self.wants_more_frames() {
            self.schedule();
        }
    }

    fn present_dirty(&mut self) -> Result<(), String> {
        let dirty = self.runtime.last_dirty();
        if dirty.is_empty() {
            // Nothing repainted this frame: presenting again would only copy
            // the whole surface into JS for a no-op blit.
            return Ok(());
        }
        let scale = self.runtime.scale_factor().max(1.0);
        let surface = self.runtime.renderer().surface();
        // One cropped upload per coalesced region (the runtime coalesces
        // after every emit), so distant changes never upload the clean
        // span between them. Regions are disjoint, so no pixel uploads twice.
        for region in dirty.as_slice() {
            let Some(crop) = dirty_region(*region, scale) else {
                continue;
            };
            self.presenter.present(surface, Some(crop))?;
        }
        Ok(())
    }

    fn schedule(&mut self) {
        let Some(callback) = self.frame_callback.clone() else {
            return;
        };
        let function: &js_sys::Function = (*callback).as_ref().unchecked_ref();
        if let Err(error) = self.window.request_animation_frame(function) {
            log_error("zelo-web requestAnimationFrame failed", &js_err(error));
        }
    }
}

/// Live web handle: keeps the runtime, listeners, and frame loop alive.
pub struct WebHandle<A: App> {
    state: Rc<RefCell<WebState<A>>>,
    listeners: Vec<Closure<dyn FnMut(Event)>>,
    /// Kept alive so canvas CSS resizes keep firing (see `mount`).
    resize_observer: Option<web_sys::ResizeObserver>,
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
        f.debug_struct("WebHandle")
            .field("resize_observer", &self.resize_observer.is_some())
            .finish_non_exhaustive()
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
        "Insert" => Key::Insert,
        "ArrowLeft" => Key::ArrowLeft,
        "ArrowRight" => Key::ArrowRight,
        "ArrowUp" => Key::ArrowUp,
        "ArrowDown" => Key::ArrowDown,
        "Home" => Key::Home,
        "End" => Key::End,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        " " => Key::Space,
        _ => {
            // Function keys arrive as "F1".."F24".
            if let Some(number) = key
                .strip_prefix('F')
                .and_then(|rest| rest.parse::<u8>().ok())
                .filter(|number| (1..=24).contains(number))
            {
                return Some(Key::Function(number));
            }
            let mut chars = key.chars();
            let first = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            Key::Character(first)
        }
    })
}

/// Hard cap on canvas backing-store dimensions (hostile CSS/DPR guard).
const MAX_CANVAS_DIM: u32 = 16384;

/// Clamped physical canvas size for a CSS size at `dpr`, or `None` if the
/// result would be non-finite or exceed [`MAX_CANVAS_DIM`].
fn physical_dims(client_w: f32, client_h: f32, dpr: f32) -> Option<(u32, u32)> {
    let w = client_w * dpr;
    let h = client_h * dpr;
    if !w.is_finite() || !h.is_finite() || w > MAX_CANVAS_DIM as f32 || h > MAX_CANVAS_DIM as f32 {
        return None;
    }
    Some((w.max(1.0) as u32, h.max(1.0) as u32))
}

/// Re-sizes the canvas backing store and logical viewport to the element's
/// current CSS size at the window's DPR. Returns `true` when size applied.
fn apply_canvas_size<A: App>(state: &mut WebState<A>) -> bool {
    let canvas = state.presenter.canvas().clone();
    let dpr = state.window.device_pixel_ratio().max(1.0) as f32;
    let client_w = canvas.client_width().max(1) as f32;
    let client_h = canvas.client_height().max(1) as f32;
    let Some((w, h)) = physical_dims(client_w, client_h, dpr) else {
        return false;
    };
    canvas.set_width(w);
    canvas.set_height(h);
    state
        .runtime
        .set_viewport(Size::new(client_w, client_h), dpr);
    true
}

/// Mounts `app` onto the `#zelo-canvas` element with a bundled font.
///
/// The canvas is labelled for assistive technology (`role="img"` +
/// `aria-label`): a canvas has no DOM semantics of its own, so without this
/// a screen reader announces an unlabelled graphic. Interactive semantics
/// on web remain limited — the desktop AccessKit tree has no DOM mirror.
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
    let (phys_w, phys_h) = physical_dims(client_w, client_h, dpr)
        .ok_or_else(|| "canvas physical size out of range".to_owned())?;
    canvas.set_width(phys_w);
    canvas.set_height(phys_h);
    // Label the canvas for assistive tech and let Zelo own touch gestures
    // (without `touch-action: none` the browser hijacks drags for scroll).
    let _ = canvas.set_attribute("role", "img");
    let _ = canvas.set_attribute("aria-label", "Zelo application");
    let _ = canvas.style().set_property("touch-action", "none");

    let mut renderer = CpuRenderer::new(phys_w, phys_h);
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
    let listener_error: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let mut listen =
        |target: &web_sys::EventTarget, kind: &str, handler: Closure<dyn FnMut(Event)>| {
            if let Err(error) =
                target.add_event_listener_with_callback(kind, handler.as_ref().unchecked_ref())
            {
                let mut slot = listener_error.borrow_mut();
                if slot.is_none() {
                    *slot = Some(format!("{kind} listener: {}", js_err(error)));
                }
            }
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
                // Hover paints only through a frame; without this the
                // pointermove path stalls until some other event frames.
                if state.runtime.wants_frame() {
                    state.frame();
                }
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
                // Capture so drags leaving the canvas still deliver their
                // release instead of sticking mid-drag.
                let _ = canvas
                    .unchecked_ref::<web_sys::Element>()
                    .set_pointer_capture(event.pointer_id());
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
                let element = canvas.unchecked_ref::<web_sys::Element>();
                if element.has_pointer_capture(event.pointer_id()) {
                    let _ = element.release_pointer_capture(event.pointer_id());
                }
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
        // A cancelled touch/pen gesture (browser takeover) still ends the
        // press: route it through PointerUp so drags never stick.
        let cancelled = Rc::clone(&state);
        listen(
            canvas.unchecked_ref::<web_sys::EventTarget>(),
            "pointercancel",
            Closure::wrap(Box::new(move |event: Event| {
                let Ok(event) = event.dyn_into::<PointerEvent>() else {
                    return;
                };
                let mut state = cancelled.borrow_mut();
                let canvas = state.presenter.canvas().clone();
                let point = element_point(
                    &canvas,
                    f64::from(event.client_x()),
                    f64::from(event.client_y()),
                );
                state.runtime.handle_app_event(AppEvent::PointerUp {
                    button: pointer_button(event.button()),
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

    // Keyboard bridge on the window. While an IME composition runs, its
    // keydown echoes (often the literal "Process" key) must not synthesise
    // Text events — compositionupdate/end own the text.
    let composing = Rc::new(std::cell::Cell::new(false));
    {
        let down = Rc::clone(&state);
        let composing_down = Rc::clone(&composing);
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
                        && !composing_down.get()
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

    // IME composition bridge on the window.
    {
        let started = Rc::clone(&composing);
        listen(
            window.unchecked_ref::<web_sys::EventTarget>(),
            "compositionstart",
            Closure::wrap(Box::new(move |_event: Event| {
                started.set(true);
            }) as Box<dyn FnMut(Event)>),
        );
        let updated = Rc::clone(&state);
        listen(
            window.unchecked_ref::<web_sys::EventTarget>(),
            "compositionupdate",
            Closure::wrap(Box::new(move |event: Event| {
                let Ok(event) = event.dyn_into::<web_sys::CompositionEvent>() else {
                    return;
                };
                let data = event.data().unwrap_or_default();
                let mut state = updated.borrow_mut();
                state.runtime.handle_app_event(AppEvent::ImePreedit {
                    text: (!data.is_empty()).then(|| data.clone()),
                    cursor: None,
                });
                if state.runtime.wants_frame() {
                    state.frame();
                }
            }) as Box<dyn FnMut(Event)>),
        );
        let ended = Rc::clone(&state);
        let ended_flag = Rc::clone(&composing);
        listen(
            window.unchecked_ref::<web_sys::EventTarget>(),
            "compositionend",
            Closure::wrap(Box::new(move |event: Event| {
                ended_flag.set(false);
                let Ok(event) = event.dyn_into::<web_sys::CompositionEvent>() else {
                    return;
                };
                let data = event.data().unwrap_or_default();
                let mut state = ended.borrow_mut();
                // Clear the composition, then commit its final text once.
                state.runtime.handle_app_event(AppEvent::ImePreedit {
                    text: None,
                    cursor: None,
                });
                if !data.is_empty() {
                    state.runtime.handle_app_event(AppEvent::Text(data));
                }
                if state.runtime.wants_frame() {
                    state.frame();
                }
            }) as Box<dyn FnMut(Event)>),
        );
    }

    // Resize: window resize plus a ResizeObserver on the canvas (CSS-layout
    // resizes and browser zoom that never fire a window resize).
    {
        let resized = Rc::clone(&state);
        listen(
            window.unchecked_ref::<web_sys::EventTarget>(),
            "resize",
            Closure::wrap(Box::new(move |_event: Event| {
                let mut state = resized.borrow_mut();
                if apply_canvas_size(&mut state) {
                    state.frame();
                }
            }) as Box<dyn FnMut(Event)>),
        );
    }
    let mut resize_observer: Option<web_sys::ResizeObserver> = None;
    {
        let observed = Rc::clone(&state);
        let callback = Closure::wrap(Box::new(
            move |_entries: wasm_bindgen::JsValue, _ro: web_sys::ResizeObserver| {
                let mut state = observed.borrow_mut();
                if apply_canvas_size(&mut state) {
                    state.frame();
                }
            },
        )
            as Box<dyn FnMut(wasm_bindgen::JsValue, web_sys::ResizeObserver)>);
        match web_sys::ResizeObserver::new(callback.as_ref().unchecked_ref()) {
            Ok(observer) => {
                observer.observe(canvas.unchecked_ref::<web_sys::Element>());
                resize_observer = Some(observer);
            }
            Err(error) => {
                log_error("zelo-web ResizeObserver unavailable", &js_err(error));
            }
        }
        // The closure must outlive registration; it is leaked into the
        // observer by the browser callback table, and the observer itself
        // is kept alive on the returned handle.
        std::mem::forget(callback);
    }

    // OS reduced-motion preference: spring travel snaps when the user has
    // asked the platform to reduce motion.
    if let Ok(Some(preference)) = window.match_media("(prefers-reduced-motion: reduce)") {
        state
            .borrow_mut()
            .runtime
            .set_reduced_motion(preference.matches());
        let motion_state = Rc::clone(&state);
        let motion_query = preference.clone();
        listen(
            preference.unchecked_ref::<web_sys::EventTarget>(),
            "change",
            Closure::wrap(Box::new(move |_event: Event| {
                motion_state
                    .borrow_mut()
                    .runtime
                    .set_reduced_motion(motion_query.matches());
            }) as Box<dyn FnMut(Event)>),
        );
    }

    if let Some(error) = listener_error.borrow_mut().take() {
        return Err(error);
    }

    // First frame, then keep the loop alive only while the app wants frames.
    state.borrow_mut().frame();

    Ok(WebHandle {
        state,
        listeners,
        resize_observer,
    })
}

/// Browser entry point: mounts the component catalog on `#zelo-canvas`.
#[cfg(all(target_arch = "wasm32", feature = "catalog"))]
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

/// Physical-pixel dirty rect for a logical region at `scale` (floor origin,
/// ceil extent), clamped to non-negative origin and at least 1px extent.
fn dirty_region(bounds: Rect, scale: f32) -> Option<(i32, i32, u32, u32)> {
    let scale = scale.max(1.0);
    if bounds.is_empty() || !bounds.x.is_finite() || !bounds.y.is_finite() {
        return None;
    }
    let x = (bounds.x * scale).floor() as i32;
    let y = (bounds.y * scale).floor() as i32;
    let w = (bounds.width * scale).ceil() as u32;
    let h = (bounds.height * scale).ceil() as u32;
    Some((x.max(0), y.max(0), w.max(1), h.max(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirty_region_floors_origin_and_ceils_extent() {
        let region = dirty_region(Rect::new(10.3, 20.7, 30.2, 40.9), 2.0);
        assert_eq!(region, Some((20, 41, 61, 82)));
        assert_eq!(
            dirty_region(Rect::new(-5.0, -5.0, 10.0, 10.0), 1.0),
            Some((0, 0, 10, 10))
        );
        assert_eq!(dirty_region(Rect::ZERO, 1.0), None);
        assert_eq!(
            dirty_region(Rect::new(f32::NAN, 0.0, 10.0, 10.0), 1.0),
            None
        );
    }

    #[test]
    fn physical_dims_clamp_hostile_sizes() {
        assert_eq!(physical_dims(800.0, 600.0, 2.0), Some((1600, 1200)));
        assert_eq!(physical_dims(0.0, 0.0, 1.0), Some((1, 1)));
        assert_eq!(physical_dims(100_000.0, 10.0, 2.0), None);
        assert_eq!(physical_dims(f32::INFINITY, 10.0, 1.0), None);
        assert_eq!(physical_dims(10.0, f32::NAN, 1.0), None);
    }

    #[test]
    fn dom_key_and_button_mapping() {
        assert_eq!(map_key(" "), Some(Key::Space));
        assert_eq!(map_key("Escape"), Some(Key::Escape));
        assert_eq!(map_key("ArrowDown"), Some(Key::ArrowDown));
        assert_eq!(map_key("a"), Some(Key::Character('a')));
        assert_eq!(map_key("Z"), Some(Key::Character('Z')));
        assert_eq!(map_key("F1"), Some(Key::Function(1)));
        assert_eq!(map_key("F24"), Some(Key::Function(24)));
        assert_eq!(
            map_key("F25"),
            None,
            "out-of-range function keys are unmapped"
        );
        assert_eq!(map_key("PageDown"), Some(Key::PageDown));
        assert_eq!(map_key("PageUp"), Some(Key::PageUp));
        assert_eq!(map_key("Insert"), Some(Key::Insert));
        assert_eq!(map_key("aa"), None);
        assert_eq!(map_key(""), None);
        assert_eq!(pointer_button(0), PointerButton::Primary);
        assert_eq!(pointer_button(1), PointerButton::Middle);
        assert_eq!(pointer_button(2), PointerButton::Secondary);
        assert_eq!(pointer_button(99), PointerButton::Primary);
    }
}
