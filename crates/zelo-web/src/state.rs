//! Shared web state: the runtime + presenter pair, frame scheduling,
//! canvas sizing, and DOM focus tracking.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Event, HtmlCanvasElement};
use web_time::Instant;
use zelo::app::{App, AppEvent, Runtime};
use zelo_core::{Arena, Key, KeyChord, Rect, Size};
#[cfg(test)]
use zelo_core::{NodeId, SemanticRole};

use crate::presenter::CanvasPresenter;

mod focus;
mod frame_loop;
#[cfg(test)]
mod tests_damage;
mod upload;
pub(crate) use focus::FocusTracker;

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
    /// Timeout-wake closure (timer-only wakes); see `frame_loop`.
    pub(super) timeout_callback: Option<Rc<Closure<dyn FnMut()>>>,
    /// Browser handle of the pending rAF, if any. Guards against
    /// stacked rAF chains: `schedule` is a no-op while this is `Some`.
    pub(super) pending_raf: Option<i32>,
    /// Browser handle of the pending timer timeout, if any. At most
    /// one is ever armed; re-armed (clear + arm) per frame decision.
    pub(super) pending_timeout: Option<i32>,
    /// Set at teardown: cancels pending wakes and makes `frame()` inert.
    pub(super) wakes_cancelled: bool,
    pub(super) focus: FocusTracker,
    /// Hidden semantic mirror (Phase 4b); `None` when the document
    /// refused it, in which case the canvas label is all AT gets.
    pub(super) access_mirror: Option<crate::access::AccessMirror>,
    /// Lazy web-font fetch bookkeeping (P2); see `font_loader.rs`.
    pub(super) font_tracker: crate::font_loader::FallbackTracker,
    /// Self-handle for async font-fetch completions; set by `mount`
    /// right after the `Rc` is created. The fetch task clones this
    /// `Rc`, so the field itself forms a self-cycle that only this
    /// handle's teardown clearing (`cancel_pending_wakes` sets it to
    /// `None`) breaks — the frame/timeout closures by contrast capture
    /// a `Weak`, so they never extend the state's life.
    pub(super) self_state: Option<Rc<RefCell<WebState<A>>>>,
    /// Last CSS cursor written to the canvas (Phase 8/G2); `None`
    /// before the first sync. Compared so pointermove never churns
    /// the DOM style when the shape is unchanged.
    pub(super) last_cursor: Option<&'static str>,
    /// Last theme whose `--zelo-*` CSS vars were pushed to the document
    /// root successfully. Compared per frame so an unchanged theme never
    /// churns the DOM; a failed sync is not cached and is retried.
    pub(super) last_theme: Option<zelo::prelude::Theme>,
    /// Whole-surface upload bookkeeping (P1-08): a canvas backing-store
    /// resize clears the canvas, so the next present uploads everything.
    pub(super) upload: CanvasUpload,
    /// Failed-upload retry bookkeeping (R09): a failed present schedules
    /// one bounded retry frame instead of staying pending forever.
    pub(super) present_retry: PresentRetry,
    /// Active pointer gesture owner (F13): non-owner move/up/cancel ignored.
    pub(super) pointer_owner: crate::listeners::PointerOwnership,
}

pub(super) use upload::{CanvasUpload, PresentRetry, PresentStatus, UploadPlan, upload_plan};

/// One focus-edge listener into the mount's [`FocusTracker`].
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
            // V06: effective focus loss also cancels the active pointer
            // gesture and releases web pointer ownership.
            if !focused {
                crate::listeners::cancel_active_pointer(&mut state, zelo_core::Point::ZERO);
            }
            state
                .runtime
                .handle_app_event(AppEvent::FocusChanged(focused));
        }
        state.frame_if_wanted();
    }) as Box<dyn FnMut(Event)>)
}

/// Registers canvas `focus`/`blur` plus the window backstop.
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

