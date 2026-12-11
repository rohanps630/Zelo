//! Shared web state: the runtime + presenter pair, frame scheduling,
//! canvas sizing, and DOM focus tracking.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Event, HtmlCanvasElement};
use web_time::Instant;
use zelo::app::{App, AppEvent, Runtime};
use zelo_core::{Arena, Key, KeyChord, NodeId, Rect, SemanticRole, Size};

use crate::presenter::{CanvasPresenter, js_err, log_error};

/// Hard cap on canvas backing-store dimensions (hostile CSS/DPR guard).
pub(super) const MAX_CANVAS_DIM: u32 = 16384;

/// Clamped physical canvas size for a CSS size at `dpr`, or `None` if the
/// result would be non-finite or exceed [`MAX_CANVAS_DIM`].
pub(super) fn physical_dims(client_w: f32, client_h: f32, dpr: f32) -> Option<(u32, u32)> {
    let w = client_w * dpr;
    let h = client_h * dpr;
    if !w.is_finite() || !h.is_finite() || w > MAX_CANVAS_DIM as f32 || h > MAX_CANVAS_DIM as f32 {
        return None;
    }
    Some((w.max(1.0) as u32, h.max(1.0) as u32))
}

pub(crate) struct WebState<A: App> {
    pub(super) runtime: Runtime<A>,
    pub(super) presenter: CanvasPresenter,
    pub(super) window: web_sys::Window,
    pub(super) last_tick: Instant,
    pub(super) frame_callback: Option<Rc<Closure<dyn FnMut()>>>,
    pub(super) focus: FocusTracker,
    /// Hidden semantic mirror (Phase 4b); `None` when the document
    /// refused it, in which case the canvas label is all AT gets.
    pub(super) access_mirror: Option<crate::access::AccessMirror>,
}

/// Tracks the canvas element's focus and the window's focus as two
/// independent DOM facts. The runtime hears `FocusChanged` only when
/// their conjunction changes, so the window handlers work as an
/// idempotent backstop for the canvas handlers: a window blur/focus
/// cycle while the canvas is unfocused reports nothing (no spurious
/// re-activation), and duplicate edges from both sources collapse to
/// one event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct FocusTracker {
    canvas_focused: bool,
    window_focused: bool,
}

impl FocusTracker {
    /// At mount the canvas is unfocused. The window counts as focused:
    /// its initial `focus` event may already have fired before the
    /// listener attached (and will not fire again), while a
    /// background-tab load still behaves — the first real window
    /// `focus` changes nothing (canvas unfocused), and a later canvas
    /// focus reports `true` as usual.
    pub(super) fn new() -> Self {
        Self {
            canvas_focused: false,
            window_focused: true,
        }
    }

    /// Whether the runtime currently believes the app is focused.
    #[must_use]
    pub(super) fn reported(&self) -> bool {
        self.canvas_focused && self.window_focused
    }

    /// Folds a canvas `focus`/`blur` edge in; returns the payload to
    /// dispatch when the reported state actually changed.
    pub(super) fn canvas_focus(&mut self, focused: bool) -> Option<bool> {
        let before = self.reported();
        self.canvas_focused = focused;
        settle(before, self.reported())
    }

    /// Folds a window `focus`/`blur` edge in (see [`Self::canvas_focus`]).
    pub(super) fn window_focus(&mut self, focused: bool) -> Option<bool> {
        let before = self.reported();
        self.window_focused = focused;
        settle(before, self.reported())
    }
}

impl Default for FocusTracker {
    fn default() -> Self {
        Self::new()
    }
}

fn settle(before: bool, after: bool) -> Option<bool> {
    (after != before).then_some(after)
}

/// One focus-edge listener: folds the edge into the mount's
/// [`FocusTracker`] and dispatches `FocusChanged` only on a real
/// transition (which clears hover/press state in the runtime).
fn focus_listener<A: App>(
    state: Rc<RefCell<WebState<A>>>,
    window_side: bool,
    focused: bool,
) -> Closure<dyn FnMut(Event)> {
    Closure::wrap(Box::new(move |_event: Event| {
        let mut state = state.borrow_mut();
        let changed = if window_side {
            state.focus.window_focus(focused)
        } else {
            state.focus.canvas_focus(focused)
        };
        if let Some(focused) = changed {
            state
                .runtime
                .handle_app_event(AppEvent::FocusChanged(focused));
        }
        if state.runtime.wants_frame() {
            state.frame();
        }
    }) as Box<dyn FnMut(Event)>)
}

/// Registers the canvas `focus`/`blur` handlers plus the window
/// `blur`/`focus` backstop (all through the mount's listener registry,
/// so unmount removes them).
pub(super) fn register_focus_bridge<A: App>(
    state: &Rc<RefCell<WebState<A>>>,
    canvas: &HtmlCanvasElement,
    window: &web_sys::Window,
    listen: &mut impl FnMut(&web_sys::EventTarget, &str, Closure<dyn FnMut(Event)>),
) {
    let canvas_target = canvas.unchecked_ref::<web_sys::EventTarget>();
    let window_target = window.unchecked_ref::<web_sys::EventTarget>();
    for (target, kind, window_side, focused) in [
        (&canvas_target, "focus", false, true),
        (&canvas_target, "blur", false, false),
        (&window_target, "focus", true, true),
        (&window_target, "blur", true, false),
    ] {
        listen(
            target,
            kind,
            focus_listener(Rc::clone(state), window_side, focused),
        );
    }
}

