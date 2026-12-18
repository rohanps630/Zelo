//! Mount listener bookkeeping (T36): every DOM listener a mount
//! registers is recorded with its target so `unmount`/drop can remove
//! it. The registry core is target-kind bookkeeping that compiles and
//! tests natively; the wasm entry list lives alongside it.

mod owner;
mod registry;

pub(crate) use owner::PointerOwnership;
pub(crate) use registry::{ListenerRegistry, event_target_belongs};

use wasm_bindgen::JsCast;

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use web_sys::{Event, HtmlCanvasElement, PointerEvent, WheelEvent};
use zelo::app::{App, AppEvent};
use zelo_core::{Arena, Key, KeyChord, Modifiers, Point, PointerButton};

use crate::state::WebState;

pub(crate) fn element_point(canvas: &HtmlCanvasElement, client_x: f64, client_y: f64) -> Point {
    let rect = canvas.get_bounding_client_rect();
    Point::new(
        (client_x - rect.left()) as f32,
        (client_y - rect.top()) as f32,
    )
}

/// CSS `cursor` value for a runtime cursor shape (Phase 8/G2).
#[must_use]
pub(crate) fn cursor_css(cursor: zelo::prelude::CursorIcon) -> &'static str {
    use zelo::prelude::CursorIcon;
    match cursor {
        CursorIcon::Default => "auto",
        CursorIcon::Pointer => "pointer",
        CursorIcon::Text => "text",
        CursorIcon::ResizeHorizontal => "ew-resize",
        CursorIcon::ResizeVertical => "ns-resize",
        CursorIcon::NotAllowed => "not-allowed",
        CursorIcon::Grab => "grab",
        CursorIcon::Grabbing => "grabbing",
        CursorIcon::Move => "move",
    }
}

pub(crate) fn pointer_button(button: i16) -> PointerButton {
    match button {
        2 => PointerButton::Secondary,
        1 => PointerButton::Middle,
        _ => PointerButton::Primary,
    }
}

/// Logical pixels per wheel line/notch on web, matching the native
/// adapter's fixed 24px line (`MouseScrollDelta::LineDelta` in
/// `zelo-platform`'s winit bridge; see `docs/LIMITATIONS.md`).
pub(crate) const WHEEL_LINE_PX: f64 = 24.0;

/// Converts one DOM wheel-delta axis to logical pixels. Browsers report
/// deltaY positive on scroll-down, which is already the runtime's sign
/// convention (native negates winit's opposite-sign deltas before
/// dispatching the same `AppEvent::Scroll`). `delta_mode` is the DOM
/// `deltaMode`: 0 = pixels (CSS px are logical px here), 1 = lines,
/// 2 = pages (one viewport extent, supplied as `page_extent`); unknown
/// modes fall back to pixels.
#[must_use]
pub(crate) fn wheel_delta(delta: f64, delta_mode: u32, page_extent: f32) -> f32 {
    let factor = match delta_mode {
        1 => WHEEL_LINE_PX,
        2 => f64::from(page_extent.max(0.0)),
        _ => 1.0,
    };
    (delta * factor) as f32
}

/// The [`AppEvent::ContextMenu`] for a secondary press at `point`: the
/// nearest keyed interactive target under the pointer, mirroring the
/// native adapter's `hit_interactive_key` resolution. Empty space and
/// disabled or unkeyed controls raise nothing, exactly as on native.
#[must_use]
pub(crate) fn context_menu_event(arena: &Arena, point: Point) -> Option<AppEvent> {
    zelo_core::hit_interactive_key(arena, point).map(|(key, node)| AppEvent::ContextMenu {
        position: point,
        key,
        node,
    })
}

pub(crate) fn map_key(key: &str) -> Option<Key> {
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
            // ASCII letters normalize to lowercase, matching the native
            // adapter: Shift+'s' arrives as "S" and must equal
            // Character('s') + SHIFT for chords to match. Non-ASCII
            // characters keep their case. Text input is unaffected —
            // the keydown handler sends the original key as `Text`.
            Key::Character(first.to_ascii_lowercase())
        }
    })
}

