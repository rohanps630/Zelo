//! Bridges the ergonomic runtime onto the headless agent driver.

use zelo_core::{Arena, Key, KeyChord, Modifiers, Point, Size};
use zelo_cpu::{RenderBackend, SurfaceBuffer};
use zelo_harness::HarnessTarget;
use zelo_platform::PointerButton;

use crate::app::{App, AppEvent, RESUME_DT, Runtime};

impl<A: App, R: RenderBackend> HarnessTarget for Runtime<A, R> {
    fn pointer_move(&mut self, position: Point) {
        let _ = self.send(AppEvent::PointerMoved(position));
    }

    fn pointer_down(&mut self, position: Point) {
        let _ = self.send(AppEvent::PointerDown {
            button: PointerButton::Primary,
            position,
        });
    }

    fn pointer_up(&mut self, position: Point) {
        let _ = self.send(AppEvent::PointerUp {
            button: PointerButton::Primary,
            position,
        });
    }

    fn scroll(&mut self, delta_x: f32, delta_y: f32) {
        let _ = self.send(AppEvent::Scroll { delta_x, delta_y });
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let chord = KeyChord::with_modifiers(key, modifiers);
        let _ = self.handle_key(chord, true);
        let _ = self.handle_key(chord, false);
    }

    fn text(&mut self, text: &str) {
        let _ = self.send(AppEvent::Text(text.to_owned()));
    }

    fn resize(&mut self, size: Size, scale_factor: f32) {
        self.set_viewport(size, scale_factor);
        let _ = self.send(AppEvent::Resized { size, scale_factor });
    }

    /// Registers the bundled font on the backend before the first frame.
    fn register_bundled_font(&mut self) {
        self.use_bundled_font();
    }

    /// Applies the requested device-pixel ratio before the first headless frame.
    fn set_scale_factor(&mut self, scale_factor: f32) {
        self.set_viewport(self.viewport(), scale_factor);
    }

    fn frame(&mut self) -> bool {
        let viewport = self.viewport();
        let scale = self.scale_factor();
        let width = (viewport.width * scale).round().max(1.0) as u32;
        let height = (viewport.height * scale).round().max(1.0) as u32;
        // Headless frames run on a fixed virtual clock, so a scripted run is
        // byte-for-byte reproducible instead of depending on wall time.
        Runtime::frame_with_dt(self, width, height, RESUME_DT);
        !self.last_dirty().is_empty()
    }

    fn arena(&self) -> &Arena {
        Runtime::arena(self)
    }

    fn surface(&self) -> &SurfaceBuffer {
        self.renderer().surface()
    }

    fn settle(&mut self) {
        self.clear_dirty();
    }
}
