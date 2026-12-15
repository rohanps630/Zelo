//! Stable text-field identity (D3): the instance id that routes editing to
//! the focused field without key paths.

/// A process-unique identity for one text-edit instance.
///
/// `TextEdit` assigns an id at construction and a clone keeps it, so the
/// app's field value and the node that paints it stay matched across
/// rebuilds, key changes, and ancestor rewrites. The runtime uses the id to
/// route editing to the focused field (`Cx::edit_field`) instead of matching
/// `NodeKey` paths.
///
/// The counter lives in `zelo-kit` (where edits are constructed); this type
/// only carries the value so `zelo-core` can store it on a [`Node`](crate::Node)
/// without depending on the kit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FieldId(u64);

impl FieldId {
    /// Wraps a raw counter value; the caller owns uniqueness.
    #[must_use]
    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    /// The raw counter value, for diagnostics and tests.
    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }
}
