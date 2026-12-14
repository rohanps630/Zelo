//! Caret blink (Phase 7/J8): timer-scheduled visibility toggling for
//! the focused text input, extracted from `timers.rs` for the LOC
//! ratchet. The toggle messages ride the existing timer queue, so the
//! native loop sleeps until the next blink edge instead of polling.

use std::time::Duration;

use zelo_cpu::RenderBackend;

use super::{App, Runtime, WorkerMessage};

/// Caret-blink half-period (~0.53 s, the platform insertion-point rate,
/// Phase 7/J8). Scheduled on the same timer queue, so the native loop
/// sleeps until the toggle and idle CPU stays ~0.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(super) const CARET_BLINK_PERIOD: Duration = Duration::from_millis(530);

/// Internal timer payload toggling caret visibility. Carries the
/// generation it was scheduled under; stale generations (typing, focus
/// moves, window deactivation reset the blink) are dropped, never
/// delivered to the app.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
#[derive(Debug)]
pub(super) struct CaretBlink(pub(super) u64);

impl<A: App, R: RenderBackend> Runtime<A, R> {
    /// Consumes a due [`CaretBlink`] message if it is one: toggles caret
    /// visibility, repaints just the focused field, and chains the next
    /// toggle. `Err(())` = the message was a blink (consumed);
    /// `Ok(message)` = pass it to the app untouched.
    pub(super) fn take_caret_blink(&mut self, message: WorkerMessage) -> Result<WorkerMessage, ()> {
        // Gated off wasm for the gz budget (web caret stays static; P8):
        // no blink is ever scheduled there, so nothing arrives.
        #[cfg(target_arch = "wasm32")]
        {
            return Ok(message);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let blink = match message.downcast::<CaretBlink>() {
                Ok(blink) => blink,
                Err(message) => return Ok(message),
            };
            if blink.0 != self.caret_gen {
                return Err(()); // stale: a reset superseded this toggle
            }
            self.caret_timer = None;
            if !self.focused_is_text_input() {
                return Err(());
            }
            self.caret_visible = !self.caret_visible;
            if let Some(focused) = self.arena.focused() {
                let _ = self.arena.mark_dirty(focused, zelo_core::DirtyFlags::PAINT);
            }
            self.needs_redraw = true;
            self.schedule_caret_blink();
            Err(())
        }
    }

    /// True when keyboard focus sits on a visible, enabled text input.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(super) fn focused_is_text_input(&self) -> bool {
        self.arena.focused().is_some_and(|id| {
            self.arena.get(id).is_some_and(|node| {
                node.role == zelo_core::SemanticRole::TextInput && node.visible && !node.disabled
            })
        })
    }

    /// Chains the next blink toggle when a text input holds focus in an
    /// active window; any other state leaves the queue untouched.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(super) fn schedule_caret_blink(&mut self) {
        #[cfg(target_arch = "wasm32")]
        {
            self.caret_timer = None;
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if !self.window_focused || !self.focused_is_text_input() {
                self.caret_timer = None;
                return;
            }
            let generation = self.caret_gen;
            self.caret_timer = self
                .timers
                .after(CARET_BLINK_PERIOD, Box::new(CaretBlink(generation)));
        }
    }

    /// Restarts the blink in the visible phase (typing, caret moves,
    /// focus changes, window activation — Phase 7/J8). Cancels the
    /// pending toggle by generation, then re-arms if appropriate.
    pub(super) fn reset_caret_blink(&mut self) {
        #[cfg(target_arch = "wasm32")]
        {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if !self.caret_visible {
                self.caret_visible = true;
                if let Some(focused) = self.arena.focused() {
                    let _ = self.arena.mark_dirty(focused, zelo_core::DirtyFlags::PAINT);
                }
                self.needs_redraw = true;
            }
            self.caret_gen = self.caret_gen.wrapping_add(1);
            if let Some(id) = self.caret_timer.take() {
                self.timers.cancel(id);
            }
            self.schedule_caret_blink();
        }
    }

    /// Hides the caret for a window blur (Phase 3): cancels the pending
    /// blink and, when a visible caret was painted, marks the focused
    /// node `PAINT` and sets `needs_redraw` so the caret is erased
    /// instead of staying on screen in the inactive window.
    pub(super) fn hide_caret_for_blur(&mut self) {
        let was_visible = self.caret_visible;
        self.caret_visible = false;
        self.caret_gen = self.caret_gen.wrapping_add(1);
        if let Some(id) = self.caret_timer.take() {
            self.timers.cancel(id);
        }
        if was_visible {
            if let Some(focused) = self.arena.focused() {
                let _ = self.arena.mark_dirty(focused, zelo_core::DirtyFlags::PAINT);
            }
            self.needs_redraw = true;
        }
    }

    /// Per-frame caret bookkeeping (Phase 1 of the frame transaction):
    /// a focus change onto/off a text input resets or disarms the blink;
    /// a steady text focus keeps exactly one toggle pending.
    pub(super) fn ensure_caret_blink(&mut self) {
        #[cfg(target_arch = "wasm32")]
        {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let focused = self.arena.focused();
            if focused != self.caret_focus {
                self.caret_focus = focused;
                self.reset_caret_blink();
                return;
            }
            if self.focused_is_text_input() && self.caret_timer.is_none() {
                self.schedule_caret_blink();
            }
        }
    }
}
