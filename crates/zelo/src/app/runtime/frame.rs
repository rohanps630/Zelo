//! The frame transaction: one full three-phase frame (input, layout, paint).

use zelo_core::{FramePhase, Point};
use zelo_cpu::{EngineMeasure, RenderBackend};
use zelo_paint::{DirtyRegions, emit_arena_with_transitions};

use super::{MAX_DT, RESUME_DT, Runtime};
use crate::app::{App, Update};

impl<A: App, R: RenderBackend> Runtime<A, R> {
    /// The app's ambient theme as of now: whatever `App::theme()`
    /// returns at call time. Hosts use this to mirror the token set
    /// outside the canvas (e.g. the web backend syncing
    /// `--zelo-*` CSS custom properties per frame) without reaching
    /// through [`Runtime::app`].
    #[must_use]
    pub fn ambient_theme(&self) -> zelo_kit::Theme {
        self.app.theme()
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
        self.virtual_elapsed += std::time::Duration::from_secs_f32(dt);
        self.clear_diagnostics();
        // Sticky reports for persistent conditions, re-asserted per frame
        // (the constructor rebuild precedes this reset). The order matches
        // the historical `last_error` precedence: the first condition that
        // holds is the one `last_error()` reports.
        if self.truncated_view {
            self.note_diagnostic(
                "view depth exceeds MAX_EL_DEPTH (512); deepest content was truncated".to_owned(),
            );
        } else if self.impure_view {
            self.note_diagnostic(
                "App::view mutated the arena through Cx; view must be pure".to_owned(),
            );
        } else if let Some(example) = self.duplicate_example {
            let node = self.node_by_key(example);
            self.note_once_at(
                "duplicate sibling key",
                format!(
                    "duplicate sibling key {example:?}: later occurrences re-keyed positionally (identity stable)"
                ),
                node,
            );
        }

        // Phase 1 — input mutations: worker wakeups, springs, and pending rebuilds.
        let _ = self.drain_wakeups();
        self.note_timer_overflow();
        let ticked = self.motion.tick(&mut self.arena, dt);
        let was_animating = self.note("motion.tick", ticked).unwrap_or(false);
        // Paint-only interaction transitions tick here, in InputMutation:
        // they may mark nodes PAINT, which is illegal during paint emission.
        let reduced_motion = self.is_reduced_motion();
        let transitions_active = self.transitions.tick(dt, &mut self.arena);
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
        // J8: arm/disarm/reset the caret blink for the focus state the
        // rebuilds above settled into (still InputMutation phase).
        self.ensure_caret_blink();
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
                self.layout.set_measure_scale(self.scale_factor);
                let laid_out = self.layout.compute_with_measure(
                    &mut self.arena,
                    root,
                    self.viewport,
                    &mut measure,
                );
                let _ = self.note("layout", laid_out);
                // A layout pass with a backend error is not recorded as
                // done: the next frame recomputes instead of trusting
                // stale bounds (T25a).
                match self.layout.take_layout_error() {
                    Some(error) => {
                        let message = format!("layout: {error}");
                        if self.last_error.is_none() {
                            self.note_diagnostic(message);
                        } else {
                            // A sticky report already owns `last_error`; the
                            // layout failure is still recorded in the list.
                            self.push_diagnostic(zelo_core::Diagnostic::new("ZELO-010", message));
                        }
                    }
                    None => {
                        self.last_layout = Some((self.viewport, self.scale_factor, epoch));
                    }
                }
            }
        }

        // Anchored overlays resolve against this frame's layout (ADR 0010).
        self.resolve_anchors();

        // Phase 3 — strictly read-only paint emission.
        self.enter_phase(FramePhase::PaintReadOnly);
        let size_changed = self.last_surface_size != (physical_width, physical_height);
        if size_changed {
            self.surface_valid = false;
            self.last_surface_size = (physical_width, physical_height);
        }
        self.renderer
            .resize_surface(physical_width, physical_height);
        if let Some((want_w, want_h)) = self.renderer.surface_clamp_info() {
            self.note_once(
                "surface clamped",
                format!(
                    "surface clamped: requested {want_w}x{want_h}, surface is {}x{} (byte cap or allocation)",
                    self.renderer.surface().width(),
                    self.renderer.surface().height()
                ),
            );
        }
        // The paint list borrows the bump arena for its whole life, so everything
        // that touches the rest of the runtime is collected and replayed after it.
        let mut render_error = None;
        let mut render_failed = false;
        self.last_dirty.clear();
        // Idle fast path: a valid surface at the same size with nothing
        // wanting a frame (no animation, no due work, no dirty nodes —
        // checked after this frame's flush/layout) skips the full-tree
        // emit walk entirely instead of bump-copying every text run only
        // to discard the command list.
        let quiescent = self.surface_valid && !size_changed && !self.wants_frame();
        if !quiescent {
            let mut list = self.paint.begin_frame(self.scale_factor);
            if let Some(root) = self.root {
                let hovered = self.interaction.hovered().map(|target| target.node);
                let pressed = self.interaction.pressed().map(|target| target.node);
                emit_arena_with_transitions(
                    &self.arena,
                    root,
                    &mut list,
                    &mut self.last_dirty,
                    hovered,
                    pressed,
                    self.caret_visible,
                    &mut self.transitions,
                    reduced_motion,
                );
                // Debug hover inspector (Task 10): magenta 1px outline +
                // role/key/size label on the hovered node, after app paint.
                #[cfg(debug_assertions)]
                if self.debug_hover
                    && let Some(hovered_id) = hovered
                    && let Some(node) = self.arena.get(hovered_id)
                {
                    let key_hash = node.key.map_or_else(|| hovered_id.raw(), |key| key.raw());
                    let label = format!(
                        "{:?} · {key_hash:x} · {}×{}",
                        node.role,
                        node.bounds.width.round(),
                        node.bounds.height.round()
                    );
                    let magenta = zelo_core::Color::rgb(255, 0, 255);
                    list.push_rounded_rect(
                        node.bounds,
                        0.0,
                        zelo_core::Color::TRANSPARENT,
                        1.0,
                        magenta,
                    );
                    let origin = Point::new(node.bounds.x, (node.bounds.y - 16.0).max(0.0));
                    list.push_text_run(zelo_paint::TextRunSpec::new(origin, &label, 11.0, magenta));
                }
                self.last_dirty.coalesce();
                // Pixels painted by subtrees removed this frame (outside
                // their parents' bounds) repaint too, or they ghost.
                for rect in self.arena.take_detached_dirty() {
                    self.last_dirty.push(rect);
                }
                self.last_dirty.coalesce();
            }
            if !self.surface_valid || !self.last_dirty.is_empty() {
                // An invalid surface is always fully repainted: an empty
                // `DirtyRegions` means "repaint all" on every backend (the
                // GPU ignores dirty regions and renders the whole frame).
                let full = DirtyRegions::new();
                let regions = if self.surface_valid {
                    &self.last_dirty
                } else {
                    &full
                };
                match self.renderer.render(&list, regions, self.app.background()) {
                    Ok(()) => {
                        self.surface_valid = true;
                    }
                    Err(error) => {
                        // A failed frame is never marked valid, painted, or
                        // cleared: `needs_redraw` below stays set so the next
                        // frame retries the whole render.
                        render_error = Some(format!("render: {error}"));
                        render_failed = true;
                    }
                }
            }
        }
        if let Some(error) = render_error {
            self.note_diagnostic(error);
        }

        // Back to the input phase before committing the painted frame. A
        // failed render commits and clears nothing, so the next frame
        // re-emits and retries with dirty flags and regions intact.
        self.enter_phase(FramePhase::InputMutation);
        if !render_failed {
            let committed = self.arena.commit_paint();
            let _ = self.note("commit_paint", committed);
            let cleared = self.arena.clear_all_dirty();
            let _ = self.note("clear_all_dirty", cleared);
        }
        self.needs_redraw = render_failed
            || was_animating
            || self.motion.is_active()
            || app_animating
            || transitions_active;
        // D16: hand this frame's new diagnostics to the app, once each, after
        // paint (never during `view`).
        self.deliver_diagnostics();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{AppEvent, Cx, El};
    use zelo_core::Size;

    struct Simple;

    impl App for Simple {
        fn view(&mut self, _cx: &mut Cx<'_>) -> El {
            use zelo_kit::{col, text};
            col().w(100.0).h(50.0).child(text("hi"))
        }
        fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
            Update::None
        }
    }

    #[test]
    fn layout_error_is_reported_and_not_recorded_done() {
        let mut rt = Runtime::new(Simple, Size::new(200.0, 100.0));
        rt.frame(200, 100);
        assert!(rt.last_layout.is_some(), "clean frame records layout");

        rt.layout.inject_layout_failure_for_test(true);
        rt.set_viewport(Size::new(210.0, 100.0), 1.0);
        rt.frame(200, 100);
        let err = rt.last_error().map(str::to_owned);
        assert!(
            err.as_deref().is_some_and(|e| e.contains("layout")),
            "injected layout failure must set last_error, got {err:?}"
        );
        // The failed pass was not recorded done: with the injection
        // still on, the next frame recomputes (and fails) again instead
        // of trusting the stale layout.
        rt.frame(210, 100);
        let err2 = rt.last_error().map(str::to_owned);
        assert!(
            err2.as_deref().is_some_and(|e| e.contains("layout")),
            "failed layout must recompute next frame, got {err2:?}"
        );
        // Clearing the injection lets the very next frame succeed.
        rt.layout.inject_layout_failure_for_test(false);
        rt.frame(200, 100);
        assert!(
            rt.last_error().is_none(),
            "clean recompute clears the error"
        );
    }
}
