//! The owned runtime: arena, springs, layout, paint pipeline, and frame loop.

use zelo_core::{
    ActionId, Arena, EntityStore, FramePhase, KeyChord, Keymap, MotionRegistry, NodeId, Point,
    SemanticRole, Size, hit_interactive, hit_test,
};
use zelo_cpu::{CpuRenderer, EngineMeasure};
use zelo_paint::{DirtyRegions, PaintArena, Renderer, emit_arena_regions};
use zelo_platform::{Clipboard, CursorIcon};

use super::{App, AppEvent, Cx, Update};

/// Presses inside this distance of the previous one count as repeated clicks.
const CLICK_SLOP: f32 = 4.0;
/// Maximum time between consecutive presses to count as a double/triple click.
const DOUBLE_CLICK_WINDOW: std::time::Duration = std::time::Duration::from_millis(450);

/// Owns the arena, entities, keymap, springs, layout, paint arena, and CPU renderer.
///
/// The runtime drives the strict three-phase loop for you: input mutations run in
/// `InputMutation`, layout flushes in `LayoutFlush`, and paint is strictly
/// read-only. It also owns pointer interaction, so hover, press, and focus come
/// from [`Cx::state_of`] instead of per-app bookkeeping.
pub struct Runtime<A: App> {
    app: A,
    arena: Arena,
    entities: EntityStore,
    keymap: Keymap,
    pub(super) motion: MotionRegistry,
    layout: zelo_core::LayoutEngine,
    paint: PaintArena,
    renderer: CpuRenderer,
    clipboard: Clipboard,
    pub(super) cursor_icon: CursorIcon,
    viewport: Size,
    scale_factor: f32,
    root: Option<NodeId>,
    hovered_label: Option<String>,
    pressed_label: Option<String>,
    clicks: u32,
    last_press: Option<(Point, std::time::Instant, u32)>,
    needs_rebuild: bool,
    pub(super) needs_redraw: bool,
    pub(super) surface_valid: bool,
    last_surface_size: (u32, u32),
    pub(super) applied_title: Option<String>,
    last_dirty: DirtyRegions,
    last_commands: usize,
}

impl<A: App> std::fmt::Debug for Runtime<A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Runtime")
            .field("nodes", &self.arena.len())
            .field("viewport", &self.viewport)
            .field("scale_factor", &self.scale_factor)
            .field("hovered_label", &self.hovered_label)
            .field("pressed_label", &self.pressed_label)
            .finish()
    }
}

impl<A: App> Runtime<A> {
    #[must_use]
    pub fn new(app: A, viewport: Size) -> Self {
        let scale_factor = 1.0;
        let renderer = CpuRenderer::new(
            (viewport.width * scale_factor).round().max(1.0) as u32,
            (viewport.height * scale_factor).round().max(1.0) as u32,
        );
        let mut runtime = Self {
            app,
            arena: Arena::new(),
            entities: EntityStore::new(),
            keymap: Keymap::new(),
            motion: MotionRegistry::new(),
            layout: zelo_core::LayoutEngine::new(),
            paint: PaintArena::new(),
            renderer,
            clipboard: Clipboard::new(),
            cursor_icon: CursorIcon::Default,
            viewport,
            scale_factor,
            root: None,
            hovered_label: None,
            pressed_label: None,
            clicks: 1,
            last_press: None,
            needs_rebuild: true,
            needs_redraw: true,
            surface_valid: false,
            last_surface_size: (0, 0),
            applied_title: None,
            last_dirty: DirtyRegions::new(),
            last_commands: 0,
        };
        runtime.rebuild();
        runtime
    }

    #[must_use]
    pub fn arena(&self) -> &Arena {
        &self.arena
    }

    #[must_use]
    pub fn root(&self) -> Option<NodeId> {
        self.root
    }

    /// Label of the node holding keyboard focus, kept across rebuilds.
    #[must_use]
    pub fn focused_label(&self) -> Option<String> {
        let focused = self.arena.focused()?;
        self.arena.get(focused).and_then(|node| node.label.clone())
    }

