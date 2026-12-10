//! Web mount: builds the runtime on a canvas, bridges DOM input
//! (pointer/keyboard/IME/resize) into it, and drives the rAF loop.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{Event, HtmlCanvasElement, KeyboardEvent, PointerEvent, WheelEvent};
use web_time::Instant;
use zelo::app::{App, AppEvent, Runtime};
use zelo_core::{KeyChord, Size};
use zelo_cpu::CpuRenderer;

use crate::listeners::{MountListeners, element_point, map_key, pointer_button, target_belongs};
use crate::presenter::{CanvasPresenter, js_err, log_error};
use crate::state::{WebState, apply_canvas_size, physical_dims};
use crate::{CANVAS_ID, WebHandle};

fn document() -> Result<web_sys::Document, String> {
    web_sys::window()
        .ok_or_else(|| "no window".to_owned())?
        .document()
        .ok_or_else(|| "no document".to_owned())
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
    // Keyboard/IME listeners live on the canvas (T36a), so it must be
    // focusable; pointerdown focuses it below.
    let _ = canvas.set_attribute("tabindex", "0");
    let _ = canvas.style().set_property("touch-action", "none");

    let mut renderer = CpuRenderer::new(phys_w, phys_h);
    renderer.use_bundled_font();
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

    let mut listeners = MountListeners::new();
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
            listeners.register("listener", (*target).clone(), kind, handler);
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
                // Focus the canvas so keyboard/IME events target it (T36a).
                let _ = canvas.focus();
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

    // Keyboard bridge on the canvas (T36a): window-level listeners made
    // every mounted app receive every keystroke on the page. The canvas
    // takes focus on pointerdown (below). While an IME composition runs, its
    // keydown echoes (often the literal "Process" key) must not synthesise
    // Text events — compositionupdate/end own the text.
    let composing = Rc::new(std::cell::Cell::new(false));
    {
        let down = Rc::clone(&state);
        let composing_down = Rc::clone(&composing);
        let canvas_down = canvas.clone();
        listen(
            canvas.unchecked_ref::<web_sys::EventTarget>(),
            "keydown",
            Closure::wrap(Box::new(move |event: Event| {
                if !target_belongs(&event, &canvas_down) {
                    return;
                }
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
        let canvas_up = canvas.clone();
        listen(
            canvas.unchecked_ref::<web_sys::EventTarget>(),
            "keyup",
            Closure::wrap(Box::new(move |event: Event| {
                if !target_belongs(&event, &canvas_up) {
                    return;
                }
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

    // IME composition bridge on the canvas (T36a, focused element).
    {
        let started = Rc::clone(&composing);
        let canvas_start = canvas.clone();
        listen(
            canvas.unchecked_ref::<web_sys::EventTarget>(),
            "compositionstart",
            Closure::wrap(Box::new(move |event: Event| {
                if target_belongs(&event, &canvas_start) {
                    started.set(true);
                }
            }) as Box<dyn FnMut(Event)>),
        );
        let updated = Rc::clone(&state);
        let canvas_updated = canvas.clone();
        listen(
            canvas.unchecked_ref::<web_sys::EventTarget>(),
            "compositionupdate",
            Closure::wrap(Box::new(move |event: Event| {
                if !target_belongs(&event, &canvas_updated) {
                    return;
                }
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
        let canvas_ended = canvas.clone();
        listen(
            canvas.unchecked_ref::<web_sys::EventTarget>(),
            "compositionend",
            Closure::wrap(Box::new(move |event: Event| {
                if !target_belongs(&event, &canvas_ended) {
                    return;
                }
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
    let mut resize_callback: Option<
        Closure<dyn FnMut(wasm_bindgen::JsValue, web_sys::ResizeObserver)>,
    > = None;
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
                // Owned by the handle now (T36c): Drop disconnects the
                // observer and drops this closure — no leaked callback.
                resize_callback = Some(callback);
            }
            Err(error) => {
                log_error("zelo-web ResizeObserver unavailable", &js_err(error));
            }
        }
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
        _state: state,
        _listeners: listeners,
        resize_observer,
        _resize_callback: resize_callback,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::dirty_region;
    use zelo_core::Rect;
    use zelo_core::{Key, PointerButton};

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
