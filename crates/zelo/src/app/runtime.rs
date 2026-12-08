//! The owned runtime: arena, springs, layout, paint pipeline, and frame loop.

use zelo_core::{
    ActionId, Arena, EntityStore, FramePhase, Key, KeyChord, Keymap, MotionRegistry, NodeId,
    NodeKey, Point, Size,
};
use zelo_cpu::{CpuRenderer, EngineMeasure};
use zelo_paint::{DirtyRegions, PaintArena, Renderer, emit_arena};
use zelo_platform::{Clipboard, CursorIcon};

use super::interaction::{Interaction, cursor_at};
use super::keyboard;
use super::reconcile::{ReconcileStats, reconcile};
use super::{App, AppEvent, Cx, Update};

/// Longest step the frame loop simulates, so a stall never teleports an animation.
const MAX_DT: f32 = 1.0 / 30.0;
/// Step used by the first frame after a dormant window, instead of the wall-clock gap.
pub const RESUME_DT: f32 = 1.0 / 120.0;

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
    root_key: Option<NodeKey>,
    last_stats: ReconcileStats,
    interaction: Interaction,
    last_tick: Option<std::time::Instant>,
    needs_rebuild: bool,
    pub(super) needs_redraw: bool,
    pub(super) surface_valid: bool,
    last_surface_size: (u32, u32),
    pub(super) applied_title: Option<String>,
    last_dirty: DirtyRegions,
    last_commands: usize,
    pub(super) last_error: Option<String>,
}

