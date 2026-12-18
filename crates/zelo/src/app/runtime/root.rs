//! Root identity replacement (P1-09): a rebuild whose root scoped key
//! changed replaces the root node and tears down the state bound to the
//! old identity, so the planned root key and the arena's root key can
//! never diverge.

use zelo_core::{NodeId, NodeKey, Size, set_focus};

use super::Runtime;
use crate::app::App;
use zelo_cpu::RenderBackend;

impl<A: App, R: RenderBackend> Runtime<A, R> {
    /// Updates the viewport without dispatching an event (headless resizing).
    /// A changed size or scale rebuilds the view and re-arms layout retries.
    pub fn set_viewport(&mut self, size: Size, scale_factor: f32) {
        let scale_factor = scale_factor.max(1.0);
        if size != self.viewport || scale_factor != self.scale_factor {
            self.needs_rebuild = true;
            self.layout_failures = 0;
            self.layout_retry = false;
            self.layout_stalled = false;
            self.failed_layout_epoch = None;
            self.rearm_render_retry_for_new_work();
        }
        self.viewport = size;
        self.scale_factor = scale_factor;
        self.needs_redraw = true;
    }

    /// True when the rebuilt root's scoped key differs from the retained
    /// root's (P1-09): the old root is a different identity and must
    /// not be reused under the new key.
    pub(super) fn root_identity_changed(&self, root: NodeId, planned: NodeKey) -> bool {
        self.arena
            .get(root)
            .and_then(|node| node.key)
            .is_none_or(|key| key != planned)
    }

    /// Tears down the old root identity before the new root mounts
    /// (P1-09): the old subtree leaves the arena (its painted pixels
    /// land in the detached damage), focus and the interaction press /
    /// hover clear, and motion, transitions and interaction targets
    /// bound to the old nodes are pruned. The caller prunes again after
    /// the mount, so nothing on the old identity survives.
    pub(super) fn teardown_root(&mut self, root: NodeId) {
        let removed = self.arena.remove_subtree(root);
        let _ = self.note("remove_subtree", removed);
        self.interaction.clear();
        if self.arena.focused().is_some() {
            let cleared = set_focus(&mut self.arena, None);
            let _ = self.note("set_focus", cleared);
        }
        self.interaction.prune(&self.arena);
        self.motion.prune_dead(&self.arena);
        self.transitions.prune_dead(&self.arena);
    }
}