    /// Label of the interactive control under the pointer, tracked by the runtime.
    #[must_use]
    pub fn hovered_label(&self) -> Option<&str> {
        self.hovered_label.as_deref()
    }

    /// Label of the interactive control the pointer pressed, tracked by the runtime.
    #[must_use]
    pub fn pressed_label(&self) -> Option<&str> {
        self.pressed_label.as_deref()
    }

    #[must_use]
    pub fn app(&self) -> &A {
        &self.app
    }

    #[must_use]
    pub fn app_mut(&mut self) -> &mut A {
        &mut self.app
    }

    #[must_use]
    pub fn viewport(&self) -> Size {
        self.viewport
    }

    /// Updates the viewport without dispatching an event (headless resizing).
    pub fn set_viewport(&mut self, size: Size, scale_factor: f32) {
        self.viewport = size;
        self.scale_factor = scale_factor.max(1.0);
        self.needs_redraw = true;
    }

    /// Clears every dirty flag so the next frame is a true idle frame.
    pub fn clear_dirty(&mut self) {
        let _ = self.arena.clear_all_dirty();
    }

    #[must_use]
    pub fn scale_factor(&self) -> f32 {
        self.scale_factor
    }

    #[must_use]
    pub fn renderer(&self) -> &CpuRenderer {
        &self.renderer
    }

    /// Dirty regions repainted by the last frame (empty on a fully idle frame).
    #[must_use]
    pub fn last_dirty(&self) -> &DirtyRegions {
        &self.last_dirty
    }

    /// Number of paint commands emitted by the last frame.
    #[must_use]
    pub fn last_command_count(&self) -> usize {
        self.last_commands
    }

    /// Rebuilds the retained tree in place, remapping springs onto the new node ids.
    pub fn rebuild(&mut self) {
        // Remap active springs by stable label rather than raw SlotMap order.
        let old_labels: Vec<(NodeId, String)> = self
            .arena
            .iter()
            .filter_map(|(id, node)| node.label.as_ref().map(|label| (id, label.clone())))
            .collect();
        // Focus follows the same labelled element across a rebuild, so typing into
        // a focused field survives the app's state updates.
        let focused_label = self.focused_label();
        if let Some(previous) = self.root {
            let _ = self.arena.remove_subtree(previous);
        }
        self.root = None;

        let viewport = self.viewport;
        let scale_factor = self.scale_factor;
        let hovered_label = self.hovered_label.clone();
        let pressed_label = self.pressed_label.clone();
        let clicks = self.clicks;
        let mut cx = Cx {
            arena: &mut self.arena,
            entities: &mut self.entities,
            keymap: &mut self.keymap,
            clipboard: &mut self.clipboard,
            text: Some(self.renderer.text_engine_mut()),
            focused_label: focused_label.clone(),
            hovered_label,
            pressed_label,
            clicks,
            viewport,
            scale_factor,
        };
        let el = self.app.view(&mut cx);
        if let Ok(root) = el.mount(&mut self.arena) {
            self.root = Some(root);
        }

        let mapping: Vec<(NodeId, NodeId)> = old_labels
            .into_iter()
            .filter_map(|(old_id, label)| {
                self.arena
                    .iter()
                    .find(|(_, node)| node.label.as_deref() == Some(label.as_str()))
                    .map(|(new_id, _)| (old_id, new_id))
            })
            .collect();
        self.motion.remap(&mapping);

        if let Some(label) = focused_label {
            let target = self
                .arena
                .iter()
                .find(|(_, node)| node.visible && node.label.as_deref() == Some(label.as_str()))
                .map(|(id, _)| id);
            let _ = zelo_core::set_focus(&mut self.arena, target);
        }

        self.needs_rebuild = false;
        self.needs_redraw = true;
    }