/// Builds a key chord from the DOM modifier flags of a keyboard
/// event. Shared by the keydown and keyup bridges so a release
/// reports the same modifier set as its press (keyup previously
/// dropped modifiers entirely). Pure so both paths are host-tested.
#[must_use]
pub(crate) const fn key_chord(
    key: Key,
    ctrl: bool,
    meta: bool,
    shift: bool,
    alt: bool,
) -> KeyChord {
    KeyChord {
        key,
        modifiers: Modifiers {
            shift,
            ctrl,
            alt,
            meta,
        },
    }
}

/// Maps a DOM keydown edge to the runtime event. Browsers mark held-key
/// repeats explicitly; preserving that distinction prevents repeat presses
/// from activating controls a second time.
#[must_use]
pub(crate) const fn keydown_event(key: KeyChord, repeat: bool) -> AppEvent {
    if repeat {
        AppEvent::KeyRepeat { key }
    } else {
        AppEvent::KeyDown { key }
    }
}

/// Whether a browser `keydown` key value commits as typed text (A07).
///
/// Mirrors native `should_commit_text`: a single printable character commits
/// unless a plain shortcut chord is held (Meta, or Ctrl without Alt).
/// Option-composed (Alt) and AltGr (Ctrl+Alt) characters commit; control
/// characters and active IME composition never commit here.
#[must_use]
pub(crate) fn browser_commits_text(
    key: &str,
    ctrl: bool,
    meta: bool,
    alt: bool,
    composing: bool,
) -> bool {
    if composing || meta || (ctrl && !alt) {
        return false;
    }
    if key.is_empty() || key.chars().any(char::is_control) {
        return false;
    }
    key.chars().nth(1).is_none()
}

/// Whether `event`'s target is the canvas or inside it (T36a guard;
/// listeners attach to the canvas, so this also rejects synthetic
/// events re-dispatched from unrelated page elements).
pub(crate) fn target_belongs(event: &Event, canvas: &HtmlCanvasElement) -> bool {
    let Some(target) = event.target() else {
        return false;
    };
    // Exact JS object identity: any other canvas must be rejected, not
    // just any object that can be cast to `HtmlCanvasElement`.
    let is_canvas = js_sys::Object::is(target.as_ref(), canvas.as_ref());
    let is_descendant = target
        .dyn_into::<web_sys::Node>()
        .ok()
        .is_some_and(|node| canvas.contains(Some(&node)));
    event_target_belongs(is_canvas, is_descendant)
}

/// Wasm listener entries owned by a mount: removing them detaches the
/// handlers from the DOM (T36b). Kept in mount order; `remove_all`
/// walks in reverse so nested teardown unwinds cleanly.
/// One owned DOM listener: (target, event kind, handler closure).
type MountEntry = (
    web_sys::EventTarget,
    String,
    wasm_bindgen::closure::Closure<dyn FnMut(web_sys::Event)>,
);

pub(crate) struct MountListeners {
    registry: ListenerRegistry,
    entries: Vec<MountEntry>,
}

impl MountListeners {
    pub(crate) fn new() -> Self {
        Self {
            registry: ListenerRegistry::default(),
            entries: Vec::new(),
        }
    }

    pub(crate) fn register(
        &mut self,
        target_label: &str,
        target: web_sys::EventTarget,
        kind: &str,
        handler: wasm_bindgen::closure::Closure<dyn FnMut(web_sys::Event)>,
    ) {
        self.registry.register(target_label, kind);
        self.entries.push((target, kind.to_owned(), handler));
    }

    /// Removes every registered DOM listener; returns the count.
    pub(crate) fn remove_all(&mut self) -> usize {
        for (target, kind, handler) in self.entries.drain(..).rev() {
            let _ =
                target.remove_event_listener_with_callback(&kind, handler.as_ref().unchecked_ref());
        }
        self.registry.remove_all()
    }
}

