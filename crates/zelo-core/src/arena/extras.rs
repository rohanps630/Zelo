//! Rarely-set node extras (pure-move extraction from `arena.rs` for
//! the per-file LOC ratchet; Task 11 size gate).

/// An anchored overlay's runtime declaration: place this node beside the
/// node carrying `key`, on `side` (resolved after layout, ADR 0010).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anchored {
    /// Full scoped key of the anchor node (`NodeKey::path(..)` at the call site).
    pub key: crate::NodeKey,
    /// Which side of the anchor the overlay sits on.
    pub side: crate::OverlaySide,
}

/// Rarely-set per-node extras, boxed behind `Node::extras` so the common
/// node stays small (Task 11 size gate). All three are replaced on every
/// rebuild by `Node::reuse` and earn no dirty flags of their own.
#[derive(Debug, Clone, Default)]
pub struct NodeExtras {
    /// Typed message delivered to `App::on_message` when this node activates
    /// (`El::on_press`).
    pub message: Option<crate::ElMessage>,
    /// Text-edit instance painted by this node (`TextEdit::id`).
    pub field_id: Option<crate::FieldId>,
    /// Anchored-overlay declaration resolved after layout (ADR 0010).
    pub anchor: Option<Anchored>,
    /// Construction site (`file:line:col`) of the planning element (D10),
    /// debug builds only.
    #[cfg(debug_assertions)]
    pub source_location: Option<&'static std::panic::Location<'static>>,
}
