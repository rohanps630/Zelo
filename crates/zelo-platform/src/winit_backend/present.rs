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
        // The retained arena is laid out and on screen: any AX tree
        // request queued during startup may now publish (Phase 6).
        self.bridge.mark_frame_presented();

        // H9: the window was created hidden; show it only now that the
        // first frame is actually on the presenter surface, so a slow
        // first frame never flashes an empty/black window.
        if !active.shown {
            active.window.set_visible(true);
            active.shown = true;
        }

        // The frame is on screen; a live drag no longer needs the resize fast path.
        if active.live_resize {
            active.live_resize = false;
            let _ = self.app.on_event(PlatformEvent::LiveResizeChanged(false));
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

    fn in_live_resize(&self) -> bool {
        self.live_resize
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
    use super::theme_is_dark;
    use winit::window::Theme;

    #[test]
    fn theme_mapping() {
        assert!(theme_is_dark(Theme::Dark));
        assert!(!theme_is_dark(Theme::Light));
    }
}
