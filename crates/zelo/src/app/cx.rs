//! Borrowed view context: interaction state, hit-testing, focus, and text hits.
//!
//! Apps read hover, press, and focus from the runtime-owned snapshot instead of
//! tracking control states themselves, so a control's visuals stay
//! `cx.state_of("Primary")` rather than a hand-written state struct.

use std::sync::Arc;
use std::time::Duration;

use zelo_core::{
    Arena, DirtyFlags, FontFamily, FontStyle, FontWeight, ImageId, ImageStore, Keymap,
    MotionRegistry, NodeId, NodeKey, PathData, PathId, PathStore, Point, Rect, Size,
    TextHitRequest, TextHitTest, hit_interactive_key, hit_label, set_focus,
};
use zelo_kit::{ClipboardText, EditOutcome, InteractionState, ScrollState, TextEdit};
use zelo_platform::Clipboard;

use super::runtime::InteractionReads;
use super::tasks::{TaggedMessage, TaskToken};
use super::timers::{TimerId, TimerQueue};
use super::{AppEvent, WakeupSender};

/// Borrowed access to the retained state available while building a view.
pub struct Cx<'a> {
    pub arena: &'a mut Arena,
    pub keymap: &'a mut Keymap,
    pub clipboard: &'a mut Clipboard,
    /// Renderer-owned texture store backing [`zelo_core::ImageId`] handles.
    pub images: &'a mut ImageStore,
    /// Renderer-owned vector path store backing [`zelo_core::PathId`] handles.
    pub(super) paths: &'a mut PathStore,
    /// Thread-safe handle to push messages from background workers and wake the loop.
    pub wakeup: WakeupSender,
    /// Renderer-owned text hit tester, or [`None`] when the runtime has none.
    pub text: Option<&'a mut dyn TextHitTest>,
    /// Snapshot fields are read through the tracked accessors below
    /// (`focused_label()`, `hovered_key()`, …): aggregate reads mark the
    /// whole view, `state_of*`/`is_*` reads register just that control.
    /// A hover/press/focus change on a control the view never read takes
    /// the O(1) paint-only fast path.
    pub(super) focused_label: Option<String>,
    pub(super) focused_key: Option<NodeKey>,
    pub(super) hovered_label: Option<String>,
    pub(super) hovered_key: Option<NodeKey>,
    pub(super) pressed_label: Option<String>,
    pub(super) pressed_key: Option<NodeKey>,
    pub(super) clicks: u32,
    pub(super) interaction_read: &'a std::cell::RefCell<InteractionReads>,
    /// Deferred message queue; apps schedule through [`Cx::after`].
    pub(super) timers: &'a mut TimerQueue,
    /// Set by [`Cx::cancel_close`] while a close request is dispatched.
    pub(super) close_cancelled: &'a mut bool,
    /// Runtime motion registry; reduced-motion is toggled through [`Cx::set_reduced_motion`].
    pub(super) motion: &'a mut MotionRegistry,
    pub viewport: Size,
    pub scale_factor: f32,
}

/// Laid-out geometry and font of the focused text field, read from
/// the arena node so [`Cx::edit_text`] can supply the kit's measured
/// path (T27d/T35b): inner content width plus the run's font inputs.
#[derive(Debug, Clone, Copy)]
struct FieldGeometry {
    wrap_width: f32,
    font_size: f32,
    weight: FontWeight,
    family: FontFamily,
    font_style: FontStyle,
}

impl std::fmt::Debug for Cx<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cx")
            .field("focused_label", &self.focused_label)
            .field("focused_key", &self.focused_key)
            .field("hovered_label", &self.hovered_label)
            .field("hovered_key", &self.hovered_key)
            .field("pressed_label", &self.pressed_label)
            .field("pressed_key", &self.pressed_key)
            .field("clicks", &self.clicks)
            .field("viewport", &self.viewport)
            .field("scale_factor", &self.scale_factor)
            .finish()
    }
}

