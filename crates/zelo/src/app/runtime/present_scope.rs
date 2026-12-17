//! What the last frame needs presented (R06): pure-move extraction
//! from `runtime.rs` for the LOC ratchet.

/// What the last frame needs presented (R06).
///
/// Frontends that upload per region (the web canvas) read this instead
/// of inferring from `last_dirty` alone: a full repaint with an empty
/// dirty list — a changed background, a recovery frame after a failure —
/// must still upload every pixel, and a failed frame needs nothing new.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PresentScope {
    /// Nothing new was painted this frame.
    #[default]
    None,
    /// Only the regions in `last_dirty` were repainted.
    Partial,
    /// The whole surface was repainted.
    Full,
}