    /// Runs one full three-phase frame and presents into the pooled CPU surface.
    pub fn frame(&mut self, physical_width: u32, physical_height: u32) {
        // Phase 1 — input mutations: springs advance and pending commits rebuild.
        let was_animating = self
            .motion
            .tick(&mut self.arena, 1.0 / 120.0)
            .unwrap_or(false);
        let app_animating = {
            let focused_label = self.focused_label();
            let hovered_label = self.hovered_label.clone();
            let pressed_label = self.pressed_label.clone();
            let clicks = self.clicks;
            let mut cx = Cx {
                arena: &mut self.arena,
                entities: &mut self.entities,
                keymap: &mut self.keymap,
                clipboard: &mut self.clipboard,
                text: Some(self.renderer.text_engine_mut()),
                focused_label,
                hovered_label,
                pressed_label,
                clicks,
                viewport: self.viewport,
                scale_factor: self.scale_factor,
            };
            // App-owned springs animate here, at 120 Hz, and only rebuild while active.
            self.app.on_tick(1.0 / 120.0, &mut cx) == Update::Rebuild
        };
        let _ = self.apply(if app_animating {
            Update::Rebuild
        } else {
            Update::None
        });
        if self.needs_rebuild {
            self.rebuild();
        }
        let _ = self.entities.flush(&mut self.arena);

        // Phase 2 — layout flush.
        let _ = self.arena.transition_phase(FramePhase::LayoutFlush);
        if let Some(root) = self.root {
            let mut measure =
                EngineMeasure::new(self.renderer.text_engine_mut(), self.scale_factor);
            let _ = self.layout.compute_with_measure(
                &mut self.arena,
                root,
                self.viewport,
                &mut measure,
            );
        }

        // Phase 3 — strictly read-only paint emission.
        let _ = self.arena.transition_phase(FramePhase::PaintReadOnly);
        if self.last_surface_size != (physical_width, physical_height) {
            self.surface_valid = false;
            self.last_surface_size = (physical_width, physical_height);
        }
        self.renderer.resize(physical_width, physical_height);
        let mut list = self.paint.begin_frame(self.scale_factor);
        let root = self.root;
        let dirty = match root {
            Some(root) => emit_arena_regions(&self.arena, root, &mut list),
            None => DirtyRegions::new(),
        };
        if !self.surface_valid || !dirty.is_empty() {
            let _ = self.renderer.render(&list, &dirty, self.app.background());
            self.surface_valid = true;
        }
        self.last_commands = list.commands().len();
        self.last_dirty = dirty;

        // Back to the input phase before committing the painted frame.
        let _ = self.arena.transition_phase(FramePhase::InputMutation);
        let _ = self.arena.commit_paint();
        let _ = self.arena.clear_all_dirty();
        self.needs_redraw = was_animating || self.motion.is_active() || app_animating;
    }

    /// Folds a pointer or focus event into the runtime-owned interaction state.
    ///
    /// Returns `true` when the hover or press snapshot changed, so the app is
    /// rebuilt exactly when a control's state actually differs instead of on
    /// every pixel of pointer movement.
    fn sync_interaction(&mut self, event: &AppEvent) -> bool {
        match event {
            AppEvent::PointerMoved(position) => {
                let hovered = hover_label(&self.arena, *position);
                if hovered == self.hovered_label {
                    return false;
                }
                self.hovered_label = hovered;
                true
            }
            AppEvent::PointerDown { position, .. } => {
                let hovered = hover_label(&self.arena, *position);
                let now = std::time::Instant::now();
                self.clicks = match self.last_press {
                    Some((last, at, count))
                        if within_slop(last, *position)
                            && now.duration_since(at) <= DOUBLE_CLICK_WINDOW =>
                    {
                        (count + 1).min(3)
                    }
                    _ => 1,
                };
                self.last_press = Some((*position, now, self.clicks));
                let changed = hovered != self.hovered_label || self.pressed_label != hovered;
                self.hovered_label = hovered.clone();
                self.pressed_label = hovered;
                changed
            }
            AppEvent::PointerUp { .. } => self.pressed_label.take().is_some(),
            AppEvent::FocusChanged(false) => {
                let pressed = self.pressed_label.take().is_some();
                let hovered = self.hovered_label.take().is_some();
                pressed || hovered
            }
            _ => false,
        }
    }

