//! The owned runtime: arena, springs, layout, paint pipeline, and frame loop.

mod anchors;
mod diagnostics;
mod focus_restore;
mod fonts;
mod frame;
mod messages;

#[cfg(not(target_arch = "wasm32"))]
type ClockInstant = std::time::Instant;
#[cfg(target_arch = "wasm32")]
type ClockInstant = web_time::Instant;

use zelo_core::{Arena, Keymap, MotionRegistry, NodeId, NodeKey, Size};
use zelo_cpu::{CpuRenderer, RenderBackend};
use zelo_paint::{DirtyRegions, PaintArena};
use zelo_platform::{Clipboard, CursorIcon};

use super::interaction::Interaction;
use super::reconcile::{ReconcileStats, reconcile_sensitive};
use super::timers::TimerQueue;
use super::wakeup::WakeupQueue;
use super::{App, WakeupSender};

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
    /// Latest OS accessibility-display snapshot (Phase 7/J7).
    pub(super) display: zelo_platform::DisplaySettings,
    /// Latest OS appearance from `ThemeChanged`; dark until reported (B1).
    pub(super) os_dark: bool,
    /// Caret-blink state (Phase 7/J8): visibility phase, generation of
    /// the pending toggle, its timer id, and the last focused node the
    /// blink was armed for.
    pub(super) caret_visible: bool,
    pub(super) caret_gen: u64,
    pub(super) caret_timer: Option<super::timers::TimerId>,
    pub(super) caret_focus: Option<NodeId>,
    /// Window (OS) focus; blink pauses while inactive (Phase 7/J8).
    pub(super) window_focused: bool,
    pub(super) wakeups: WakeupQueue,
    pub(super) timers: TimerQueue,
    /// Wakeup-drop count already reported (deduped reporting, T23c).
    wakeup_drops_seen: usize,
    /// Set via `Cx::cancel_close` while a close dispatch is in flight.
    pub(super) close_vetoed: bool,
    /// Terminal background-delivery gate, set by `Runtime::shutdown`.
    pub(super) shut_down: bool,
    pub(super) viewport: Size,
    pub(super) scale_factor: f32,
    pub(super) root: Option<NodeId>,
    root_key: Option<NodeKey>,
    last_stats: ReconcileStats,
    pub(super) interaction: Interaction,
    pub(super) last_tick: Option<ClockInstant>,
    /// Deterministic runtime clock (sum of `frame_with_dt` steps), the
    /// single time source for interaction click counting (T8).
    pub(super) virtual_elapsed: std::time::Duration,
    pub(super) needs_rebuild: bool,
    pub(super) needs_redraw: bool,
    /// Debug hover inspector on/off (Task 10); absent in release builds.
    #[cfg(debug_assertions)]
    pub(super) debug_hover: bool,
    pub(super) surface_valid: bool,
    last_surface_size: (u32, u32),
    pub(super) applied_title: Option<String>,
    last_dirty: DirtyRegions,
    pub(super) last_error: Option<String>,
    /// Every diagnostic recorded for the current frame (D14), oldest first.
    /// Deduplicated and capped; cleared per frame like `last_error`.
    pub(super) diagnostics: Vec<zelo_core::Diagnostic>,
    /// Entries dropped past the 64-entry cap this frame.
    pub(super) diagnostics_dropped: usize,
    /// How many entries `App::on_diagnostic` has already received this frame.
    pub(super) diagnostics_delivered: usize,
    /// Sticky: the current view's plan hit the depth cap (T10b), so the
    /// truncation report re-appears on every frame (the constructor's
    /// rebuild happens before frame 1's error reset).
    pub(super) truncated_view: bool,
    /// Sticky first duplicate key (T10a), re-reported per frame.
    pub(super) duplicate_example: Option<NodeKey>,
    /// Sticky: the last `view` mutated the arena through `Cx` (T25b).
    pub(super) impure_view: bool,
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
            (viewport.width * scale_factor).round().clamp(1.0, 16_384.0) as u32,
            (viewport.height * scale_factor)
                .round()
                .clamp(1.0, 16_384.0) as u32,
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
            display: zelo_platform::DisplaySettings::default(),
            os_dark: true,
            caret_visible: true,
            caret_gen: 0,
            caret_timer: None,
            caret_focus: None,
            window_focused: true,
            wakeups: WakeupQueue::new(),
            timers: TimerQueue::new(),
            wakeup_drops_seen: 0,
            close_vetoed: false,
            shut_down: false,
            viewport,
            scale_factor,
            root: None,
            root_key: None,
            last_stats: ReconcileStats::default(),
            interaction: Interaction::default(),
            last_tick: None,
            virtual_elapsed: std::time::Duration::ZERO,
            needs_rebuild: true,
            needs_redraw: true,
            #[cfg(debug_assertions)]
            debug_hover: std::env::var("ZELO_DEBUG_HOVER").is_ok_and(|v| v == "1"),
            surface_valid: false,
            last_surface_size: (0, 0),
            applied_title: None,
            last_dirty: DirtyRegions::new(),
            last_error: None,
            diagnostics: Vec::new(),
            diagnostics_dropped: 0,
            diagnostics_delivered: 0,
            truncated_view: false,
            duplicate_example: None,
            impure_view: false,
            interaction_read: std::cell::RefCell::new(InteractionReads::default()),
            view_reads: InteractionReads::default(),
            last_layout: None,
        };
        // The bundled-font feature makes this backend register Inter (a
        // no-op otherwise), so a frontend that enables the feature gets
        // identical shaping on every OS before the first view mounts.
        runtime.renderer.use_bundled_font();
        // Runtime primary (Cmd in Mac browsers) lands before init binds.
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

    /// Turns the debug hover inspector on or off (debug builds only,
    /// Task 10): while on, the hovered node's bounds get a 1px magenta
    /// outline plus a `role · key-hash · w×h` label after the app paint.
    /// Also enabled at startup by `ZELO_DEBUG_HOVER=1`.
    #[cfg(debug_assertions)]
    pub fn set_debug_hover(&mut self, on: bool) {
        self.debug_hover = on;
        self.needs_redraw = true;
        if let Some(root) = self.root {
            let _ = self.arena.mark_dirty(root, zelo_core::DirtyFlags::PAINT);
        }
    }

    /// Whether the debug hover inspector is on (debug builds only).
    #[cfg(debug_assertions)]
    #[must_use]
    pub fn debug_hover(&self) -> bool {
        self.debug_hover
    }

    /// Drains any queued worker messages and dispatches them to [`App::on_message`].
    ///
    /// After [`shutdown`](Runtime::shutdown) the queue is dropped without
    /// delivery, and stale tagged results (cancelled/superseded/dropped
    /// task owners) are dropped before they reach the app.
    pub(crate) fn drain_wakeups(&mut self) -> bool {
        if self.shut_down {
            self.wakeups.clear();
            return false;
        }
        let mut changed = false;
        for message in self.wakeups.drain() {
            let Some(message) = super::tasks::untag(message) else {
                continue;
            };
            let update = self.with_cx(|app, cx| app.on_message(message, cx));
            changed |= self.apply(update);
        }
        // Worker messages dropped past the cap are reported, not
        // silently swallowed (T23c).
        let dropped = self.wakeups.dropped();
        if dropped > self.wakeup_drops_seen {
            self.wakeup_drops_seen = dropped;
            self.note_once(
                "wakeup queue full",
                format!("wakeup queue full: {dropped} worker messages dropped"),
            );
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

    /// Latest OS accessibility-display snapshot (Phase 7/J7).
    #[must_use]
    pub fn display_settings(&self) -> zelo_platform::DisplaySettings {
        self.display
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

    #[must_use]
    pub fn renderer(&self) -> &R {
        &self.renderer
    }

    /// Full layout passes run so far (anchor resolution counts these).
    #[must_use]
    pub fn layout_passes(&self) -> u64 {
        self.layout.pass_count()
    }

    /// Dirty regions repainted by the last frame (empty on a fully idle frame).
    #[must_use]
    pub fn last_dirty(&self) -> &DirtyRegions {
        &self.last_dirty
    }

    /// First pipeline error of the last frame, if any.
    ///
    /// Mount, layout, paint, and phase failures used to be discarded, so a failed
    /// frame looked exactly like a blank window. They are recorded here instead.
    #[must_use]
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Stable `ZELO-NNN` code for [`Self::last_error`], when the
    /// message is one of the classified framework mistakes
    /// (`docs/ERRORS.md`). Additive: the message text is unchanged.
    #[must_use]
    pub fn last_error_code(&self) -> Option<crate::app::ErrorCode> {
        self.last_error
            .as_deref()
            .and_then(crate::app::ErrorCode::from_runtime_message)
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
        // View-purity guard (T25b, debug only): `view` must be a pure
        // function of state; mutating the live arena through `Cx` mid-plan
        // corrupts the tree reconcile is about to fold into.
        let fingerprint = (self.arena.len(), self.arena.structure_epoch());
        let el = self.with_cx(|app, cx| app.view(cx));
        self.impure_view = cfg!(debug_assertions)
            && fingerprint != (self.arena.len(), self.arena.structure_epoch());
        if self.impure_view {
            self.note_once(
                "view mutated",
                "App::view mutated the arena through Cx; view must be pure".to_owned(),
            );
        }
        self.view_reads = self.interaction_read.borrow().clone();
        let plan = el.into_plan();
        self.truncated_view = plan.truncated;
        if plan.truncated {
            self.note_once(
                "MAX_EL_DEPTH",
                "view depth exceeds MAX_EL_DEPTH (512); deepest content was truncated".to_owned(),
            );
        }
        let plan_duplicates = (plan.duplicate_keys, plan.duplicate_example);
        self.root_key = Some(plan.key);

        match self.root {
            Some(root) => {
                let sensitive = self.sensitive_nodes();
                let reconciled = reconcile_sensitive(&mut self.arena, root, plan, &sensitive);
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

        if self.last_stats.duplicate_keys > 0 || plan_duplicates.0 > 0 {
            let example = self.last_stats.first_duplicate_key.or(plan_duplicates.1);
            if example.is_some() {
                self.duplicate_example = example;
            }
            let node = example.and_then(|key| self.node_by_key(key));
            self.note_once_at(
                "duplicate sibling key",
                format!(
                    "duplicate sibling key {example:?}: later occurrences re-keyed positionally (identity stable)"
                ),
                node,
            );
        }
        self.note_positional_shift();

        if let Some(key) = focused_key {
            let focused = focus_restore::restore_focus(&mut self.arena, key);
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
}
