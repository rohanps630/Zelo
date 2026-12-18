//! Web mount: builds the runtime on a canvas, bridges DOM input
//! (pointer/keyboard/IME/resize) into it, and drives the rAF loop.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{Event, HtmlCanvasElement, KeyboardEvent};
use web_time::Instant;
use zelo::app::{App, AppEvent, Runtime};
use zelo_core::Size;
use zelo_cpu::CpuRenderer;

use crate::listeners::{
    MountListeners, browser_commits_text, key_chord, keydown_event, map_key,
    register_pointer_bridge, target_belongs,
};
use crate::presenter::{CanvasPresenter, js_err, log_error};
use crate::state::{
    FocusTracker, WebState, apply_canvas_size, physical_dims, register_focus_bridge,
    register_mirror_bridge,
};
use crate::{CANVAS_ID, WebHandle};

fn document() -> Result<web_sys::Document, String> {
    web_sys::window()
        .ok_or_else(|| "no window".to_owned())?
        .document()
        .ok_or_else(|| "no document".to_owned())
}

/// One `change` listener for a media query (Phase 8 dedupe for the gz
/// budget): `theme` follows the colour scheme into the runtime,
/// otherwise the match drives reduced motion.
fn media_change<A: App>(
    state: Rc<RefCell<WebState<A>>>,
    query: web_sys::MediaQueryList,
    theme: bool,
) -> Closure<dyn FnMut(Event)> {
    Closure::wrap(Box::new(move |_event: Event| {
        let mut state = state.borrow_mut();
        if theme {
            state
                .runtime
                .handle_app_event(AppEvent::ThemeChanged(query.matches()));
            state.frame_if_wanted();
        } else {
            state.runtime.set_reduced_motion(query.matches());
        }
    }) as Box<dyn FnMut(Event)>)
}

