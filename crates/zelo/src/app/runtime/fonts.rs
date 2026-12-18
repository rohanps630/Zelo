//! Font registration seams (extracted from `runtime.rs` for the LOC
//! ratchet): bundled-face registration and lazy fallback-font bytes.

use super::Runtime;
use crate::app::App;
use zelo_cpu::RenderBackend;

impl<A: App, R: RenderBackend> Runtime<A, R> {
    /// Registers the bundled deterministic font on the backend (headless
    /// verification calls this via `HarnessTarget::register_bundled_font`)
    /// and schedules one relayout/repaint when called late (F15).
    pub fn use_bundled_font(&mut self) {
        self.renderer.use_bundled_font();
        self.invalidate_text_after_font_change();
    }

    /// Shared font-invalidation (F15, P1-05): a font registration changes
    /// text shaping, so cached measurements and the mirrored tree are stale.
    fn invalidate_text_after_font_change(&mut self) {
        self.layout.invalidate_text_layout();
        self.last_layout = None;
        if let Some(root) = self.root {
            let _ = self.arena.mark_dirty(root, zelo_core::DirtyFlags::LAYOUT);
            let _ = self.arena.mark_dirty(root, zelo_core::DirtyFlags::PAINT);
        }
        self.needs_rebuild = true;
        self.needs_redraw = true;
    }

    /// Appends lazily fetched fallback-font bytes behind the bundled
    /// primaries (the web loader's registration seam, fix-batch P2)
    /// and schedules one rebuild/repaint so text re-lays out with the
    /// new face. Returns true when a face was registered.
    pub fn register_fallback_font(&mut self, data: Vec<u8>) -> bool {
        let registered = self
            .renderer
            .resources()
            .text_engine_mut()
            .register_fallback_font_data(data);
        if registered {
            self.invalidate_text_after_font_change();
        }
        registered
    }

    /// Drains the scripts whose glyphs shaped to `.notdef` since the
    /// last take (fix-batch P2). The web font loader uses this to
    /// fetch exactly the lazy per-script assets it needs; desktop
    /// engines with system fallback normally return an empty vec.
    pub fn take_pending_fallback_scripts(&mut self) -> Vec<zelo_cpu::FallbackScript> {
        self.renderer
            .resources()
            .text_engine_mut()
            .take_pending_fallback_scripts()
    }
}

#[cfg(test)]
mod tests;
