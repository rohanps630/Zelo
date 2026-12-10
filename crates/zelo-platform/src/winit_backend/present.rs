//! Frame presentation and menu-action draining for the winit runner
//! (pure-move extraction from `winit_backend.rs` for the LOC ratchet).

use super::*;

impl<A: PlatformApp> WinitRunner<A> {
    pub(super) fn present_frame(&mut self) {
        let Some(active) = self.active.as_mut() else {
            return;
        };
        let phys = active.window.inner_size();
        let scale = active.scale_factor();
        let rgba = self.app.render(phys.width, phys.height, scale);
        if let Err(err) = active.present_rgba(phys.width, phys.height, rgba) {
            self.fatal_error = Some(err);
            return;
        }

        // The frame is on screen; a live drag no longer needs the resize fast path.
        if active.live_resize {
            active.live_resize = false;
            let _ = self.app.on_event(PlatformEvent::LiveResizeChanged(false));
        }
    }

    /// Routes queued native menu clicks into typed app actions.
    #[cfg(feature = "menu-bar")]
    pub(super) fn drain_menu_actions(&mut self) {
        let Some(spec) = self.menu_spec.as_ref() else {
            return;
        };
        let actions = crate::menu_bar::drain_menu_events(spec);
        let mut redraw = false;
        for action in actions {
            redraw |= self.app.on_menu_action(action);
        }
        if redraw && let Some(active) = self.active.as_mut() {
            active.request_redraw();
        }
    }
}

/// Maps a `winit` window theme onto the dark-mode flag apps consume.
pub(super) fn theme_is_dark(theme: winit::window::Theme) -> bool {
    matches!(theme, winit::window::Theme::Dark)
}
