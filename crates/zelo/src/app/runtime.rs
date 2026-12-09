//! The owned runtime: arena, springs, layout, paint pipeline, and frame loop.

#[cfg(not(target_arch = "wasm32"))]
type ClockInstant = std::time::Instant;
#[cfg(target_arch = "wasm32")]
type ClockInstant = web_time::Instant;

use zelo_core::{Arena, FramePhase, Keymap, MotionRegistry, NodeId, NodeKey, Size};
use zelo_cpu::{CpuRenderer, EngineMeasure, RenderBackend};
use zelo_paint::{DirtyRegions, PaintArena, emit_arena_with_interaction};
use zelo_platform::{Clipboard, CursorIcon};

use super::interaction::Interaction;
use super::reconcile::{ReconcileStats, reconcile};
use super::timers::TimerQueue;
use super::wakeup::WakeupQueue;
use super::{App, Update, WakeupSender};

/// Longest step the frame loop simulates, so a stall never teleports an animation.
const MAX_DT: f32 = 1.0 / 30.0;
/// Step used by the first frame after a dormant window, instead of the wall-clock gap.
pub const RESUME_DT: f32 = 1.0 / 120.0;

/// Interaction reads registered while a view ran, per control.
///
/// Aggregate snapshot reads (`hovered_label()`, …) mark the whole view
/// global; `state_of(label)` / `state_of_key(key)` register only that
/// control. The hover/press/focus fast path then skips the rebuild when
/// the *changed* control was never read — a view may freely mix
/// state-reading controls with declarative ones.
#[derive(Debug, Clone, Default)]
pub(super) struct InteractionReads {
    /// An aggregate pointer-channel read (`hovered_label()`, `clicks()`, …):
    /// its result depends on the pointer target, so hover/press changes
    /// must rebuild — focus changes on unread controls stay free.
    point: bool,
    /// A focus-following read (`scroll_focused_into_view`): its result
    /// depends on *which* control holds focus, so any focus change must
    /// rebuild — but hover/press changes on unread controls stay free.
    focus: bool,
    labels: Vec<String>,
    keys: Vec<NodeKey>,
}

impl InteractionReads {
    pub(super) fn mark_point(&mut self) {
        self.point = true;
    }

    pub(super) fn mark_focus(&mut self) {
        self.focus = true;
    }

    pub(super) fn mark_label(&mut self, label: &str) {
        if !self.labels.iter().any(|existing| existing == label) {
            self.labels.push(label.to_owned());
        }
    }

    pub(super) fn mark_key(&mut self, key: NodeKey) {
        if !self.keys.contains(&key) {
            self.keys.push(key);
        }
    }

    /// True when a control identified by key/label was read (or the view
    /// read interaction state wholesale).
    pub(super) fn covers(&self, key: Option<&NodeKey>, label: Option<&str>) -> bool {
        self.point || self.reads_control(key, label)
    }

    /// Like [`Self::covers`], plus focus-following reads: a focus change
    /// anywhere must rebuild so the follower can scroll the new holder
    /// into view.
    pub(super) fn covers_focus(&self, key: Option<&NodeKey>, label: Option<&str>) -> bool {
        self.focus || self.reads_control(key, label)
    }

    fn reads_control(&self, key: Option<&NodeKey>, label: Option<&str>) -> bool {
        key.is_some_and(|key| self.keys.contains(key))
            || label.is_some_and(|label| self.labels.iter().any(|read| read == label))
    }
}

