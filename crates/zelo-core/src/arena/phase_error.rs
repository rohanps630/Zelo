//! `PhaseError` display/error plumbing (pure-move extraction from
//! `arena.rs` for the per-file LOC ratchet).

use super::PhaseError;

impl std::fmt::Display for PhaseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MutationDuringPaint => f.write_str(
                "cannot mutate UI arena during PaintReadOnly phase; \
                     build and mutate the tree in `view()`/input handlers, not during paint",
            ),
            Self::InvalidPhaseTransition { from, to } => {
                write!(f, "invalid frame phase transition: {from:?} -> {to:?}")
            }
            Self::CycleOrDepthLimit => f.write_str(
                "append_child refused: attach would form a cycle or exceed the arena depth cap",
            ),
        }
    }
}

impl std::error::Error for PhaseError {}
