//! Ergonomic application runtime owning the whole Zelo stack and frame loop.

use accesskit::ActionRequest;
use zelo_core::{
    ActionId, AlignItems, Arena, Color, DirtyFlags, EntityStore, FramePhase, KeyChord, Keymap,
    LayoutEngine, MotionRegistry, NodeId, Point, SemanticRole, Size, hit_test,
};
use zelo_cpu::{CpuRenderer, EngineMeasure};
use zelo_kit::El;
use zelo_paint::{DirtyRegions, PaintArena, Renderer, emit_arena_regions};
use zelo_platform::{
    Clipboard, CursorIcon, PlatformApp, PlatformError, PlatformEvent, PointerButton, WindowOptions,
    run_winit_app,
};

/// What the runtime should do after an event was handled.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Update {
    /// Nothing changed; keep the current frame.
    #[default]
    None,
    /// State changed; rebuild `App::view` before the next frame.
    Rebuild,
}

/// Input and lifecycle events delivered to [`App::on_event`].
#[derive(Debug, Clone, PartialEq)]
pub enum AppEvent {
    Resized {
        size: Size,
        scale_factor: f32,
    },
    PointerMoved(Point),
    PointerDown {
        button: PointerButton,
        position: Point,
    },
    PointerUp {
        button: PointerButton,
        position: Point,
    },
    Scroll {
        delta_x: f32,
        delta_y: f32,
    },
    KeyDown {
        key: KeyChord,
    },
    KeyUp {
        key: KeyChord,
    },
    Text(String),
    ImePreedit {
        cursor: Option<(usize, usize)>,
    },
    FocusChanged(bool),
    /// An assistive technology activated this node.
    AccessClick {
        node: NodeId,
    },
}

/// Borrowed access to the retained state available while building a view.
#[derive(Debug)]
pub struct Cx<'a> {
    pub arena: &'a mut Arena,
    pub entities: &'a mut EntityStore,
    pub keymap: &'a mut Keymap,
    pub clipboard: &'a mut Clipboard,
    pub viewport: Size,
    pub scale_factor: f32,
}

impl Cx<'_> {
    /// Pointer position in logical pixels is owned by the app; this reports the viewport size.
    #[must_use]
    pub fn viewport_rect(&self) -> zelo_core::Rect {
        zelo_core::Rect::new(0.0, 0.0, self.viewport.width, self.viewport.height)
    }
}

/// A Zelo application: a retained view builder plus an event/action reducer.
pub trait App: Sized + 'static {
    /// Builds (or rebuilds) the retained view tree for the current state.
    fn view(&mut self, cx: &mut Cx<'_>) -> El;

    /// Handles an input event.
    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update;

    /// Handles an action resolved from the keymap or an assistive technology.
    fn on_action(&mut self, action: ActionId, cx: &mut Cx<'_>) -> Update {
        let _ = (action, cx);
        Update::None
    }

    /// Cleared colour for the framebuffer.
    fn background(&self) -> Color {
        Color::rgb(16, 17, 20)
    }

    /// Window title shown by the platform adapter when it changes.
    fn title(&self) -> Option<String> {
        None
    }
}

/// Owns the arena, entities, keymap, springs, layout, paint arena, and CPU renderer.
///
/// The runtime drives the strict three-phase loop for you: input mutations run in
/// `InputMutation`, layout flushes in `LayoutFlush`, and paint is strictly read-only.
pub struct Runtime<A: App> {
    app: A,
    arena: Arena,
    entities: EntityStore,
    keymap: Keymap,
    motion: MotionRegistry,
    layout: LayoutEngine,
    paint: PaintArena,
    renderer: CpuRenderer,
    clipboard: Clipboard,
    cursor_icon: CursorIcon,
    viewport: Size,
    scale_factor: f32,
    root: Option<NodeId>,
    needs_rebuild: bool,
    needs_redraw: bool,
    surface_valid: bool,
    last_surface_size: (u32, u32),
    applied_title: Option<String>,
    last_dirty: DirtyRegions,
    last_commands: usize,
}