/// Forwards one mirror activation into the runtime (Phase 4b).
/// Click synthesises a primary press/release at the node's centre
/// through the pointer path; Focus tabs the runtime ring to the
/// node (bounded by `focus_budget`). AccessKit action types are not
/// reachable from `zelo-web` without a new dependency, so these two
/// synthesised paths are the exact forwarded scope; every other
/// advertised action (Increment/Decrement/Expand/Collapse/
/// SetTextSelection) is not forwarded on web in this phase.
fn activate_mirror<A: App>(state: &mut WebState<A>, raw: u64, click: bool) {
    let Some(node) = state
        .access_mirror
        .as_ref()
        .and_then(|mirror| mirror.nodes().iter().find(|node| node.id == raw).cloned())
    else {
        return;
    };
    if click {
        if !node.supports_click {
            return;
        }
        for event in crate::access::click_events(&node) {
            state.runtime.handle_app_event(event);
        }
    } else {
        if !node.supports_focus {
            return;
        }
        let budget = crate::access::focus_budget(state.runtime.arena());
        for _ in 0..budget {
            if state
                .runtime
                .arena()
                .focused()
                .is_some_and(|id| id.raw() == raw)
            {
                break;
            }
            state.runtime.handle_app_event(AppEvent::KeyDown {
                key: KeyChord::new(Key::Tab),
            });
        }
    }
}

/// Registers the mirror's delegated `click`/`focusin` listeners on
/// the container (through the mount registry, so unmount removes
/// them). Both edges first refocus the canvas — before borrowing
/// the shared state, since `focus()` may dispatch synchronously —
/// so keyboard/IME stay on the canvas after AT activation.
pub(super) fn register_mirror_bridge<A: App>(
    state: &Rc<RefCell<WebState<A>>>,
    container: &web_sys::Element,
    canvas: &HtmlCanvasElement,
    listen: &mut impl FnMut(&web_sys::EventTarget, &str, Closure<dyn FnMut(Event)>),
) {
    for (kind, click) in [("click", true), ("focusin", false)] {
        let shared = Rc::clone(state);
        let canvas = canvas.clone();
        listen(
            container.unchecked_ref::<web_sys::EventTarget>(),
            kind,
            Closure::wrap(Box::new(move |event: Event| {
                let element = event
                    .target()
                    .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
                    .and_then(|element| element.closest("[data-zelo-node]").ok().flatten());
                let Some(element) = element else {
                    return;
                };
                let raw = element
                    .get_attribute("data-zelo-node")
                    .and_then(|text| text.parse::<u64>().ok());
                let Some(raw) = raw else {
                    return;
                };
                let _ = canvas.focus();
                let mut state = shared.borrow_mut();
                activate_mirror(&mut state, raw, click);
                if state.runtime.wants_frame() {
                    state.frame();
                }
            }) as Box<dyn FnMut(Event)>),
        );
    }
}

impl<A: App> WebState<A> {
    fn physical_size(&self) -> (u32, u32) {
        (
            self.presenter.canvas().width().clamp(1, MAX_CANVAS_DIM),
            self.presenter.canvas().height().clamp(1, MAX_CANVAS_DIM),
        )
    }

    pub(super) fn wants_more_frames(&self) -> bool {
        self.runtime.wants_frame()
    }