/// Owns the arena, keymap, springs, layout, paint arena, and CPU renderer.
///
/// The runtime drives the strict three-phase loop for you: input mutations run in
/// `InputMutation`, layout flushes in `LayoutFlush`, and paint is strictly
/// read-only. It also owns pointer interaction, so hover, press, and focus come
/// from `Cx::state_of` instead of per-app bookkeeping.
pub struct Runtime<A: App, R: RenderBackend = CpuRenderer> {
    pub(super) app: A,
    pub(super) arena: Arena,
    pub(super) keymap: Keymap,
    pub(super) motion: MotionRegistry,
    layout: zelo_core::LayoutEngine,
    paint: PaintArena,
    pub(super) renderer: R,
    pub(super) clipboard: Clipboard,
    pub(super) cursor_icon: CursorIcon,
    pub(super) wakeups: WakeupQueue,
    pub(super) timers: TimerQueue,
    pub(super) viewport: Size,
    pub(super) scale_factor: f32,
    pub(super) root: Option<NodeId>,
    root_key: Option<NodeKey>,
    last_stats: ReconcileStats,
    pub(super) interaction: Interaction,
    pub(super) last_tick: Option<ClockInstant>,
    pub(super) needs_rebuild: bool,
    pub(super) needs_redraw: bool,
    pub(super) surface_valid: bool,
    last_surface_size: (u32, u32),
    pub(super) applied_title: Option<String>,
    last_dirty: DirtyRegions,
    last_commands: usize,
    pub(super) last_error: Option<String>,
    /// Set by `Cx` accessors while a view runs; captured into `view_reads`
    /// after each rebuild. A hover/press/focus transition on a control the
    /// last view never read skips `view`+reconcile and only repaints the
    /// affected nodes (declarative interaction styles resolve at emission).
    pub(super) interaction_read: std::cell::RefCell<InteractionReads>,
    pub(super) view_reads: InteractionReads,
    /// `(viewport, scale, layout_epoch)` of the last completed layout, for
    /// skipping Phase 2 when nothing that could change geometry did.
    last_layout: Option<(Size, f32, u64)>,
}