impl<A: App> std::fmt::Debug for Runtime<A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Runtime")
            .field("nodes", &self.arena.len())
            .field("viewport", &self.viewport)
            .field("scale_factor", &self.scale_factor)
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
            layout: LayoutEngine::new(),
            paint: PaintArena::new(),
            renderer,
            clipboard: Clipboard::new(),
            cursor_icon: CursorIcon::Default,
            viewport,
            scale_factor,
            root: None,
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
        let focused_label = self
            .arena
            .focused()
            .and_then(|focused| self.arena.get(focused))
            .and_then(|node| node.label.clone());
        if let Some(previous) = self.root {
            let _ = self.arena.remove_subtree(previous);
        }
        self.root = None;

        let viewport = self.viewport;
        let scale_factor = self.scale_factor;
        let mut cx = Cx {
            arena: &mut self.arena,
            entities: &mut self.entities,
            keymap: &mut self.keymap,
            clipboard: &mut self.clipboard,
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
        self.needs_redraw = was_animating || self.motion.is_active();
    }

    pub(crate) fn dispatch(&mut self, event: AppEvent) -> Update {
        let mut cx = Cx {
            arena: &mut self.arena,
            entities: &mut self.entities,
            keymap: &mut self.keymap,
            clipboard: &mut self.clipboard,
            viewport: self.viewport,
            scale_factor: self.scale_factor,
        };
        self.app.on_event(event, &mut cx)
    }

    /// Dispatches an event and schedules the resulting rebuild.
    pub(crate) fn send(&mut self, event: AppEvent) -> bool {
        let update = self.dispatch(event);
        self.apply(update)
    }

    pub(crate) fn dispatch_action(&mut self, action: ActionId) -> Update {
        let mut cx = Cx {
            arena: &mut self.arena,
            entities: &mut self.entities,
            keymap: &mut self.keymap,
            clipboard: &mut self.clipboard,
            viewport: self.viewport,
            scale_factor: self.scale_factor,
        };
        self.app.on_action(action, &mut cx)
    }

    fn update_cursor(&mut self, position: Point) {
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

impl<A: App> PlatformApp for Runtime<A> {
    fn on_event(&mut self, event: PlatformEvent) -> bool {
        let handled = match event {
            PlatformEvent::Resized { size, scale_factor } => {
                self.viewport = size;
                self.scale_factor = scale_factor;
                self.needs_redraw = true;
                let update = self.dispatch(AppEvent::Resized { size, scale_factor });
                let _ = self.apply(update);
                true
            }
            PlatformEvent::LiveResizeChanged(_) => false,
            PlatformEvent::PointerMoved(position) => {
                self.update_cursor(position);
                let update = self.dispatch(AppEvent::PointerMoved(position));
                self.apply(update)
            }
            PlatformEvent::PointerDown { button, position } => {
                let update = self.dispatch(AppEvent::PointerDown { button, position });
                self.apply(update)
            }
            PlatformEvent::PointerUp { button, position } => {
                let update = self.dispatch(AppEvent::PointerUp { button, position });
                self.apply(update)
            }
            PlatformEvent::Scroll { delta_x, delta_y } => {
                let update = self.dispatch(AppEvent::Scroll { delta_x, delta_y });
                self.apply(update)
            }
            PlatformEvent::KeyDown {
                key,
                modifiers,
                repeat: _,
            } => self.handle_key(KeyChord::with_modifiers(key, modifiers), true),
            PlatformEvent::KeyUp { key, modifiers } => {
                self.handle_key(KeyChord::with_modifiers(key, modifiers), false)
            }
            PlatformEvent::ImePreedit { cursor, .. } => {
                let update = self.dispatch(AppEvent::ImePreedit { cursor });
                self.apply(update)
            }
            PlatformEvent::TextCommitted(text) => {
                let update = self.dispatch(AppEvent::Text(text));
                self.apply(update)
            }
            PlatformEvent::FocusChanged(focused) => {
                let update = self.dispatch(AppEvent::FocusChanged(focused));
                self.apply(update)
            }
            PlatformEvent::CloseRequested => false,
        };
        handled || self.needs_redraw || self.motion.is_active()
    }

    fn render(&mut self, physical_width: u32, physical_height: u32, scale_factor: f32) -> &[u8] {
        self.scale_factor = scale_factor;
        self.frame(physical_width, physical_height);
        self.renderer.surface().pixels()
    }

    fn take_title_update(&mut self) -> Option<String> {
        let title = self.app.title()?;
        if self.applied_title.as_ref() == Some(&title) {
            return None;
        }
        self.applied_title = Some(title.clone());
        Some(title)
    }

    fn cursor_icon(&self) -> CursorIcon {
        self.cursor_icon
    }

    fn wants_animation(&self) -> bool {
        self.motion.is_active() || !self.arena.iter().all(|(_, node)| node.dirty.is_empty())
    }

    fn access_tree(&self, scale_factor: f32) -> Option<accesskit::TreeUpdate> {
        let root = self.root?;
        Some(zelo_paint::access::build_tree_update(
            &self.arena,
            root,
            scale_factor,
            self.arena.focused(),
        ))
    }

    fn on_access_action(&mut self, request: ActionRequest) -> bool {
        if request.action != accesskit::Action::Click {
            return false;
        }
        let node = NodeId::from_raw(request.target_node.0);
        if self.arena.get(node).is_none() {
            return false;
        }
        let update = self.dispatch(AppEvent::AccessClick { node });
        self.apply(update)
    }
}

#[cfg(test)]
mod tests;

/// Convenience helpers used by apps that want the same defaults as the gallery.
#[must_use]
pub fn centered_row() -> El {
    El::row().align(AlignItems::Center)
}

/// Runs `app` in a native window, owning the whole Zelo stack.
pub fn run<A: App>(options: WindowOptions, app: A) -> Result<(), PlatformError> {
    let runtime = Runtime::new(app, options.size);
    run_winit_app(options, runtime)
}

/// Marks `node` as needing layout on the next frame.
pub fn invalidate_layout(arena: &mut Arena, node: NodeId) -> Result<(), zelo_core::PhaseError> {
    arena.mark_dirty(node, DirtyFlags::LAYOUT)
}
