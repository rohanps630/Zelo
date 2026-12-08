//! Stable element identity that survives a rebuild, independent of [`NodeId`].
//!
//! [`NodeId`]: crate::arena::NodeId

use std::hash::{Hash, Hasher};

/// Stable identity of a retained element across rebuilds.
///
/// A `NodeId` is a generational slot handle: it changes whenever the tree is
/// rebuilt. A `NodeKey` is derived from the element itself — an explicit
/// `El::key(..)`, or its position under its parent — so a rebuild can match the
/// new view against the live nodes and update them in place.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct NodeKey(u64);

impl NodeKey {
    #[must_use]
    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }

    /// Key of an explicit `El::key(..)` value, spread across the whole space.
    #[must_use]
    pub fn of(value: impl Hash) -> Self {
        let mut hasher = rustc_hash::FxHasher::default();
        value.hash(&mut hasher);
        Self(mix(hasher.finish()))
    }

    /// Scopes an explicit key under its parent so identical local keys inside
    /// different subtrees (e.g. `"width"/"plus"` vs `"height"/"plus"`) stay
    /// globally distinct across the arena.
    #[must_use]
    pub const fn scoped(parent: Option<Self>, local: Self) -> Self {
        match parent {
            Some(parent) => Self(mix(parent.0 ^ local.0)),
            None => local,
        }
    }

    /// Key of an element addressed by the chain of `El::key(..)` values from the
    /// view root down to it.
    ///
    /// [`NodeKey::scoped`] nests an explicit key under its parent's key, so a
    /// view resolves exactly the key it will declare: the two steppers of
    /// `NodeKey::path(&["steppers", "width", "plus"])` and
    /// `NodeKey::path(&["steppers", "height", "plus"])` stay distinct even
    /// though both buttons are labelled `"+"`. An empty path never matches a
    /// live node.
    #[must_use]
    pub fn path(segments: &[&str]) -> Self {
        let mut key = None;
        for segment in segments {
            key = Some(Self::scoped(key, Self::of(*segment)));
        }
        key.unwrap_or_else(|| Self::from_raw(0))
    }

    /// Positional fallback for an element without an explicit key.
    ///
    /// Pairing the parent's key with the child's index keeps an unkeyed list
    /// stable when its rows are reordered only by an explicit `El::key(..)`.
    #[must_use]
    pub const fn child(parent: Option<Self>, index: usize) -> Self {
        let base = match parent {
            Some(parent) => parent.0,
            None => 0,
        };
        Self(mix(
            base ^ (index as u64).wrapping_add(0x9E37_79B9_7F4A_7C15)
        ))
    }
}

/// SplitMix64 finalizer: spreads nearby inputs across the whole 64-bit space.
const fn mix(value: u64) -> u64 {
    let mut x = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_keys_are_stable_and_positional_keys_are_distinct() {
        assert_eq!(NodeKey::of("width"), NodeKey::of("width"));
        assert_ne!(NodeKey::of("width"), NodeKey::of("height"));

        let parent = NodeKey::of("stepper");
        assert_ne!(
            NodeKey::child(Some(parent), 0),
            NodeKey::child(Some(parent), 1)
        );
        assert_eq!(
            NodeKey::child(Some(parent), 2),
            NodeKey::child(Some(parent), 2)
        );
        assert_ne!(
            NodeKey::child(Some(parent), 0),
            NodeKey::child(None, 0),
            "the parent takes part in the key"
        );
        assert_ne!(
            NodeKey::scoped(Some(NodeKey::of("width")), NodeKey::of("plus")),
            NodeKey::scoped(Some(NodeKey::of("height")), NodeKey::of("plus")),
            "explicit keys under different parents stay distinct"
        );
    }

    #[test]
    fn a_path_matches_the_key_the_plan_scopes_for_the_same_declarations() {
        let root = NodeKey::of("steppers");
        let width = NodeKey::scoped(Some(root), NodeKey::of("width"));
        assert_eq!(NodeKey::path(&["steppers"]), root);
        assert_eq!(NodeKey::path(&["steppers", "width"]), width);
        assert_eq!(
            NodeKey::path(&["steppers", "width", "plus"]),
            NodeKey::scoped(Some(width), NodeKey::of("plus"))
        );
        assert_ne!(
            NodeKey::path(&["steppers", "width", "plus"]),
            NodeKey::path(&["steppers", "height", "plus"]),
            "the parent segment keeps identical local keys apart"
        );
        assert_eq!(NodeKey::path(&[]), NodeKey::from_raw(0));
    }

    #[test]
    fn neighbouring_positions_do_not_collide_in_the_low_bits() {
        let keys: Vec<u64> = (0..1_000)
            .map(|index| NodeKey::child(None, index).raw())
            .collect();
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), keys.len(), "every positional key is unique");
    }
}