    pub(crate) fn dispatch(&mut self, event: AppEvent) -> Update {
        let changed = self.sync_interaction(&event);
        let focused_label = self.focused_label();
        let hovered_label = self.hovered_label.clone();
        let pressed_label = self.pressed_label.clone();
        let clicks = self.clicks;
        let mut cx = Cx {
            arena: &mut self.arena,
            entities: &mut self.entities,
            keymap: &mut self.keymap,
            clipboard: &mut self.clipboard,
            text: Some(self.renderer.text_engine_mut()),
            focused_label,
            hovered_label,
            pressed_label,
            clicks,
            viewport: self.viewport,
            scale_factor: self.scale_factor,
        };
        let update = self.app.on_event(event, &mut cx);
        if changed { Update::Rebuild } else { update }
    }

    /// Dispatches an event and schedules the resulting rebuild.
    pub(crate) fn send(&mut self, event: AppEvent) -> bool {
        let update = self.dispatch(event);
        self.apply(update)
    }

    pub(crate) fn dispatch_action(&mut self, action: ActionId) -> Update {
        let focused_label = self.focused_label();
        let hovered_label = self.hovered_label.clone();
        let pressed_label = self.pressed_label.clone();
        let clicks = self.clicks;
        let mut cx = Cx {
            arena: &mut self.arena,
            entities: &mut self.entities,
            keymap: &mut self.keymap,
            clipboard: &mut self.clipboard,
            text: Some(self.renderer.text_engine_mut()),
            focused_label,
            hovered_label,
            pressed_label,
            clicks,
            viewport: self.viewport,
            scale_factor: self.scale_factor,
        };
        self.app.on_action(action, &mut cx)
    }

    pub(super) fn update_cursor(&mut self, position: Point) {
        let Some(root) = self.root else {
            self.cursor_icon = CursorIcon::Default;
            return;
        };
        let mut cursor = hit_test(&self.arena, root, position);
        let mut icon = CursorIcon::Default;
        while let Some(id) = cursor {
            let Some(node) = self.arena.get(id) else {
                break;
            };
            if node.role == SemanticRole::TextInput {
                icon = CursorIcon::Text;
                break;
            }
            if node.focusable {
                icon = CursorIcon::Pointer;
                break;
            }
            cursor = node.parent;
        }
        self.cursor_icon = icon;
    }

    pub(crate) fn apply(&mut self, update: Update) -> bool {
        if update == Update::Rebuild {
            self.needs_rebuild = true;
            self.needs_redraw = true;
            return true;
        }
        false
    }

    pub(crate) fn handle_key(&mut self, chord: KeyChord, pressed: bool) -> bool {
        if !pressed {
            let update = self.dispatch(AppEvent::KeyUp { key: chord });
            return self.apply(update);
        }
        let focus = self.arena.focused();
        if !self.keymap.is_empty()
            && let Some(action) = self.keymap.resolve(&self.arena, focus, chord)
        {
            let update = self.dispatch_action(action);
            return self.apply(update);
        }
        let update = self.dispatch(AppEvent::KeyDown { key: chord });
        self.apply(update)
    }
}

/// Label of the interactive control under `point`, if any.
fn hover_label(arena: &Arena, point: Point) -> Option<String> {
    hit_interactive(arena, point).map(|(label, _)| label)
}

/// True when `current` is close enough to `previous` to be a repeated click.
fn within_slop(previous: Point, current: Point) -> bool {
    (previous.x - current.x).abs() <= CLICK_SLOP && (previous.y - current.y).abs() <= CLICK_SLOP
}
