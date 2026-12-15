//! Anchored overlay declaration: `El::anchor` (ADR 0010).

use zelo_core::{Anchored, NodeKey, OverlaySide, Position};

use super::El;

impl El {
    /// Anchors this (absolute) element beside the node carrying `key`, on
    /// `side`; the runtime resolves the clamped position after layout
    /// (ADR 0010), so the overlay sizes itself to its content.
    ///
    /// The anchor key is the target's full scoped key
    /// (`NodeKey::path(&[..])` from the app's own tree), and the overlay
    /// should be a direct child of the root (insets are parent-relative).
    #[must_use]
    pub fn anchor(mut self, key: NodeKey, side: OverlaySide) -> Self {
        self.node.layout.position = Position::Absolute;
        self.node.set_anchor(Some(Anchored { key, side }));
        self
    }
}