    pub(super) fn frame(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick);
        self.last_tick = now;
        if self.runtime.next_timer_in().is_some() {
            let _ = self.runtime.advance_timers(dt);
        }
        let (width, height) = self.physical_size();
        let dt_secs = dt.as_secs_f32();
        self.runtime.frame_with_dt(width, height, dt_secs);
        self.sync_mirror();
        if let Err(error) = self.present_dirty() {
            log_error("zelo-web present failed", &error);
        }
        if self.wants_more_frames() {
            self.schedule();
        }
    }

    /// Reconciles the accessibility mirror with the post-frame
    /// arena: visible nodes only, by arena id, focus-marked.
    fn sync_mirror(&mut self) {
        if self.access_mirror.is_none() {
            return;
        }
        let Some(root) = self.runtime.root() else {
            return;
        };
        let nodes = crate::access::mirror_nodes(self.runtime.arena(), root);
        let focused = self.runtime.arena().focused().map(|id| id.raw());
        let Some(doc) = self.window.document() else {
            return;
        };
        if let Some(mirror) = self.access_mirror.as_mut() {
            mirror.sync(&doc, &nodes, focused);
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

/// Physical dims to resize the backing store to, or `None` when it
/// already has exactly those dims. Distinct from "resize anyway":
/// assigning `canvas.width`/`height` — even the same value — clears the
/// canvas, and the ResizeObserver fires once on observe, so an
/// unconditional resize wipes the first presented frame and the runtime
/// (quiescent, nothing dirty) never repaints it.
pub(super) fn resized_canvas_dims(
    current_w: u32,
    current_h: u32,
    client_w: f32,
    client_h: f32,
    dpr: f32,
) -> Option<(u32, u32)> {
    let (w, h) = physical_dims(client_w, client_h, dpr)?;
    (w != current_w || h != current_h).then_some((w, h))
}

/// True when `child` is a `Text` node repeating its parent control's
/// accessible name (the one-name rule, V6-22; mirrors `zelo-paint`).
/// Shared with `access.rs` (pure-move extraction for the LOC ratchet).
pub(super) fn is_duplicate_name_child(
    arena: &Arena,
    child: NodeId,
    parent_name: Option<&str>,
) -> bool {
    let Some(name) = parent_name else {
        return false;
    };
    arena.get(child).is_some_and(|child| {
        child.role == SemanticRole::Text
            && (child.text.as_deref() == Some(name) || child.label.as_deref() == Some(name))
    })
}

/// Concatenates visible descendant `Text` nodes into a synthesised
/// name for an unlabeled control (mirrors `zelo-paint::access`).
pub(super) fn descendant_text(arena: &Arena, root: NodeId) -> Option<String> {
    const MAX_NAME_CHARS: usize = 256;
    let mut parts: Vec<String> = Vec::new();
    let mut total = 0_usize;
    let mut stack: Vec<NodeId> = Vec::new();
    if let Some(node) = arena.get(root) {
        stack.extend(node.children.iter().rev().copied());
    }
    while let Some(id) = stack.pop() {
        let Some(node) = arena.get(id) else {
            continue;
        };
        if !node.visible {
            continue;
        }
        if node.role == SemanticRole::Text {
            let part = node.text.clone().or_else(|| node.label.clone());
            if let Some(part) = part.filter(|part| !part.is_empty()) {
                total += part.chars().count();
                if total <= MAX_NAME_CHARS {
                    parts.push(part);
                }
            }
        }
        for &child in node.children.iter().rev() {
            stack.push(child);
        }
        if total > MAX_NAME_CHARS {
            break;
        }
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// Re-sizes the canvas backing store and logical viewport to the element's
/// current CSS size at the window's DPR. Returns `true` when size applied.
pub(super) fn apply_canvas_size<A: App>(state: &mut WebState<A>) -> bool {
    let canvas = state.presenter.canvas().clone();
    let dpr = state.window.device_pixel_ratio().max(1.0) as f32;
    let client_w = canvas.client_width().max(1) as f32;
    let client_h = canvas.client_height().max(1) as f32;
    let size = Size::new(client_w, client_h);
    let dims = resized_canvas_dims(canvas.width(), canvas.height(), client_w, client_h, dpr);
    if dims.is_none() && state.runtime.viewport() == size && state.runtime.scale_factor() == dpr {
        return false;
    }
    if let Some((w, h)) = dims {
        canvas.set_width(w);
        canvas.set_height(h);
    }
    state.runtime.set_viewport(size, dpr);
    true
}

/// Physical-pixel dirty rect for a logical region at `scale` (floor origin,
/// ceil extent), clamped to non-negative origin and at least 1px extent.
pub(super) fn dirty_region(bounds: Rect, scale: f32) -> Option<(i32, i32, u32, u32)> {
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
    fn focus_tracker_reports_only_conjunction_transitions() {
        let mut focus = FocusTracker::new();
        assert!(!focus.reported(), "the canvas starts unfocused");
        // The window backstop alone never activates the app.
        assert_eq!(focus.window_focus(true), None);
        assert_eq!(focus.window_focus(false), None);
        assert_eq!(focus.window_focus(true), None);
        // Canvas focus activates exactly once; duplicates are swallowed.
        assert_eq!(focus.canvas_focus(true), Some(true));
        assert_eq!(focus.canvas_focus(true), None);
        assert_eq!(focus.window_focus(true), None);
        // Window loss deactivates even though the canvas keeps focus.
        assert_eq!(focus.window_focus(false), Some(false));
        assert_eq!(focus.window_focus(false), None);
        assert_eq!(focus.canvas_focus(true), None);
        // Regaining the window re-activates (the canvas never blurred).
        assert_eq!(focus.window_focus(true), Some(true));
        // Canvas blur deactivates; a later window cycle must not
        // resurrect focus the canvas no longer holds.
        assert_eq!(focus.canvas_focus(false), Some(false));
        assert_eq!(focus.canvas_focus(false), None);
        assert_eq!(focus.window_focus(false), None);
        assert_eq!(focus.window_focus(true), None);
        assert!(!focus.reported());
    }

    #[test]
    fn unchanged_canvas_dims_skip_the_resize_that_would_clear_it() {
        assert_eq!(resized_canvas_dims(800, 600, 800.0, 600.0, 1.0), None);
        assert_eq!(resized_canvas_dims(1600, 1200, 800.0, 600.0, 2.0), None);
        assert_eq!(
            resized_canvas_dims(800, 600, 400.0, 600.0, 1.0),
            Some((400, 600))
        );
        assert_eq!(resized_canvas_dims(800, 600, 800.0, 600.0, f32::NAN), None);
    }
}
