//! Frame presentation and menu-action draining for the winit runner
//! (pure-move extraction from `winit_backend.rs` for the LOC ratchet).

use super::*;
use crate::presenter::PresentOutcome;

/// Outcome of one presentation attempt (F01, V03): a rebuild deferral or
/// acquisition skip must never count as a presented frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(super) enum PresentFlow {
    Presented,
    RetryRedraw,
    Skipped,
    AcquireFailed,
    SkipFailed,
}

#[must_use]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(super) const fn decide_present(presentable: bool, outcome: PresentOutcome) -> PresentFlow {
    if !presentable {
        PresentFlow::SkipFailed
    } else {
        match outcome {
            PresentOutcome::Presented => PresentFlow::Presented,
            PresentOutcome::RetryRedraw => PresentFlow::RetryRedraw,
            PresentOutcome::Skipped => PresentFlow::Skipped,
            PresentOutcome::AcquisitionExhausted => PresentFlow::AcquireFailed,
        }
    }
}

/// W02: exhausted acquisition before the first present is a terminal
/// startup error, not a silent hidden wait.
#[must_use]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(super) fn startup_error_for_flow(flow: PresentFlow) -> Option<&'static str> {
    match flow {
        PresentFlow::AcquireFailed => Some("initial surface acquisition failed after retries"),
        PresentFlow::Presented
        | PresentFlow::RetryRedraw
        | PresentFlow::Skipped
        | PresentFlow::SkipFailed => None,
    }
}

/// W02: when an occluded window becomes visible again, request a redraw
/// so presentation recovery restarts without waiting for new input.
#[must_use]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(super) const fn unoccluded_requests_redraw(occluded: bool) -> bool {
    !occluded
}

#[must_use]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
const fn reveals_window(flow: PresentFlow) -> bool {
    matches!(flow, PresentFlow::Presented)
}

impl<A: PlatformApp> WinitRunner<A> {
    pub(super) fn present_frame(&mut self) {
        let Some(active) = self.active.as_mut() else {
            return;
        };
        let phys = active.window.inner_size();
        let scale = active.scale_factor();
        let (presentable, rgba) = self.app.render_with_status(phys.width, phys.height, scale);
        if decide_present(presentable, PresentOutcome::Presented) == PresentFlow::SkipFailed {
            // F04/V01: a terminal startup failure must exit instead of
            // waiting hidden forever with no frame demand.
            if let Some(message) = self.app.startup_failure() {
                self.fatal_error = Some(PlatformError::PresentFailed(message));
            }
            return;
        }
        if let Err(err) = active.present_rgba(phys.width, phys.height, rgba) {
            self.fatal_error = Some(err);
            return;
        }
        let flow = decide_present(true, active.presenter.take_present_outcome());
        match flow {
            PresentFlow::RetryRedraw => {
                // F01/V03: presenter deferred or timed out; ask for another
                // frame without waiting for input and do not count presented.
                active.request_redraw();
                return;
            }
            PresentFlow::Skipped | PresentFlow::SkipFailed => {
                // V03: occluded; do not mark presented, do not reveal the
                // hidden window, and do not spin. Unocclusion requests a
                // redraw (W02).
                return;
            }
            PresentFlow::AcquireFailed => {
                // W02: acquisition retries exhausted. Before the window is
                // shown this is a terminal startup failure instead of a
                // hidden wait.
                if !active.shown
                    && let Some(message) = startup_error_for_flow(flow)
                {
                    self.fatal_error = Some(PlatformError::PresentFailed(message.to_owned()));
                }
                return;
            }
            PresentFlow::Presented => {}
        }
        // V05: the new frame reached the screen; accessibility and IME
        // publication may now advance to this transaction's snapshot.
        self.app.frame_presented();
        self.bridge.mark_frame_presented();

        // H9: the window was created hidden; show it only now that the
        // first frame is actually on the presenter surface, so a slow
        // first frame never flashes an empty/black window.
        if !active.shown && reveals_window(flow) {
            active.window.set_visible(true);
            active.shown = true;
        }
    }

    /// Builds and attaches the native menu (Phase 7/J3): a custom spec
    /// replaces the default App/Edit/Window menu.
    pub(super) fn install_menu(&mut self, window: &Arc<Window>) {
        let built = match &self.options.menu_bar {
            Some(spec) => crate::menu_bar::build_menu(spec),
            None => {
                let name = self
                    .options
                    .app_name
                    .clone()
                    .unwrap_or_else(|| self.options.title.clone());
                crate::menu_bar::build_default_menu(&name)
            }
        };
        if let Some(menu) = built {
            crate::menu_bar::init_platform(&menu, window);
            self.menu = Some(menu);
        }
    }