impl<A: App> std::fmt::Debug for Runtime<A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Runtime")
            .field("nodes", &self.arena.len())
            .field("viewport", &self.viewport)
            .field("scale_factor", &self.scale_factor)
            .field("hovered_label", &self.interaction.hovered_label())
            .field("pressed_label", &self.interaction.pressed_label())
            .field("last_error", &self.last_error)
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
            root_key: None,
            last_stats: ReconcileStats::default(),
            interaction: Interaction::default(),
            last_tick: None,
            needs_rebuild: true,
            needs_redraw: true,
            surface_valid: false,
            last_surface_size: (0, 0),
            applied_title: None,
            last_dirty: DirtyRegions::new(),
            last_commands: 0,
            last_error: None,
        };
        runtime.rebuild();
        // Startup work runs once, after the first view is mounted.
        runtime.with_cx(|app, cx| app.init(cx));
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

    /// Stable key of the root element, assigned on the last rebuild.
    #[must_use]
    pub fn root_key(&self) -> Option<NodeKey> {
        self.root_key
    }

    /// What the last rebuild reused, inserted, removed, and dirtied.
    #[must_use]
    pub fn last_reconcile_stats(&self) -> ReconcileStats {
        self.last_stats
    }

    /// Stable key of the node holding keyboard focus, kept across rebuilds.
    #[must_use]
    pub fn focused_key(&self) -> Option<NodeKey> {
        let focused = self.arena.focused()?;
        self.arena.get(focused).and_then(|node| node.key)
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
        self.interaction.hovered_label()
    }

    /// Stable key of the interactive control under the pointer.
    ///
    /// Two controls labelled `"+"` keep distinct keys, so an app can style the
    /// one the pointer is really over instead of both.
    #[must_use]
    pub fn hovered_key(&self) -> Option<NodeKey> {
        self.interaction.hovered().map(|target| target.key)
    }

    /// Label of the interactive control the pointer pressed, tracked by the runtime.
    #[must_use]
    pub fn pressed_label(&self) -> Option<&str> {
        self.interaction.pressed_label()
    }

    /// Stable key of the interactive control the pointer pressed.
    #[must_use]
    pub fn pressed_key(&self) -> Option<NodeKey> {
        self.interaction.pressed().map(|target| target.key)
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
        let cleared = self.arena.clear_all_dirty();
        let _ = self.note("clear_dirty", cleared);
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

    /// First pipeline error of the last frame, if any.
    ///
    /// Mount, layout, paint, and phase failures used to be discarded, so a failed
    /// frame looked exactly like a blank window. They are recorded here instead.
    #[must_use]
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Records a swallowed pipeline error so a failed frame never looks blank.
    fn note<T, E: std::fmt::Display>(
        &mut self,
        what: &'static str,
        result: Result<T, E>,
    ) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(error) => {
                self.last_error = Some(format!("{what}: {error}"));
                None
            }
        }
    }

    /// Moves to `next`, recording a phase-lock violation instead of ignoring it.
    fn enter_phase(&mut self, next: FramePhase) {
        let result = self.arena.transition_phase(next);
        debug_assert!(result.is_ok(), "frame phase lock violated: {result:?}");
        if let Err(error) = result {
            self.last_error = Some(format!("transition_phase: {error}"));
        }
    }

    /// Rebuilds the retained tree in place, reconciling the view by key.
    ///
    /// Matching the new view against the live nodes keeps every `NodeId` that
    /// still exists, so springs, scoped subscriptions, and keyboard focus stay
    /// bound to the same node and only changed properties are dirtied.
    pub fn rebuild(&mut self) {
        // Focus and motion follow the same keyed element across the rebuild.
        let focused_key = self.focused_key();
        let el = self.with_cx(|app, cx| app.view(cx));
        let plan = el.into_plan();
        self.root_key = Some(plan.key);

        match self.root {
            Some(root) => {
                let reconciled = reconcile(&mut self.arena, root, plan);
                if let Some(stats) = self.note("reconcile", reconciled) {
                    self.last_stats = stats;
                }
            }
            None => {
                let before = self.arena.len();
                let mounted = plan.mount(&mut self.arena);
                if let Some(root) = self.note("mount", mounted) {
                    self.root = Some(root);
                    self.last_stats = ReconcileStats {
                        inserted: self.arena.len().saturating_sub(before),
                        ..ReconcileStats::default()
                    };
                }
            }
        }

        if let Some(key) = focused_key {
            let target = self
                .arena
                .iter()
                .find(|(_, node)| node.visible && node.key == Some(key))
                .map(|(id, _)| id);
            let focused = zelo_core::set_focus(&mut self.arena, target);
            let _ = self.note("set_focus", focused);
        }

        self.needs_rebuild = false;
        self.needs_redraw = true;
    }

    /// Runs one frame at the real elapsed time since the previous one.
    ///
    /// The step is clamped to `[0, 1/30]` s, so a stalled or sleeping window
    /// resumes slowly instead of teleporting its springs, and the first frame
    /// after an idle stretch uses a fixed step rather than the wall-clock gap.
    pub fn frame(&mut self, physical_width: u32, physical_height: u32) {
        let now = std::time::Instant::now();
        let dt = self.last_tick.map_or(RESUME_DT, |last| {
            now.duration_since(last).as_secs_f32().clamp(0.0, MAX_DT)
        });
        self.last_tick = Some(now);
        self.frame_with_dt(physical_width, physical_height, dt);
        if !self.needs_redraw {
            // Waking from idle starts a fresh step instead of a catch-up jump.
            self.last_tick = None;
        }
    }

    /// Runs one full three-phase frame with an explicit virtual time step.
    ///
    /// The headless harness calls this with a fixed `1.0 / 120.0` step so a
    /// scripted run is deterministic, while a real window passes the measured
    /// elapsed time through [`Runtime::frame`].
    pub fn frame_with_dt(&mut self, physical_width: u32, physical_height: u32, dt_secs: f32) {
        let dt = if dt_secs.is_finite() {
            dt_secs.clamp(0.0, MAX_DT)
        } else {
            RESUME_DT
        };
        self.last_error = None;

        // Phase 1 — input mutations: springs advance and pending commits rebuild.
        let ticked = self.motion.tick(&mut self.arena, dt);
        let was_animating = self.note("motion.tick", ticked).unwrap_or(false);
        let app_animating = {
            // App-owned springs animate here with the same step, and only while active.
            self.with_cx(|app, cx| app.on_tick(dt, cx)) == Update::Rebuild
        };
        let applied = self.apply(if app_animating {
            Update::Rebuild
        } else {
            Update::None
        });
        let _ = applied;
        if self.needs_rebuild {
            self.rebuild();
        }
        let flushed = self.entities.flush(&mut self.arena);
        let _ = self.note("entity flush", flushed);

        // Phase 2 — layout flush.
        self.enter_phase(FramePhase::LayoutFlush);
        if let Some(root) = self.root {
            let mut measure =
                EngineMeasure::new(self.renderer.text_engine_mut(), self.scale_factor);
            let laid_out = self.layout.compute_with_measure(
                &mut self.arena,
                root,
                self.viewport,
                &mut measure,
            );
            let _ = self.note("layout", laid_out);
        }

        // Phase 3 — strictly read-only paint emission.
        self.enter_phase(FramePhase::PaintReadOnly);
        if self.last_surface_size != (physical_width, physical_height) {
            self.surface_valid = false;
            self.last_surface_size = (physical_width, physical_height);
        }
        self.renderer.resize(physical_width, physical_height);
        // The paint list borrows the bump arena for its whole life, so everything
        // that touches the rest of the runtime is collected and replayed after it.
        let mut render_error = None;
        self.last_dirty.clear();
        let commands = {
            let mut list = self.paint.begin_frame(self.scale_factor);
            if let Some(root) = self.root {
                emit_arena(&self.arena, root, &mut list, &mut self.last_dirty);
                self.last_dirty.coalesce();
            }
            if !self.surface_valid || !self.last_dirty.is_empty() {
                if let Err(error) =
                    self.renderer
                        .render(&list, &self.last_dirty, self.app.background())
                {
                    render_error = Some(format!("render: {error}"));
                }
                self.surface_valid = true;
            }
            list.commands().len()
        };
        self.last_commands = commands;
        if let Some(error) = render_error {
            self.last_error = Some(error);
        }

        // Back to the input phase before committing the painted frame.
        self.enter_phase(FramePhase::InputMutation);
        let committed = self.arena.commit_paint();
        let _ = self.note("commit_paint", committed);
        let cleared = self.arena.clear_all_dirty();
        let _ = self.note("clear_all_dirty", cleared);
        self.needs_redraw = was_animating || self.motion.is_active() || app_animating;
    }

    /// Folds a pointer or focus event into the runtime-owned interaction state.
    ///
    /// Returns `true` when the hover or press snapshot changed, so the app is
    /// rebuilt exactly when a control's state actually differs instead of on
    /// every pixel of pointer movement.
    fn sync_interaction(&mut self, event: &AppEvent) -> bool {
        self.interaction.sync(&self.arena, event)
    }

    pub(crate) fn dispatch(&mut self, event: AppEvent) -> Update {
        let changed = self.sync_interaction(&event);
        let update = self.with_cx(|app, cx| app.on_event(event, cx));
        if changed { Update::Rebuild } else { update }
    }

    /// Dispatches an event and schedules the resulting rebuild.
    pub(crate) fn send(&mut self, event: AppEvent) -> bool {
        let update = self.dispatch(event);
        self.apply(update)
    }

    pub(crate) fn dispatch_action(&mut self, action: ActionId) -> Update {
        self.with_cx(|app, cx| app.on_action(action, cx))
    }

    /// Builds a borrowed [`Cx`] and runs `f` against the app and the context.
    fn with_cx<R>(&mut self, f: impl FnOnce(&mut A, &mut Cx<'_>) -> R) -> R {
        let focused_label = self.focused_label();
        let focused_key = self.focused_key();
        let mut cx = Cx {
            arena: &mut self.arena,
            entities: &mut self.entities,
            keymap: &mut self.keymap,
            clipboard: &mut self.clipboard,
            text: Some(self.renderer.text_engine_mut()),
            focused_label,
            focused_key,
            hovered_label: self.interaction.hovered_label().map(str::to_owned),
            hovered_key: self.interaction.hovered().map(|target| target.key),
            pressed_label: self.interaction.pressed_label().map(str::to_owned),
            pressed_key: self.interaction.pressed().map(|target| target.key),
            clicks: self.interaction.clicks(),
            viewport: self.viewport,
            scale_factor: self.scale_factor,
        };
        f(&mut self.app, &mut cx)
    }

    pub(super) fn update_cursor(&mut self, position: Point) {
        self.cursor_icon = match self.root {
            Some(root) => cursor_at(&self.arena, root, position),
            None => CursorIcon::Default,
        };
    }

    pub(crate) fn apply(&mut self, update: Update) -> bool {
        if update == Update::Rebuild {
            self.needs_rebuild = true;
            self.needs_redraw = true;
            return true;
        }
        false
    }

    /// Handles a key press or release, including focus traversal and activation.
    ///
    /// `Tab`/`Shift+Tab` traverse focus here, so an app never hand-wires focus
    /// cycling, and `Enter`/`Space` run the same activation path as assistive
    /// technology instead of reaching the app as a raw key event.
    pub(crate) fn handle_key(&mut self, chord: KeyChord, pressed: bool) -> bool {
        if !pressed {
            let update = self.dispatch(AppEvent::KeyUp { key: chord });
            return self.apply(update);
        }
        if chord.key == Key::Tab {
            return self.traverse_focus(chord.modifiers.shift);
        }
        if let Some(target) = keyboard::activation_target(&self.arena, chord) {
            return self.activate_node(target);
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

    /// Moves focus by one Tab stop, trapping it inside an open dialog.
    fn traverse_focus(&mut self, reverse: bool) -> bool {
        let moved = keyboard::traverse(&mut self.arena, reverse);
        if moved {
            self.needs_rebuild = true;
            self.needs_redraw = true;
        }
        moved
    }

    /// Runs the one activation path shared by `Enter`/`Space` and AccessKit.
    ///
    /// A disabled, invisible, or unkeyed node is never activated, so a screen
    /// reader and the keyboard both leave an inert control alone.
    pub(crate) fn activate_node(&mut self, node: NodeId) -> bool {
        let Some(target) = self.arena.get(node) else {
            return false;
        };
        if target.disabled || !target.visible {
            return false;
        }
        let Some(key) = target.key else {
            return false;
        };
        let label = target.label.clone();
        let update = self.dispatch(AppEvent::Activate { node, key, label });
        self.apply(update)
    }
}