impl Cx<'_> {
    /// Delivers a typed message to `App::on_message` after `delay`.
    ///
    /// The native loop sleeps until the earliest deadline instead of polling;
    /// a headless run advances timers explicitly with `Runtime::advance_timers`.
    pub fn after<T: Send + 'static>(&mut self, delay: Duration, message: T) -> TimerId {
        self.timers
            .after(delay, Box::new(message))
            .unwrap_or(TimerId::INERT)
    }

    /// Like [`after`](Cx::after), but the message is tagged with a task
    /// `token` from a [`TaskSlot`](super::TaskSlot) (see
    /// `docs/APP_LIFECYCLE.md`).
    ///
    /// The runtime drops the delivery when the token is no longer
    /// current — the owner cancelled, superseded, was dropped
    /// (unmounted), or the runtime shut down — so scheduling owned
    /// background work never needs a hand-rolled stale-token check in
    /// `on_message`. Scheduling with an already-stale token returns
    /// [`TimerId::INERT`] without queueing.
    pub fn after_tagged<T: Send + 'static>(
        &mut self,
        token: &TaskToken,
        delay: Duration,
        message: T,
    ) -> TimerId {
        if !token.is_current() {
            return TimerId::INERT;
        }
        self.timers
            .after(
                delay,
                Box::new(TaggedMessage::new(token.clone(), Box::new(message))),
            )
            .unwrap_or(TimerId::INERT)
    }

    /// Cancels a pending timer by id. Returns `false` for inert,
    /// unknown, already-fired, or already-cancelled ids.
    pub fn cancel(&mut self, id: TimerId) -> bool {
        self.timers.cancel(id)
    }

    /// Vetoes a window close requested right now (unsaved changes):
    /// the window stays open and `AppEvent::CloseRequested` may be
    /// delivered again on the next request.
    pub fn cancel_close(&mut self) {
        *self.close_cancelled = true;
    }

    /// Cloneable, `Send + Sync` wakeup handle for background threads or async tasks.
    #[must_use]
    pub fn wakeup_sender(&self) -> WakeupSender {
        self.wakeup.clone()
    }

    /// Routes one input event into a text field's edit model (T27a):
    /// committed text, IME preedit, and editing keys (including repeats)
    /// all land here, so a field needs no hand-written key map. Route by
    /// identity, never by label: give each field a `.key(..)`, match
    /// `cx.focused_key()`, then call this with that field's `TextEdit`.
    ///
    /// When the focused arena node is laid out, the measured path
    /// (T27d/T35b) supplies the runtime's text engine and the field's
    /// inner width: single-line caret scrolling follows shaped
    /// prefix widths and ArrowUp/Down travel wrapped visual lines.
    /// Without a focused node (pre-layout, or an engine-less runtime)
    /// the kit's approximate/logical fallback applies unchanged.
    pub fn edit_text(&mut self, edit: &mut TextEdit, event: &AppEvent) -> EditOutcome {
        let geometry = self.focused_field_geometry();
        match event {
            AppEvent::Text(text) => {
                let before = edit.text().to_owned();
                edit.insert(text);
                if let Some(geometry) = geometry
                    && !edit.is_multiline()
                {
                    let mut measure =
                        Self::field_measure(&mut self.text, geometry, self.scale_factor);
                    edit.scroll_caret_into_view_with(geometry.wrap_width, &mut measure);
                }
                EditOutcome {
                    handled: true,
                    changed: before != edit.text(),
                    error: None,
                }
            }
            AppEvent::ImePreedit { text, cursor } => {
                let before = edit.display_text().into_owned();
                edit.set_preedit(text.as_deref(), *cursor);
                EditOutcome {
                    handled: true,
                    changed: before != edit.display_text(),
                    error: None,
                }
            }
            AppEvent::KeyDown { key } | AppEvent::KeyRepeat { key } => {
                struct Adapter<'a>(&'a mut Clipboard);
                impl ClipboardText for Adapter<'_> {
                    fn get_text(&mut self) -> Result<String, String> {
                        self.0.get().map_err(|error| error.to_string())
                    }
                    fn set_text(&mut self, text: &str) -> Result<(), String> {
                        self.0.set(text).map_err(|error| error.to_string())
                    }
                }
                let mut adapter = Adapter(&mut *self.clipboard);
                match geometry {
                    Some(geometry) => {
                        let mut measure =
                            Self::field_measure(&mut self.text, geometry, self.scale_factor);
                        edit.handle_key_measured(
                            *key,
                            &mut adapter,
                            geometry.wrap_width,
                            &mut measure,
                        )
                    }
                    None => edit.handle_key(*key, &mut adapter),
                }
            }
            AppEvent::Scroll { delta_y, .. } => {
                let before = edit.scroll_y();
                edit.scroll_by(*delta_y);
                EditOutcome {
                    handled: true,
                    changed: before != edit.scroll_y(),
                    error: None,
                }
            }
            _ => EditOutcome::default(),
        }
    }

    /// Geometry/font of the focused node, if the arena has one laid
    /// out. `wrap_width` is the inner content width (bounds minus
    /// horizontal padding; views encode horizontal scroll into that
    /// padding symmetrically, so the sum stays the well width).
    fn focused_field_geometry(&self) -> Option<FieldGeometry> {
        let focused = self.arena.focused()?;
        let node = self.arena.get(focused)?;
        Some(FieldGeometry {
            wrap_width: (node.bounds.width - node.layout.padding.horizontal()).max(0.0),
            font_size: node.font_size,
            weight: node.font_weight,
            family: node.font_family,
            font_style: node.font_style,
        })
    }

    /// Prefix-width measure over the runtime's text engine (T27d):
    /// shaped widths via [`TextHitTest::text_width`], falling back to
    /// the kit's 0.55em approximation when no engine is attached.
    /// Takes the engine slot directly (not `&mut self`) so the
    /// clipboard adapter can borrow its own field alongside.
    fn field_measure<'e, 'i>(
        engine: &'e mut Option<&'i mut (dyn TextHitTest + 'i)>,
        geometry: FieldGeometry,
        scale_factor: f32,
    ) -> impl FnMut(&str) -> f32 + 'e {
        move |prefix: &str| {
            let measured = engine.as_mut().and_then(|engine| {
                let request =
                    TextHitRequest::new(prefix, geometry.font_size, Point::ZERO, Point::ZERO)
                        .weight(geometry.weight)
                        .family(geometry.family)
                        .font_style(geometry.font_style)
                        .dpr(scale_factor);
                engine.text_width(&request)
            });
            measured.unwrap_or_else(|| prefix.chars().count() as f32 * geometry.font_size * 0.55)
        }
    }

    /// Uploads raw RGBA8 pixels into the renderer's texture store.
    pub fn insert_image_rgba(
        &mut self,
        width: u32,
        height: u32,
        pixels: impl Into<Arc<[u8]>>,
    ) -> Option<ImageId> {
        self.images.insert_rgba(width, height, pixels)
    }

    /// Decodes a PNG byte slice and uploads it into the renderer's texture store.
    pub fn insert_image_png(&mut self, bytes: &[u8]) -> Result<ImageId, String> {
        let (width, height, rgba) = zelo_cpu::image::decode_png(bytes)?;
        self.images
            .insert_rgba(width, height, rgba)
            .ok_or_else(|| "decoded PNG had invalid dimensions".to_owned())
    }

    /// Uploads a vector path into the renderer's path store.
    pub fn insert_path(&mut self, data: PathData) -> Option<PathId> {
        self.paths.insert(data)
    }

    /// Opens the native "open file" dialog and returns the chosen path.
    ///
    /// **Blocking**: this call runs on the UI thread until the user
    /// dismisses the dialog (the event loop freezes meanwhile — the usual
    /// modal-dialog contract). Returns `Ok(None)` when cancelled and
    /// `Err(DialogUnavailable)` with no interactive session (headless/CI)
    /// or on web. The path is returned as data; Zelo performs no file IO.
    pub fn open_file(
        &self,
        title: &str,
    ) -> Result<Option<std::path::PathBuf>, zelo_platform::PlatformError> {
        zelo_platform::open_file_dialog(title)
    }

    /// Opens the native "save file" dialog seeded with `default_name`.
    /// Same blocking contract as [`Cx::open_file`].
    pub fn save_file(
        &self,
        title: &str,
        default_name: &str,
    ) -> Result<Option<std::path::PathBuf>, zelo_platform::PlatformError> {
        zelo_platform::save_file_dialog(title, default_name)
    }

    /// Pointer position in logical pixels is owned by the app; this reports the viewport size.
    #[must_use]
    pub fn viewport_rect(&self) -> Rect {
        Rect::new(0.0, 0.0, self.viewport.width, self.viewport.height)
    }

    /// Aggregate reads (whole-snapshot getters) opt the whole view out of
    /// the per-control fast path; per-control reads register just that
    /// control via `mark_label_read` / `mark_key_read`.
    fn mark_point_read(&self) {
        self.interaction_read.borrow_mut().mark_point();
    }

    fn mark_label_read(&self, label: &str) {
        self.interaction_read.borrow_mut().mark_label(label);
    }

    fn mark_key_read(&self, key: NodeKey) {
        self.interaction_read.borrow_mut().mark_key(key);
    }

    fn mark_focus_read(&self) {
        self.interaction_read.borrow_mut().mark_focus();
    }

    /// Label of the element that held keyboard focus at frame start.
    #[must_use]
    pub fn focused_label(&self) -> Option<String> {
        self.mark_focus_read();
        self.focused_label.clone()
    }

    /// Stable key of the element that held keyboard focus at frame start.
    #[must_use]
    pub fn focused_key(&self) -> Option<NodeKey> {
        self.mark_focus_read();
        self.focused_key
    }

    /// Label of the interactive control under the pointer.
    #[must_use]
    pub fn hovered_label(&self) -> Option<String> {
        self.mark_point_read();
        self.hovered_label.clone()
    }

    /// Stable key of the interactive control under the pointer.
    #[must_use]
    pub fn hovered_key(&self) -> Option<NodeKey> {
        self.mark_point_read();
        self.hovered_key
    }

    /// Label of the interactive control under the pointer press.
    #[must_use]
    pub fn pressed_label(&self) -> Option<String> {
        self.mark_point_read();
        self.pressed_label.clone()
    }

    /// Stable key of the interactive control under the pointer press.
    #[must_use]
    pub fn pressed_key(&self) -> Option<NodeKey> {
        self.mark_point_read();
        self.pressed_key
    }

    /// Click count of the current press: `2` is a double click.
    #[must_use]
    pub fn clicks(&self) -> u32 {
        self.mark_point_read();
        self.clicks
    }

    /// Hover, press, and focus state of the control labelled `label`.
    ///
    /// One call replaces the per-app `ControlStates` struct every catalog-style
    /// app used to hand-write, and the returned state is exactly what widgets
    /// render from.
    #[must_use]
    pub fn state_of(&self, label: &str) -> InteractionState {
        self.mark_label_read(label);
        let mut state = InteractionState::IDLE;
        if self.hovered_label.as_deref() == Some(label) {
            state = state.hover();
        }
        if self.pressed_label.as_deref() == Some(label) {
            state = state.press();
        }
        if self.focused_label.as_deref() == Some(label) {
            state = state.focus();
        }
        state
    }

    /// Hover, press, and focus state of the element keyed by `key`.
    ///
    /// Two steppers whose buttons both read `"+"` keep distinct keys
    /// ([`NodeKey::path`]), so hovering, pressing, or focusing one never
    /// changes the other.
    #[must_use]
    pub fn state_of_key(&self, key: NodeKey) -> InteractionState {
        self.mark_key_read(key);
        let mut state = InteractionState::IDLE;
        if self.hovered_key == Some(key) {
            state = state.hover();
        }
        if self.pressed_key == Some(key) {
            state = state.press();
        }
        if self.focused_key == Some(key) {
            state = state.focus();
        }
        state
    }

    /// True when the pointer is over the element keyed by `key`.
    #[must_use]
    pub fn is_hovered(&self, key: NodeKey) -> bool {
        self.state_of_key(key).is_hovered()
    }

    /// True when the pointer pressed the element keyed by `key`.
    #[must_use]
    pub fn is_pressed(&self, key: NodeKey) -> bool {
        self.state_of_key(key).is_pressed()
    }

    /// True when the element keyed by `key` holds keyboard focus.
    #[must_use]
    pub fn is_focused(&self, key: NodeKey) -> bool {
        self.state_of_key(key).is_focused()
    }

    /// Nearest interactive node under `point`, preferring its stable key.
    #[must_use]
    pub fn hit_key(&self, point: Point) -> Option<(NodeKey, NodeId)> {
        hit_interactive_key(self.arena, point)
    }

    /// Nearest labelled node under `point`, preferring an interactive ancestor.
    #[must_use]
    pub fn hit_label(&self, point: Point) -> Option<(String, NodeId)> {
        hit_label(self.arena, point)
    }

    /// Enables or disables reduced motion for every retained spring track:
    /// while reduced, tracks snap to their targets instead of travelling.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.motion.set_reduced_motion(reduced);
    }

    /// Scrolls `state` the minimum amount that puts the focused control back
    /// inside `view` (screen-space rect), returning `true` when it moved.
    ///
    /// This is the app-side half of Tab traversal: the runtime moves focus,
    /// the app's own scroll state follows here during `view`.
    pub fn scroll_focused_into_view(&self, state: &mut ScrollState, view: Rect) -> bool {
        // Reads the focused node directly from the arena, bypassing the
        // tracked accessors — mark the focus channel explicitly so
        // focus-following views keep rebuilding on Tab (but hover/press
        // on unread controls stays on the paint-only fast path).
        self.mark_focus_read();
        let Some(focused) = self.arena.focused() else {
            return false;
        };
        let Some(bounds) = self.arena.get(focused).map(|node| node.bounds) else {
            return false;
        };
        let offset = state.offset();
        state.scroll_into_view(
            bounds.y + offset - view.y,
            bounds.bottom() + offset - view.y,
        )
    }

    /// Bounds of the first visible node carrying `label`.
    #[must_use]
    pub fn bounds_of(&self, label: &str) -> Option<Rect> {
        self.arena
            .iter()
            .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))
            .map(|(_, node)| node.bounds)
    }

    /// Moves keyboard focus to `target`, clearing every other focused node.
    ///
    /// Both the previous holder and the new target are marked `PAINT`:
    /// a focus ring is paint state, so moving focus without dirtying
    /// either node leaves the old ring painted and never draws the new
    /// one (a rebuild alone would not dirty it — `focused` is not a
    /// paint-diffed property). Marking is best-effort, like
    /// [`set_focus`] itself, when called during paint.
    pub fn focus_node(&mut self, target: Option<NodeId>) {
        let previous = self.arena.focused();
        let _ = set_focus(self.arena, target);
        if let Some(previous) = previous {
            let _ = self.arena.mark_dirty(previous, DirtyFlags::PAINT);
        }
        if let Some(target) = target {
            let _ = self.arena.mark_dirty(target, DirtyFlags::PAINT);
        }
    }

    /// Maps `point` onto the character index inside `node`'s shaped text.
    ///
    /// Clicking anywhere in a single-line input or a multi-line textarea places
    /// the caret on the exact character under the pointer; a point past the well
    /// clamps to its edge so a drag keeps extending the selection.
    pub fn hit_test_text(&mut self, node: NodeId, point: Point) -> Option<usize> {
        let target = self.arena.get(node)?;
        let text = target.text.as_deref()?;
        let bounds = target.bounds;
        if text.is_empty() || bounds.is_empty() {
            return None;
        }
        let font_size = target.font_size;
        let weight = target.font_weight;
        let padding = target.layout.padding;
        let origin = Point::new(bounds.x + padding.left, bounds.y + padding.top);
        let max_width = (bounds.width - padding.horizontal()).max(1.0);
        let clamped = Point::new(
            point.x.clamp(origin.x, origin.x + max_width),
            point.y.clamp(origin.y, bounds.bottom()),
        );
        let request = TextHitRequest::new(text, font_size, origin, clamped)
            .weight(weight)
            .family(target.font_family)
            .font_style(target.font_style)
            .max_width(target.wrap.then_some(max_width))
            .dpr(self.scale_factor);
        let hit = self.text.as_mut()?.hit_test_index(&request);
        Some(hit.min(text.len()))
    }
}
