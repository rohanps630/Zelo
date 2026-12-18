//! Web frame loop (extracted from `state.rs`): runs one runtime frame,
//! then decides the next wake. A paint/animation need schedules one
//! `requestAnimationFrame`; a pending timer alone arms one `setTimeout`
//! for the earliest deadline — never an rAF spin. A pending rAF handle
//! guards against stacked rAF chains.

use std::time::Duration;

use wasm_bindgen::JsCast;
use web_time::Instant;

use crate::presenter::{js_err, log_error};
use crate::state::WebState;
use zelo::app::App;

/// What the frame loop should arm next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wake {
    /// One `requestAnimationFrame`.
    Raf,
    /// One `setTimeout` after this many milliseconds (rounded up,
    /// clamped to `i32::MAX` so the browser delay cannot wrap negative
    /// or be treated as 0).
    Timeout(u32),
    /// Nothing: no paint need and no pending timer (or an rAF is already
    /// pending and will re-decide when it fires).
    None,
}

/// Pure wake decision, host-testable without a browser.
///
/// * An rAF already pending wins over everything: never double it, and
///   the pending frame re-decides when it fires.
/// * A paint/animation need (`wants_paint_frame`, timers excluded)
///   schedules rAF.
/// * Only a pending timer schedules a timeout for
///   `next_timer_in()` rounded up to whole milliseconds — never rAF.
pub(crate) fn next_wake(
    wants_paint: bool,
    next_timer: Option<Duration>,
    raf_pending: bool,
) -> Wake {
    if raf_pending {
        return Wake::None;
    }
    if wants_paint {
        return Wake::Raf;
    }
    match next_timer {
        // Rounded up to whole ms (saturating) so the timeout never
        // fires before the timer's deadline, and clamped to
        // `i32::MAX`: browsers treat delays above that as 0, and an
        // `as i32` cast of a larger value would wrap negative and fire
        // immediately — either way the loop would spin re-arming. A
        // clamped timeout fires once, frames, and re-arms the remainder.
        Some(due) => {
            let extra = u128::from(due.subsec_nanos() % 1_000_000 != 0);
            let ms = due
                .as_millis()
                .saturating_add(extra)
                .min(u128::from(u32::try_from(i32::MAX).unwrap_or(u32::MAX)));
            // `ms` is proven <= i32::MAX by the clamp above; the
            // fallback is that same cap, never a wrapped value.
            Wake::Timeout(u32::try_from(ms).unwrap_or(i32::MAX as u32))
        }
        None => Wake::None,
    }
}

impl<A: App> WebState<A> {
    fn physical_size(&self) -> (u32, u32) {
        (
            self.presenter
                .canvas()
                .width()
                .clamp(1, crate::state::MAX_CANVAS_DIM),
            self.presenter
                .canvas()
                .height()
                .clamp(1, crate::state::MAX_CANVAS_DIM),
        )
    }

    /// Runs a frame when the runtime wants one (paint, motion, dirty
    /// nodes, or a pending timer due for its elapsed-time advance).
    /// Input listeners call this after dispatching an event.
    pub(crate) fn frame_if_wanted(&mut self) {
        if self.runtime.wants_frame() {
            self.frame();
        }
    }

    pub(crate) fn frame_from_raf(&mut self) {
        self.pending_raf = None;
        self.frame();
    }

    pub(crate) fn frame_from_timeout(&mut self) {
        self.pending_timeout = None;
        self.frame();
    }

    /// Mirrors the app's ambient theme onto the document root as
    /// `--zelo-*` CSS custom properties (only when the rendered
    /// token set changed), so page chrome around the canvas tracks
    /// the exact tokens the widgets paint with.
    pub(super) fn sync_theme_css(&mut self) {
        let theme = self.runtime.ambient_theme();
        if self.last_theme == Some(theme) {
            return;
        }
        #[cfg(target_arch = "wasm32")]
        if let Err(error) = crate::theme_sync::sync_theme_css_vars(&theme) {
            log_error("zelo-web theme CSS sync failed", &error);
            return; // keep the old value so the next frame retries
        }
        self.last_theme = Some(theme);
    }