/// Mounts `app` onto the `#zelo-canvas` element with a bundled font.
///
/// The canvas keeps a generic `aria-label` and stays the keyboard/IME
/// focus host (it is deliberately not `aria-hidden`: a focusable
/// `aria-hidden` element is an ARIA violation, and the brief allows an
/// equivalent non-conflicting label). Operable semantics live in the
/// hidden `#zelo-a11y` mirror tree next to it (see `access.rs`).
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
    // No `role="img"`: the mirror tree (mounted below) is the operable
    // tree; the canvas is only the keyboard/IME focus host.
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
        timeout_callback: None,
        pending_raf: None,
        pending_timeout: None,
        wakes_cancelled: false,
        focus: FocusTracker::new(),
        access_mirror: None,
        font_tracker: crate::font_loader::FallbackTracker::default(),
        self_state: None,
        last_cursor: None,
        last_theme: None,
        upload: crate::state::CanvasUpload::default(),
        present_retry: crate::state::PresentRetry::default(),
        pointer_owner: crate::listeners::PointerOwnership::default(),
    }));
    // Self-handle for async font-fetch completions (P2).
    state.borrow_mut().self_state = Some(Rc::clone(&state));
    // Hidden semantic mirror (Phase 4b): synced after every frame
    // from the post-frame arena; removed when the handle drops
    // (the state's `AccessMirror` drop removes the container).
    if let Some(mirror) = crate::access::AccessMirror::mount(&doc, &canvas) {
        state.borrow_mut().access_mirror = Some(mirror);
    }

    // Frame loop callbacks (kept alive inside the shared state). Both
    // capture a `Weak` — an `Rc` clone here would cycle
    // state -> closure -> state and leak the runtime after unmount.
    // A failed upgrade (state already dropped) is a no-op, and each
    // callback clears its own pending handle before framing.
    let frame_weak = Rc::downgrade(&state);
    let frame_callback = Closure::wrap(Box::new(move || {
        if let Some(state) = frame_weak.upgrade() {
            state.borrow_mut().frame_from_raf();
        }
    }) as Box<dyn FnMut()>);
    state.borrow_mut().frame_callback = Some(Rc::new(frame_callback));
    let timeout_weak = Rc::downgrade(&state);
    let timeout_callback = Closure::wrap(Box::new(move || {
        if let Some(state) = timeout_weak.upgrade() {
            state.borrow_mut().frame_from_timeout();
        }
    }) as Box<dyn FnMut()>);
    state.borrow_mut().timeout_callback = Some(Rc::new(timeout_callback));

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

    // Mirror bridge (click/focusin delegation on `#zelo-a11y`).
    let mirror_container = state
        .borrow()
        .access_mirror
        .as_ref()
        .map(|mirror| mirror.container());
    if let Some(container) = mirror_container {
        register_mirror_bridge(&state, &container, &canvas, &mut listen);
    }

    // Pointer bridge (registration lives in `listeners` so this file
    // stays under the per-file LOC ratchet).
    register_pointer_bridge(&state, &canvas, &mut listen);
    // Canvas focus/blur edges plus the window backstop: losing focus
    // clears hover/press (and ends catalog drags) through the runtime.
    register_focus_bridge(&state, &canvas, &window, &mut listen);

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
                    let chord = key_chord(
                        key,
                        event.ctrl_key(),
                        event.meta_key(),
                        event.shift_key(),
                        event.alt_key(),
                    );
                    state
                        .runtime
                        .handle_app_event(keydown_event(chord, event.repeat()));
                    if browser_commits_text(
                        &key_name,
                        event.ctrl_key(),
                        event.meta_key(),
                        event.alt_key(),
                        composing_down.get(),
                    ) {
                        state.runtime.handle_app_event(AppEvent::Text(key_name));
                    }
                }
                state.frame_if_wanted();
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
                    // Same modifier flags as keydown: release chords
                    // must match their press chords.
                    let chord = key_chord(
                        key,
                        event.ctrl_key(),
                        event.meta_key(),
                        event.shift_key(),
                        event.alt_key(),
                    );
                    state
                        .runtime
                        .handle_app_event(AppEvent::KeyUp { key: chord });
                }
                state.frame_if_wanted();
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
                state.frame_if_wanted();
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
                state.frame_if_wanted();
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
        listen(
            preference.unchecked_ref::<web_sys::EventTarget>(),
            "change",
            media_change(Rc::clone(&state), preference.clone(), false),
        );
    }

    // OS colour scheme (Phase 8): seed ThemeChanged before the first
    // frame and follow live changes, mirroring the native runner. Apps
    // that pin their own theme ignore it (catalog J6 contract).
    if let Ok(Some(preference)) = window.match_media("(prefers-color-scheme: dark)") {
        state
            .borrow_mut()
            .runtime
            .handle_app_event(AppEvent::ThemeChanged(preference.matches()));
        listen(
            preference.unchecked_ref::<web_sys::EventTarget>(),
            "change",
            media_change(Rc::clone(&state), preference.clone(), true),
        );
    }

    if let Some(error) = listener_error.borrow_mut().take() {
        // No `WebHandle` will be returned, so its Drop cannot do teardown.
        // Break the state's self-cycle (which also drops the semantic
        // mirror) and disconnect the observer here; listeners clean up via
        // `MountListeners::drop` as the stack unwinds.
        if let Ok(mut state) = state.try_borrow_mut() {
            state.cancel_pending_wakes();
        }
        if let Some(observer) = resize_observer.take() {
            observer.disconnect();
        }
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
    use crate::listeners::pointer_button;
    use crate::state::dirty_region;
    use zelo_core::Rect;
    use zelo_core::{Key, PointerButton};

    #[test]
    fn dirty_region_floors_origin_and_ceils_extent() {
        let region = dirty_region(Rect::new(10.3, 20.7, 30.2, 40.9), 2.0);
        // P1-07: the far edge is ceil(right * dpr), not origin + ceil(width
        // * dpr) — the latter dropped the last physical row (82 → 83).
        assert_eq!(region, Some((20, 41, 61, 83)));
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
        assert_eq!(
            map_key("Z"),
            Some(Key::Character('z')),
            "ASCII chords lowercase like native (text keeps the original key)"
        );
        assert_eq!(
            map_key("É"),
            Some(Key::Character('É')),
            "non-ASCII characters keep their case"
        );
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
