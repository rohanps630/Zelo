//! `Debug for Runtime` (pure move from `runtime.rs` for the LOC ratchet).

use super::*;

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
