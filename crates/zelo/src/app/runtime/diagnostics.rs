//! The runtime's per-frame diagnostics list (D14).
//!
//! `note_once` used to write one `last_error` slot, so a second problem in the
//! same frame erased the first. Every note now lands in a deduplicated, capped
//! list that `Runtime::diagnostics()` exposes, the harness and `verify_app`
//! read, and `App::on_diagnostic` receives after the frame. `last_error()` and
//! `last_error_code()` keep their old meaning: the most recent eligible entry.

use zelo_core::{Diagnostic, NodeId, NodeKey};

use super::Runtime;
use crate::app::{App, ErrorCode};
use zelo_cpu::RenderBackend;

/// Hard cap on entries kept for one frame. The oldest entry is dropped (and
/// counted) when the cap is reached, so a pathological frame cannot grow the
/// list without bound.
pub(super) const DIAGNOSTIC_CAP: usize = 64;

impl<A: App, R: RenderBackend> Runtime<A, R> {
    /// Records `diagnostic` unless an equivalent entry (same code, message and
    /// node) is already present, dropping the oldest entry past the cap.
    ///
    /// Deliberately does not touch `last_error`: callers that must not displace
    /// an existing report (the layout-after-sticky case) record here alone.
    pub(crate) fn push_diagnostic(&mut self, diagnostic: Diagnostic) {
        if self
            .diagnostics
            .iter()
            .any(|seen| seen.same_as(&diagnostic))
        {
            return;
        }
        self.diagnostics.push(diagnostic);
        while self.diagnostics.len() > DIAGNOSTIC_CAP {
            self.diagnostics.remove(0);
            self.diagnostics_dropped += 1;
        }
    }

    /// Records `message` as the newest diagnostic: it appears in the list and
    /// becomes `last_error`.
    pub(crate) fn note_diagnostic(&mut self, message: String) {
        let mapped = ErrorCode::from_runtime_message(&message);
        let code = mapped.map_or(ErrorCode::RuntimeNotice.code(), ErrorCode::code);
        let mut diagnostic = Diagnostic::new(code, message.clone());
        if let Some(fix) = mapped {
            diagnostic = diagnostic.with_fix(fix.message());
        }
        self.push_diagnostic(diagnostic);
        self.last_error = Some(message);
    }

    /// The live node carrying `key`, when one is mounted (diagnostic sites).
    pub(super) fn node_by_key(&self, key: NodeKey) -> Option<NodeId> {
        self.arena
            .iter()
            .find(|(_, node)| node.key == Some(key))
            .map(|(id, _)| id)
    }

    /// Takes the reused sensitivity buffer out and fills it with the
    /// nodes the debug positional-identity warning treats as live:
    /// in-flight motion tracks plus the hovered/pressed controls (focus
    /// itself is read from the arena by reconcile). The caller hands the
    /// buffer back with [`Self::put_sensitive`]; steady state allocates
    /// nothing. Empty in release builds, which pay nothing for the check.
    pub(super) fn take_sensitive(&mut self) -> Vec<NodeId> {
        let mut nodes = std::mem::take(&mut self.sensitive_scratch);
        if cfg!(debug_assertions) {
            self.motion.active_nodes_into(&mut nodes);
            for target in [self.interaction.hovered(), self.interaction.pressed()] {
                if let Some(target) = target
                    && !nodes.contains(&target.node)
                {
                    nodes.push(target.node);
                }
            }
        } else {
            nodes.clear();
        }
        nodes
    }

    /// Returns the sensitivity buffer for the next rebuild (contents are
    /// cleared on the next take, so capacity — not stale ids — is kept).
    pub(super) fn put_sensitive(&mut self, mut nodes: Vec<NodeId>) {
        nodes.clear();
        self.sensitive_scratch = nodes;
    }

    /// Reports the last reconcile's positional-identity shift once, when
    /// it recorded one (`ZELO-016`, debug builds only): an unkeyed
    /// parent's child count changed around a focused or live node, so
    /// identity moved by slot.
    pub(super) fn note_positional_shift(&mut self) {
        if !cfg!(debug_assertions) {
            return;
        }
        let Some(parent_key) = self.last_stats.positional_shift_parent else {
            return;
        };
        let role = self.last_stats.positional_shift_role;
        let node = self.last_stats.positional_shift_node;
        self.note_once_at(
            "positional identity shift",
            format!(
                "positional identity shift under parent {parent_key:?} ({role:?}): \
                 the unkeyed child count changed while a focused or live \
                 control sits among those siblings, so identity moved by \
                 slot — give dynamic rows a stable .key(..)"
            ),
            node,
        );
    }

    /// Clears the list for a new frame (the same reset `last_error` gets), so a
    /// fixed problem disappears from `diagnostics()` on the next frame.
    pub(crate) fn clear_diagnostics(&mut self) {
        self.last_error = None;
        self.diagnostics.clear();
        self.diagnostics_dropped = 0;
        self.diagnostics_delivered = 0;
    }

    /// Every diagnostic recorded for the current frame, oldest first.
    ///
    /// Deduplicated by (code, message, node) and capped at 64; the dropped
    /// count is [`Runtime::diagnostics_dropped`].
    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// How many diagnostics were dropped past the 64-entry cap this frame.
    #[must_use]
    pub fn diagnostics_dropped(&self) -> usize {
        self.diagnostics_dropped
    }

    /// Hands diagnostics recorded since the last call to `App::on_diagnostic`,
    /// once each, after the frame (never during `view` or paint).
    pub(crate) fn deliver_diagnostics(&mut self) {
        if self.diagnostics.len() <= self.diagnostics_delivered {
            return;
        }
        let start = self.diagnostics_delivered;
        let pending: Vec<Diagnostic> = self.diagnostics[start..].to_vec();
        self.diagnostics_delivered = self.diagnostics.len();
        for diagnostic in &pending {
            self.with_cx(|app, cx| app.on_diagnostic(diagnostic, cx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, Cx};
    use zelo_core::Size;
    use zelo_kit::El;

    struct ProbeApp;

    impl App for ProbeApp {
        fn view(&mut self, _cx: &mut Cx<'_>) -> El {
            El::new()
        }
    }

    #[test]
    fn sensitive_buffer_is_reused_across_takes() {
        let mut runtime = Runtime::new(ProbeApp, Size::new(100.0, 100.0));
        runtime.frame(100, 100);
        assert!(
            runtime.arena.root().is_some(),
            "probe app must mount a root after one frame"
        );
        let root = runtime.arena.root().unwrap_or(NodeId::from_raw(0));
        let mut seeded = runtime.take_sensitive();
        seeded.push(root);
        let ptr = seeded.as_ptr();
        let capacity = seeded.capacity();
        runtime.put_sensitive(seeded);
        let reused = runtime.take_sensitive();
        assert_eq!(reused.as_ptr(), ptr, "buffer allocation must be reused");
        assert_eq!(reused.capacity(), capacity);
        assert!(reused.is_empty(), "stale ids must not survive a put/take");
        runtime.put_sensitive(reused);
    }
}
