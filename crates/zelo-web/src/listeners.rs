//! Mount listener bookkeeping (T36): every DOM listener a mount
//! registers is recorded with its target so `unmount`/drop can remove
//! it. The registry core is target-kind bookkeeping that compiles and
//! tests natively; the wasm entry list lives alongside it.

use wasm_bindgen::JsCast;

/// One registered listener (target label + event kind).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListenerRecord {
    pub target: String,
    pub kind: String,
}

/// Records registered listeners; `remove_all` empties the registry and
/// reports how many records were dropped (the wasm side removes each
/// real DOM listener as its record clears).
#[derive(Debug, Default)]
pub(crate) struct ListenerRegistry {
    records: Vec<ListenerRecord>,
}

impl ListenerRegistry {
    pub(crate) fn register(&mut self, target: &str, kind: &str) {
        self.records.push(ListenerRecord {
            target: target.to_owned(),
            kind: kind.to_owned(),
        });
    }

    /// Drops every record, returning the count removed.
    pub(crate) fn remove_all(&mut self) -> usize {
        let count = self.records.len();
        self.records.clear();
        count
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.records.len()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn records(&self) -> &[ListenerRecord] {
        &self.records
    }
}

/// Whether a DOM event target belongs to this mount: the canvas itself
/// or a descendant of it (T36a). Pure so the decision is testable
/// without a browser; the wasm side feeds it real `contains()` results.
#[must_use]
pub(crate) const fn event_target_belongs(is_canvas: bool, is_descendant: bool) -> bool {
    is_canvas || is_descendant
}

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

/// Whether `event`'s target is the canvas or inside it (T36a guard;
/// listeners attach to the canvas, so this also rejects synthetic
/// events re-dispatched from unrelated page elements).
pub(crate) fn target_belongs(event: &Event, canvas: &HtmlCanvasElement) -> bool {
    let Some(target) = event.target() else {
        return false;
    };
    let is_canvas = target.clone().dyn_into::<HtmlCanvasElement>().is_ok();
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

/// Registers the pointer/wheel bridge on `canvas` (extracted verbatim from
/// `mount` to keep that file under the per-file LOC ratchet; behaviour is
/// unchanged by the move).
pub(crate) fn register_pointer_bridge<A: App>(
    state: &Rc<RefCell<WebState<A>>>,
    canvas: &HtmlCanvasElement,
    listen: &mut impl FnMut(&web_sys::EventTarget, &str, Closure<dyn FnMut(Event)>),
) {
    let moved = Rc::clone(state);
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
    // A cancelled touch/pen gesture (browser takeover) still ends the
    // press: route it through PointerUp so drags never stick.
    let cancelled = Rc::clone(state);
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
mod tests {
    use super::*;
    use zelo_core::PhaseError;

    #[test]
    fn key_chord_carries_every_modifier_flag() {
        let chord = key_chord(Key::Character('s'), true, false, true, false);
        assert_eq!(chord.key, Key::Character('s'));
        assert_eq!(
            chord.modifiers,
            Modifiers {
                shift: true,
                ctrl: true,
                alt: false,
                meta: false,
            }
        );
        assert_eq!(
            key_chord(Key::Escape, false, false, false, false).modifiers,
            Modifiers::NONE
        );
        assert!(
            key_chord(Key::Character('k'), false, true, false, true)
                .modifiers
                .meta
        );
    }

    #[test]
    fn registry_tracks_and_clears_every_record() {
        let mut registry = ListenerRegistry::default();
        assert!(registry.is_empty());
        registry.register("canvas", "pointerdown");
        registry.register("canvas", "keydown");
        registry.register("window", "resize");
        assert_eq!(registry.len(), 3);
        assert_eq!(registry.records()[1].kind, "keydown");
        assert_eq!(registry.remove_all(), 3);
        assert!(registry.is_empty());
        assert_eq!(registry.remove_all(), 0, "second remove is a no-op");
    }

    #[test]
    fn context_menu_targets_the_keyed_control_under_the_pointer() -> Result<(), PhaseError> {
        use zelo_core::{
            FlexDirection, FramePhase, LayoutStyle, Node, NodeKey, SemanticRole, Size,
            compute_layout,
        };
        let mut arena = Arena::new();
        let root = arena.insert(Node {
            layout: LayoutStyle {
                direction: FlexDirection::Row,
                width: Some(300.0),
                height: Some(40.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        let button = arena.insert(Node {
            role: SemanticRole::Button,
            focusable: true,
            key: Some(NodeKey::of("target")),
            label: Some("Right-click this target".to_owned()),
            layout: LayoutStyle {
                width: Some(100.0),
                height: Some(40.0),
                flex_shrink: 0.0,
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        arena.append_child(root, button)?;
        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(300.0, 40.0))?;
        arena.transition_phase(FramePhase::PaintReadOnly)?;

        let over_button = Point::new(50.0, 20.0);
        assert_eq!(
            context_menu_event(&arena, over_button),
            Some(AppEvent::ContextMenu {
                position: over_button,
                key: NodeKey::of("target"),
                node: button,
            }),
            "a right-click on a keyed control raises its ContextMenu"
        );
        assert_eq!(
            context_menu_event(&arena, Point::new(250.0, 20.0)),
            None,
            "empty space inside the root raises nothing"
        );
        assert_eq!(
            context_menu_event(&arena, Point::new(500.0, 20.0)),
            None,
            "outside the root raises nothing"
        );
        Ok(())
    }

    #[test]
    fn wheel_deltas_match_native_line_and_pixel_semantics() {
        // Pixel mode passes CSS pixels through (already logical px).
        assert_eq!(wheel_delta(120.0, 0, 600.0), 120.0);
        assert_eq!(wheel_delta(-120.0, 0, 600.0), -120.0);
        // Line mode uses the native fixed 24px line (not 16).
        assert_eq!(wheel_delta(3.0, 1, 600.0), 72.0);
        assert_eq!(wheel_delta(-1.0, 1, 600.0), -24.0);
        // Page mode is one viewport extent per page.
        assert_eq!(wheel_delta(1.0, 2, 600.0), 600.0);
        assert_eq!(wheel_delta(-0.5, 2, 600.0), -300.0);
        // Unknown modes fall back to pixels.
        assert_eq!(wheel_delta(10.0, 99, 600.0), 10.0);
    }

    #[test]
    fn cursor_shapes_map_to_css_values() {
        use zelo::prelude::CursorIcon;
        assert_eq!(cursor_css(CursorIcon::Default), "auto");
        assert_eq!(cursor_css(CursorIcon::Pointer), "pointer");
        assert_eq!(cursor_css(CursorIcon::Text), "text");
        assert_eq!(cursor_css(CursorIcon::ResizeHorizontal), "ew-resize");
        assert_eq!(cursor_css(CursorIcon::ResizeVertical), "ns-resize");
    }

    #[test]
    fn event_target_membership_rules() {
        assert!(event_target_belongs(true, false), "the canvas itself");
        assert!(event_target_belongs(false, true), "a descendant");
        assert!(event_target_belongs(true, true));
        assert!(
            !event_target_belongs(false, false),
            "unrelated page elements never receive mount events"
        );
    }
}