impl Drop for MountListeners {
    fn drop(&mut self) {
        // Dropping the handle unmounts (T36b): no listener outlives it.
        let _ = self.remove_all();
    }
}

/// Cancels the active web pointer gesture on focus loss (V06): clears
/// ownership, releases capture, and routes PointerCancel into the runtime.
pub(crate) fn cancel_active_pointer<A: App>(state: &mut WebState<A>, point: Point) {
    let Some(owner) = state.pointer_owner.focus_lost() else {
        return;
    };
    let canvas = state.presenter.canvas().clone();
    let element = canvas.unchecked_ref::<web_sys::Element>();
    if element.has_pointer_capture(owner) {
        let _ = element.release_pointer_capture(owner);
    }
    state
        .runtime
        .handle_app_event(AppEvent::PointerCancel { position: point });
    state.sync_cursor();
}

/// Registers the pointer/wheel bridge on `canvas` (extracted verbatim from
/// `mount` to keep that file under the per-file LOC ratchet; behaviour is
/// unchanged by the move).
pub(crate) fn register_pointer_bridge<A: App>(
    state: &Rc<RefCell<WebState<A>>>,
    canvas: &HtmlCanvasElement,
    listen: &mut impl FnMut(&web_sys::EventTarget, &str, Closure<dyn FnMut(Event)>),
) {
    // V06: unexpected capture loss releases ownership and cancels the drag.
    let lost = Rc::clone(state);
    listen(
        canvas.unchecked_ref::<web_sys::EventTarget>(),
        "lostpointercapture",
        Closure::wrap(Box::new(move |event: Event| {
            let Ok(event) = event.dyn_into::<PointerEvent>() else {
                return;
            };
            let mut state = lost.borrow_mut();
            if !state.pointer_owner.capture_lost(event.pointer_id()) {
                return;
            }
            let canvas = state.presenter.canvas().clone();
            let point = element_point(
                &canvas,
                f64::from(event.client_x()),
                f64::from(event.client_y()),
            );
            state
                .runtime
                .handle_app_event(AppEvent::PointerCancel { position: point });
            state.frame_if_wanted();
        }) as Box<dyn FnMut(Event)>),
    );
    let moved = Rc::clone(state);
    listen(
        canvas.unchecked_ref::<web_sys::EventTarget>(),
        "pointermove",
        Closure::wrap(Box::new(move |event: Event| {
            let Ok(event) = event.dyn_into::<PointerEvent>() else {
                return;
            };
            let mut state = moved.borrow_mut();
            // F13: only the owning pointer (or no active gesture) moves.
            if !state.pointer_owner.moved(event.pointer_id()) {
                return;
            }
            let canvas = state.presenter.canvas().clone();
            let point = element_point(
                &canvas,
                f64::from(event.client_x()),
                f64::from(event.client_y()),
            );
            state
                .runtime
                .handle_app_event(AppEvent::PointerMoved(point));
            state.sync_cursor();
            // Hover paints only through a frame; without this the
            // pointermove path stalls until some other event frames.
            state.frame_if_wanted();
        }) as Box<dyn FnMut(Event)>),
    );
    let down = Rc::clone(state);
    let canvas_down = canvas.clone();
    listen(
        canvas.unchecked_ref::<web_sys::EventTarget>(),
        "pointerdown",
        Closure::wrap(Box::new(move |event: Event| {
            let Ok(event) = event.dyn_into::<PointerEvent>() else {
                return;
            };
            event.prevent_default();
            // F13: a secondary pointer cannot overwrite the active owner.
            if !down.borrow_mut().pointer_owner.down(event.pointer_id()) {
                return;
            }
            // Focus the canvas so keyboard/IME events target it (T36a).
            // Before borrowing the shared state: `focus()` may dispatch
            // the canvas focus event synchronously, and that handler
            // borrows the same state.
            let _ = canvas_down.focus();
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
            state.frame_if_wanted();
        }) as Box<dyn FnMut(Event)>),
    );
    let up = Rc::clone(state);
    listen(
        canvas.unchecked_ref::<web_sys::EventTarget>(),
        "pointerup",
        Closure::wrap(Box::new(move |event: Event| {
            let Ok(event) = event.dyn_into::<PointerEvent>() else {
                return;
            };
            let mut state = up.borrow_mut();
            // F13: a non-owner release never ends the primary gesture.
            if !state.pointer_owner.release(event.pointer_id()) {
                return;
            }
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
            state.frame_if_wanted();
        }) as Box<dyn FnMut(Event)>),
    );
    // A cancelled touch/pen gesture (browser takeover) releases the press
    // without activating the control under the pointer (P0-02): route it
    // as `PointerCancel`, never as a `PointerUp` release.
    let cancelled = Rc::clone(state);
    listen(
        canvas.unchecked_ref::<web_sys::EventTarget>(),
        "pointercancel",
        Closure::wrap(Box::new(move |event: Event| {
            let Ok(event) = event.dyn_into::<PointerEvent>() else {
                return;
            };
            let mut state = cancelled.borrow_mut();
            // F13: a secondary pointer's cancellation is ignored.
            if !state.pointer_owner.cancel(event.pointer_id()) {
                return;
            }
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
            state
                .runtime
                .handle_app_event(AppEvent::PointerCancel { position: point });
            state.frame_if_wanted();
        }) as Box<dyn FnMut(Event)>),
    );
    // Leaving the canvas element clears hover/press through the
    // runtime's PointerLeft path (the native CursorLeft edge). While a
    // pointer capture is held the browser suppresses boundary events,
    // so a drag outside still ends on its pointerup instead.
    let left = Rc::clone(state);
    listen(
        canvas.unchecked_ref::<web_sys::EventTarget>(),
        "pointerleave",
        Closure::wrap(Box::new(move |_event: Event| {
            let mut state = left.borrow_mut();
            // F13: boundary leave never clears an active captured drag.
            if state.pointer_owner.active().is_some() {
                return;
            }
            state.runtime.handle_app_event(AppEvent::PointerLeft);
            state.sync_cursor();
            state.frame_if_wanted();
        }) as Box<dyn FnMut(Event)>),
    );
    let context = Rc::clone(state);
    listen(
        canvas.unchecked_ref::<web_sys::EventTarget>(),
        "contextmenu",
        Closure::wrap(Box::new(move |event: Event| {
            event.prevent_default();
            // `contextmenu` arrives as a MouseEvent (PointerEvent is a
            // subclass, so pointer-sourced events match this cast too).
            let Ok(event) = event.dyn_into::<web_sys::MouseEvent>() else {
                return;
            };
            let mut state = context.borrow_mut();
            let canvas = state.presenter.canvas().clone();
            let point = element_point(
                &canvas,
                f64::from(event.client_x()),
                f64::from(event.client_y()),
            );
            if let Some(event) = context_menu_event(state.runtime.arena(), point) {
                state.runtime.handle_app_event(event);
            }
            state.frame_if_wanted();
        }) as Box<dyn FnMut(Event)>),
    );
    let wheel = Rc::clone(state);
    listen(
        canvas.unchecked_ref::<web_sys::EventTarget>(),
        "wheel",
        Closure::wrap(Box::new(move |event: Event| {
            let Ok(event) = event.dyn_into::<WheelEvent>() else {
                return;
            };
            event.prevent_default();
            let mut state = wheel.borrow_mut();
            let viewport = state.runtime.viewport();
            state.runtime.handle_app_event(AppEvent::Scroll {
                delta_x: wheel_delta(event.delta_x(), event.delta_mode(), viewport.width),
                delta_y: wheel_delta(event.delta_y(), event.delta_mode(), viewport.height),
            });
            state.frame_if_wanted();
        }) as Box<dyn FnMut(Event)>),
    );
}

#[cfg(test)]
#[path = "listeners/keyboard_repeat_tests.rs"]
mod keyboard_repeat_tests;
#[cfg(test)]
#[path = "listeners/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "listeners/text_input_tests.rs"]
mod text_input_tests;