/// Click activation events: move/press/release at the node's centre.
#[must_use]
pub(crate) fn click_events(node: &crate::access::MirrorNode) -> Vec<AppEvent> {
    vec![
        AppEvent::PointerMoved(node.center),
        AppEvent::PointerDown {
            button: zelo_core::PointerButton::Primary,
            position: node.center,
        },
        AppEvent::PointerUp {
            button: zelo_core::PointerButton::Primary,
            position: node.center,
        },
    ]
}

/// Focus-forwarding tab budget: one ring cycle plus slack.
#[must_use]
pub(crate) fn focus_budget(arena: &Arena) -> usize {
    arena
        .iter()
        .filter(|(_, node)| node.visible && node.focusable && !node.disabled)
        .count()
        .saturating_add(2)
}

/// Forwards one mirror activation (Phase 4b): Click synthesises a
/// press/release at the centre; Focus tabs the ring to the node.
/// AccessKit types are unreachable here without a new dependency,
/// so these are the exact forwarded scope (see ACCESSIBILITY.md).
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
        for event in click_events(&node) {
            state.runtime.handle_app_event(event);
        }
    } else {
        if !node.supports_focus {
            return;
        }
        let budget = focus_budget(state.runtime.arena());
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

/// Delegated mirror `click`/`focusin` listeners; both edges first
/// refocus the canvas (before borrowing state) for keyboard/IME.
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
                state.frame_if_wanted();
            }) as Box<dyn FnMut(Event)>),
        );
    }
}

/// F07/V05: web accessibility may sync only after a committed frame whose
/// canvas upload succeeded.
pub(crate) const fn mirror_sync_after_present(committed: bool, upload_ok: bool) -> bool {
    committed && upload_ok
}

impl<A: App> WebState<A> {
    /// Applies the runtime's cursor shape to the canvas, writing the
    /// DOM style only when it changed (Phase 8/G2).
    pub(super) fn sync_cursor(&mut self) {
        let css = crate::listeners::cursor_css(self.runtime.cursor());
        if self.last_cursor != Some(css) {
            self.last_cursor = Some(css);
            let _ = self.presenter.canvas().style().set_property("cursor", css);
        }
    }