    pub(crate) fn frame(&mut self) {
        if self.wakes_cancelled {
            return;
        }
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick);
        self.last_tick = now;
        // P1-06: one clock. The queue advances from the wall clock
        // (`fire_due_timers` syncs elapsed time once per frame), never
        // from the `last_tick` delta — which double-counted any elapsed
        // time a schedule (`after`) had already synced since the last
        // frame, firing a freshly scheduled timer immediately.
        let _ = self.runtime.fire_due_timers();
        let (width, height) = self.physical_size();
        let dt_secs = dt.as_secs_f32();
        self.runtime.frame_with_dt(width, height, dt_secs);
        self.sync_theme_css();
        let committed = self.runtime.frame_committed();
        let upload_ok = match self.present_dirty() {
            Ok(status) => {
                // A08: only an actual upload confirms presentation; a
                // skipped plan must not mark the frame presented.
                if self.present_retry.completed(status) {
                    self.runtime.mark_frame_presented();
                }
                // A semantic-only commit can reuse previously displayed pixels.
                status.confirms_frame()
                    || (self.runtime.surface_valid()
                        && !self.upload.wants_full()
                        && self.runtime.last_present() == zelo::app::PresentScope::None)
            }
            Err(error) => {
                log_error("zelo-web present failed", &error);
                // R09: a failed upload promotes the next present to a
                // whole-surface upload and schedules a bounded retry
                // frame, instead of leaving the canvas stale with
                // nothing armed to fix it.
                self.upload.failed();
                self.present_retry.failed();
                false
            }
        };
        // F07/V05: keep the previous accessibility mirror until the frame
        // committed and its canvas upload actually succeeded.
        if crate::state::mirror_sync_after_present(committed, upload_ok) {
            self.sync_mirror();
        }
        // P2: start lazy fallback fetches for any script this frame
        // shaped to .notdef; completions register + re-frame.
        self.poll_fallback_fonts();
        self.schedule_next();
    }

    /// Arms the next wake from the pure [`next_wake`] decision. At most
    /// one rAF and at most one timeout are ever pending: a pending rAF
    /// suppresses any new wake, and a timeout decision re-arms (clear
    /// then arm) so the deadline always matches the earliest timer.
    pub(super) fn schedule_next(&mut self) {
        if self.wakes_cancelled || self.pending_raf.is_some() {
            return;
        }
        match next_wake(
            // A failed upload wants one retry frame (R09): without it an
            // idle runtime would never run the frame that repairs the
            // canvas.
            self.runtime.wants_paint_frame()
                || (self.present_retry.wants_frame() && self.runtime.surface_valid()),
            self.runtime.next_timer_in(),
            self.pending_raf.is_some(),
        ) {
            Wake::Raf => {
                self.clear_pending_timeout();
                self.schedule_raf();
            }
            Wake::Timeout(ms) => {
                self.clear_pending_timeout();
                self.schedule_timeout(ms);
            }
            Wake::None => self.clear_pending_timeout(),
        }
    }

    fn schedule_raf(&mut self) {
        if self.pending_raf.is_some() || self.wakes_cancelled {
            return;
        }
        let Some(callback) = self.frame_callback.clone() else {
            return;
        };
        let function: &js_sys::Function = (*callback).as_ref().unchecked_ref();
        match self.window.request_animation_frame(function) {
            Ok(handle) => self.pending_raf = Some(handle),
            Err(error) => {
                log_error("zelo-web requestAnimationFrame failed", &js_err(error));
            }
        }
    }

    fn schedule_timeout(&mut self, ms: u32) {
        if self.pending_timeout.is_some() || self.wakes_cancelled {
            return;
        }
        let Some(callback) = self.timeout_callback.clone() else {
            return;
        };
        let function: &js_sys::Function = (*callback).as_ref().unchecked_ref();
        // `ms` comes from `next_wake`, already clamped to <= i32::MAX;
        // convert with `try_from` (saturating fallback) instead of an
        // `as i32` cast that could wrap.
        let delay = i32::try_from(ms).unwrap_or(i32::MAX);
        match self
            .window
            .set_timeout_with_callback_and_timeout_and_arguments_0(function, delay)
        {
            Ok(handle) => self.pending_timeout = Some(handle),
            Err(error) => {
                log_error("zelo-web setTimeout failed", &js_err(error));
            }
        }
    }

    fn clear_pending_timeout(&mut self) {
        if let Some(handle) = self.pending_timeout.take() {
            self.window.clear_timeout_with_handle(handle);
        }
    }

    /// Teardown (`WebHandle::drop`): cancels any pending rAF/timeout,
    /// drops both wake closures (freeing their `Weak` captures), clears
    /// the font-fetch self-handle (breaking its self-cycle), and makes
    /// later `frame()` calls inert so a stray late completion cannot
    /// restart the loop after unmount.
    pub(crate) fn cancel_pending_wakes(&mut self) {
        self.wakes_cancelled = true;
        if let Some(handle) = self.pending_raf.take() {
            let _ = self.window.cancel_animation_frame(handle);
        }
        if let Some(handle) = self.pending_timeout.take() {
            self.window.clear_timeout_with_handle(handle);
        }
        self.frame_callback = None;
        self.timeout_callback = None;
        self.self_state = None;
    }
}

#[cfg(test)]
#[path = "frame_loop_tests.rs"]
mod tests;