    /// Routes queued native menu clicks into typed app actions.
    /// Default-menu window commands act on the window/loop here
    /// (Phase 7/J3): Quit and Close both go through the app's
    /// veto-able `CloseRequested` and exit only when it allows,
    /// Minimize/Zoom hit the winit window. Everything else (custom
    /// specs, the default Edit items) routes to the app; the runtime
    /// replays Edit items as text-edit chords.
    pub(super) fn drain_menu_actions(&mut self, event_loop: &ActiveEventLoop) {
        let actions = crate::menu_bar::drain_menu_events(self.menu_spec.as_ref());
        let mut redraw = false;
        for action in actions {
            // Quit (Cmd+Q) honours the same CloseRequested veto as
            // Close: an app with unsaved changes can refuse both.
            let exit = super::menu_action::menu_requests_exit(action.name(), || {
                self.app.on_event(PlatformEvent::CloseRequested)
            });
            if let Some(exit) = exit {
                if exit {
                    event_loop.exit();
                    return;
                }
                continue;
            }
            match action.name() {
                "window.minimize" => {
                    if let Some(active) = self.active.as_ref() {
                        active.window.set_minimized(true);
                    }
                }
                "window.zoom" => {
                    if let Some(active) = self.active.as_ref() {
                        // Native Zoom first deminiaturizes (performZoom:).
                        if active.window.is_minimized() == Some(true) {
                            active.window.set_minimized(false);
                        } else {
                            let maximized = active.window.is_maximized();
                            active.window.set_maximized(!maximized);
                        }
                    }
                }
                _ => redraw |= self.app.on_menu_action(action),
            }
        }
        if redraw && let Some(active) = self.active.as_mut() {
            active.request_redraw();
        }
    }
}

// Pure-move extraction (Phase 6, LOC ratchet): the `PlatformWindow`
// impl for the active window lives with presentation.
impl PlatformWindow for ActiveWindow {
    fn logical_size(&self) -> Size {
        self.logical_size
    }

    fn scale_factor(&self) -> f32 {
        self.window.scale_factor() as f32
    }

    fn request_redraw(&mut self) {
        self.window.request_redraw();
    }

    fn set_title(&mut self, title: &str) {
        self.window.set_title(title);
    }

    fn set_cursor(&mut self, icon: CursorIcon) {
        self.window.set_cursor(map_cursor(icon));
    }

    fn set_ime_cursor_area(&mut self, rect: Rect) {
        self.window.set_ime_cursor_area(
            LogicalPosition::new(f64::from(rect.x), f64::from(rect.y)),
            LogicalSize::new(f64::from(rect.width), f64::from(rect.height)),
        );
    }

    fn clipboard_get(&mut self) -> Result<String, PlatformError> {
        self.clipboard.get()
    }

    fn clipboard_set(&mut self, text: &str) -> Result<(), PlatformError> {
        self.clipboard.set(text)
    }

    fn present_rgba(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), PlatformError> {
        self.presenter.resize(width, height)?;
        self.presenter.present(rgba)
    }
}

/// Maps a `winit` window theme onto the dark-mode flag apps consume.
pub(super) fn theme_is_dark(theme: winit::window::Theme) -> bool {
    matches!(theme, winit::window::Theme::Dark)
}

#[cfg(test)]
mod tests {
    use super::{
        PresentFlow, decide_present, reveals_window, startup_error_for_flow, theme_is_dark,
        unoccluded_requests_redraw,
    };
    use crate::presenter::PresentOutcome;
    use winit::window::Theme;

    #[test]
    fn theme_mapping() {
        assert!(theme_is_dark(Theme::Dark));
        assert!(!theme_is_dark(Theme::Light));
    }

    #[test]
    fn presenter_rebuild_requests_redraw_without_new_input() {
        // F01: a presenter rebuild defers the frame; the flow must ask for
        // another redraw instead of marking the frame presented.
        assert_eq!(
            decide_present(true, PresentOutcome::RetryRedraw),
            PresentFlow::RetryRedraw
        );
        assert_eq!(
            decide_present(true, PresentOutcome::Presented),
            PresentFlow::Presented
        );
        assert_eq!(
            decide_present(false, PresentOutcome::Presented),
            PresentFlow::SkipFailed
        );
    }

    #[test]
    fn surface_timeout_does_not_mark_frame_presented() {
        let flow = decide_present(true, PresentOutcome::RetryRedraw);
        assert_ne!(flow, PresentFlow::Presented);
        assert_eq!(flow, PresentFlow::RetryRedraw);
    }

    #[test]
    fn initial_acquisition_exhaustion_returns_terminal_error() {
        let flow = decide_present(true, PresentOutcome::AcquisitionExhausted);
        assert_eq!(flow, PresentFlow::AcquireFailed);
        assert!(
            startup_error_for_flow(flow).is_some(),
            "exhausted initial acquisition must surface a terminal error"
        );
        assert!(
            startup_error_for_flow(decide_present(true, PresentOutcome::Skipped)).is_none(),
            "occlusion is not a terminal error"
        );
    }

    #[test]
    fn unoccluded_window_requests_recovery_redraw() {
        assert!(
            unoccluded_requests_redraw(false),
            "occlusion ending requests a redraw"
        );
        assert!(
            !unoccluded_requests_redraw(true),
            "becoming occluded does not request a redraw loop"
        );
    }

    #[test]
    fn initial_acquire_skip_keeps_window_hidden() {
        let flow = decide_present(true, PresentOutcome::Skipped);
        assert_eq!(flow, PresentFlow::Skipped);
        assert!(
            !reveals_window(flow),
            "a skipped frame never shows the window"
        );
        assert!(!reveals_window(PresentFlow::RetryRedraw));
        assert!(reveals_window(PresentFlow::Presented));
    }
}