    /// Reconciles the accessibility mirror with the post-frame
    /// arena: visible nodes only, by arena id, focus-marked.
    pub(super) fn sync_mirror(&mut self) {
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

    fn present_dirty(&mut self) -> Result<PresentStatus, String> {
        // R06: the runtime states what the frame needs presented — a
        // whole-surface repaint reports `Full` even when no region is
        // dirty (a background-only change, recovery after a failure), so
        // the canvas never infers partial from `last_dirty` alone.
        // R14: the plan never stages an invalid frame — a failed render
        // (no valid surface) defers a pending upload until recovery —
        // and never infers partial from dirt alone.
        let plan = upload_plan(
            self.runtime.last_present(),
            self.runtime.surface_valid(),
            self.upload.wants_full(),
            self.runtime.last_dirty().is_empty(),
        );
        if !plan.uploads() {
            // Nothing to show this frame: presenting again would only
            // copy the whole surface into JS for a no-op blit.
            return Ok(PresentStatus::Skipped);
        }
        let scale = self.runtime.scale_factor().max(1.0);
        let surface = self.runtime.renderer().surface();
        let dirty = self.runtime.last_dirty();
        if plan == UploadPlan::Full {
            // A whole-surface upload (a backing-store resize cleared the
            // canvas, a background change, or recovery): upload
            // everything once instead of a few regions, which would leave
            // the canvas incomplete. The flag clears only after a
            // successful upload.
            let status = self.presenter.present_status(surface, None)?;
            if status.confirms_frame() {
                self.upload.uploaded_full();
            }
            return Ok(status);
        }
        // One cropped upload per coalesced region (the runtime coalesces
        // after every emit), so distant changes never upload the clean
        // span between them. Regions are disjoint, so no pixel uploads twice.
        let mut status = PresentStatus::Skipped;
        for region in dirty.as_slice() {
            let Some(crop) = dirty_region(*region, scale) else {
                continue;
            };
            status.include(self.presenter.present_status(surface, Some(crop))?);
        }
        Ok(status)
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
        // Assigning the canvas size clears the backing store: the next
        // present must upload the whole surface (P1-08).
        state.upload.canvas_resized();
    }
    state.runtime.set_viewport(size, dpr);
    true
}

/// Physical-pixel dirty rect for a logical region at `scale`: the shared
/// outward-rounded conversion (floor origin, ceil far edge) every
/// frontend uses, so a partial upload covers exactly the pixels the CPU
/// rasterizer repainted (P1-07).
pub(super) fn dirty_region(bounds: Rect, scale: f32) -> Option<(i32, i32, u32, u32)> {
    zelo::paint::physical_damage_dims(bounds, scale)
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
    fn mirror_prunes_bare_wrappers_and_keeps_semantics() -> Result<(), Box<dyn std::error::Error>> {
        use crate::access::mirror_nodes;
        use zelo_core::Node;

        fn ins(arena: &mut Arena, node: Node) -> Result<NodeId, Box<dyn std::error::Error>> {
            Ok(arena.insert(node)?)
        }
        let labelled = |role: SemanticRole, label: &str| Node {
            role,
            label: Some(label.to_owned()),
            ..Node::default()
        };
        let mut arena = Arena::new();
        let root = ins(&mut arena, Node::default())?;
        let group = ins(&mut arena, labelled(SemanticRole::Group, "Controls"))?;
        let wrapper = ins(&mut arena, Node::default())?;
        let button = ins(
            &mut arena,
            Node {
                role: SemanticRole::Button,
                focusable: true,
                label: Some("Save".to_owned()),
                ..Node::default()
            },
        )?;
        arena.append_child(wrapper, button)?;
        arena.append_child(group, wrapper)?;
        let panel = ins(&mut arena, labelled(SemanticRole::Container, "Panel"))?;
        let inside = ins(
            &mut arena,
            Node {
                role: SemanticRole::Text,
                text: Some("Inside".to_owned()),
                ..Node::default()
            },
        )?;
        arena.append_child(panel, inside)?;
        let table = ins(&mut arena, labelled(SemanticRole::Table, "Data"))?;
        let row = ins(&mut arena, labelled(SemanticRole::TableRow, "alpha.rs"))?;
        let cell = ins(&mut arena, labelled(SemanticRole::Cell, "a.txt"))?;
        arena.append_child(row, cell)?;
        arena.append_child(table, row)?;
        for child in [group, panel, table] {
            arena.append_child(root, child)?;
        }

        let nodes = mirror_nodes(&arena, root);
        let by_id = |id: NodeId| nodes.iter().find(|node| node.id == id.raw());
        assert!(by_id(wrapper).is_none(), "bare col wrapper pruned");
        assert!(by_id(root).is_none(), "bare root container pruned");
        assert_eq!(
            by_id(group).map(|node| node.parent),
            Some(None),
            "group kept, root pruned"
        );
        assert_eq!(
            by_id(button).map(|node| node.parent),
            Some(Some(group.raw())),
            "button reparents to the kept group and stays reachable"
        );
        assert!(by_id(panel).is_some(), "named container kept");
        let inside_node = by_id(inside).ok_or("inside text node missing")?;
        assert_eq!(
            inside_node.aria_role, None,
            "plain text has no role attribute"
        );
        assert_eq!(inside_node.text.as_deref(), Some("Inside"));
        assert_eq!(
            by_id(table).map(|node| node.parent),
            Some(None),
            "table kept"
        );
        assert_eq!(by_id(row).map(|node| node.parent), Some(Some(table.raw())));
        assert_eq!(by_id(cell).map(|node| node.parent), Some(Some(row.raw())));
        Ok(())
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