impl<A: App, R: RenderBackend> std::fmt::Debug for Runtime<A, R> {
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

impl<A: App> Runtime<A, CpuRenderer> {
    /// Default-backend constructor: the CPU rasterizer at the viewport size.
    #[must_use]
    pub fn new(app: A, viewport: Size) -> Self {
        let scale_factor = 1.0;
        let renderer = CpuRenderer::new(
            (viewport.width * scale_factor).round().max(1.0) as u32,
            (viewport.height * scale_factor).round().max(1.0) as u32,
        );
        Self::with_backend(app, viewport, renderer)
    }
}

impl<A: App, R: RenderBackend> Runtime<A, R> {
    /// Constructor for a caller-supplied backend instance.
    #[must_use]
    pub fn with_backend(app: A, viewport: Size, renderer: R) -> Self {
        let scale_factor = 1.0;
        let mut runtime = Self {
            app,
            arena: Arena::new(),
            keymap: Keymap::new(),
            motion: MotionRegistry::new(),
            layout: zelo_core::LayoutEngine::new(),
            paint: PaintArena::new(),
            renderer,
            clipboard: Clipboard::new(),
            cursor_icon: CursorIcon::Default,
            wakeups: WakeupQueue::new(),
            timers: TimerQueue::new(),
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
            interaction_read: std::cell::RefCell::new(InteractionReads::default()),
            view_reads: InteractionReads::default(),
            last_layout: None,
        };
        // The bundled-font feature makes this backend register Inter (a
        // no-op otherwise), so a frontend that enables the feature gets
        // identical shaping on every OS before the first view mounts.
        runtime.renderer.use_bundled_font();
        // Runtime-detected primary modifier (Cmd in a Mac browser, where
        // the compile-time const says Ctrl) must land before init binds
        // any primary() shortcuts.
        runtime
            .keymap
            .set_primary(zelo_platform::primary_modifier());
        // Startup work runs once before the first view mounts so keybindings
        // initialized here are visible on frame 1.
        runtime.with_cx(|app, cx| app.init(cx));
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

    /// Cloneable, `Send + Sync` wakeup handle for background threads or async tasks.
    #[must_use]
    pub fn wakeup_sender(&self) -> WakeupSender {
        self.wakeups.sender()
    }

    /// Drains any queued worker messages and dispatches them to [`App::on_message`].
    pub(crate) fn drain_wakeups(&mut self) -> bool {
        let mut changed = false;
        for message in self.wakeups.drain() {
            let update = self.with_cx(|app, cx| app.on_message(message, cx));
            changed |= self.apply(update);
        }
        changed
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
    ///
    /// The viewport is an input to `view()` (`cx.viewport`), so a changed size
    /// or scale must rebuild the tree, not merely repaint it: otherwise a
    /// resize leaves the old-width layout clipped into the new surface.
    pub fn set_viewport(&mut self, size: Size, scale_factor: f32) {
        let scale_factor = scale_factor.max(1.0);
        if size != self.viewport || scale_factor != self.scale_factor {
            self.needs_rebuild = true;
        }
        self.viewport = size;
        self.scale_factor = scale_factor;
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

    /// Registers the bundled deterministic font on the backend (headless
    /// verification calls this via `HarnessTarget::register_bundled_font`).
    pub fn use_bundled_font(&mut self) {
        self.renderer.use_bundled_font();
    }

    #[must_use]
    pub fn renderer(&self) -> &R {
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

    /// Rebuilds the retained tree in place, reconciling the view by key.
    ///
    /// Matching the new view against the live nodes keeps every `NodeId` that
    /// still exists, so springs and keyboard focus stay
    /// bound to the same node and only changed properties are dirtied.
    pub fn rebuild(&mut self) {
        // Focus and motion follow the same keyed element across the rebuild.
        let focused_key = self.focused_key();
        *self.interaction_read.borrow_mut() = InteractionReads::default();
        let el = self.with_cx(|app, cx| app.view(cx));
        self.view_reads = self.interaction_read.borrow().clone();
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
            // Fast path: the previously focused node usually survives the
            // rebuild in place — check it before scanning the whole arena.
            let current = self.arena.focused().filter(|id| {
                self.arena.get(*id).is_some_and(|node| {
                    node.visible && node.focusable && !node.disabled && node.key == Some(key)
                })
            });
            let target = current.or_else(|| {
                self.arena
                    .iter()
                    .find(|(_, node)| {
                        node.visible && node.focusable && !node.disabled && node.key == Some(key)
                    })
                    .map(|(id, _)| id)
            });
            let focused = zelo_core::set_focus(&mut self.arena, target);
            let _ = self.note("set_focus", focused);
        }
        self.interaction.prune(&self.arena);

        self.needs_rebuild = false;
        self.needs_redraw = true;
    }

    /// Runs one frame at the real elapsed time since the previous one.
    ///
    /// The step is clamped to `[0, 1/30]` s, so a stalled or sleeping window
    /// resumes slowly instead of teleporting its springs, and the first frame
    /// after an idle stretch uses a fixed step rather than the wall-clock gap.
    pub fn frame(&mut self, physical_width: u32, physical_height: u32) {
        let now = ClockInstant::now();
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

        // Phase 1 — input mutations: worker wakeups, springs, and pending rebuilds.
        let _ = self.drain_wakeups();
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
        // Phase 2 — layout flush. Skipped entirely when viewport, scale and
        // the arena layout epoch are all unchanged since the last compute:
        // nothing that could move a node did (font registration happens
        // before the first frame in every supported frontend).
        self.enter_phase(FramePhase::LayoutFlush);
        if let Some(root) = self.root {
            let epoch = self.arena.layout_epoch();
            let fresh = self.last_layout == Some((self.viewport, self.scale_factor, epoch));
            if !fresh {
                let mut measure = EngineMeasure::new(
                    self.renderer.resources().text_engine_mut(),
                    self.scale_factor,
                );
                let laid_out = self.layout.compute_with_measure(
                    &mut self.arena,
                    root,
                    self.viewport,
                    &mut measure,
                );
                let _ = self.note("layout", laid_out);
                self.last_layout = Some((self.viewport, self.scale_factor, epoch));
            }
        }

        // Phase 3 — strictly read-only paint emission.
        self.enter_phase(FramePhase::PaintReadOnly);
        let size_changed = self.last_surface_size != (physical_width, physical_height);
        if size_changed {
            self.surface_valid = false;
            self.last_surface_size = (physical_width, physical_height);
        }
        self.renderer
            .resize_surface(physical_width, physical_height);
        // The paint list borrows the bump arena for its whole life, so everything
        // that touches the rest of the runtime is collected and replayed after it.
        let mut render_error = None;
        self.last_dirty.clear();
        // Idle fast path: a valid surface at the same size with nothing
        // wanting a frame (no animation, no due work, no dirty nodes —
        // checked after this frame's flush/layout) skips the full-tree
        // emit walk entirely instead of bump-copying every text run only
        // to discard the command list.
        let quiescent = self.surface_valid && !size_changed && !self.wants_frame();
        let commands = if quiescent {
            0
        } else {
            let mut list = self.paint.begin_frame(self.scale_factor);
            if let Some(root) = self.root {
                let hovered = self.interaction.hovered().map(|target| target.node);
                let pressed = self.interaction.pressed().map(|target| target.node);
                emit_arena_with_interaction(
                    &self.arena,
                    root,
                    &mut list,
                    &mut self.last_dirty,
                    hovered,
                    pressed,
                );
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
}
