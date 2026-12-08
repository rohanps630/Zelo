//! The 3-bit dirty mask that separates cheap motion updates from paint and layout.

/// Three-bit dirty mask separating cheap motion updates from paint and layout work.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct DirtyFlags(u8);

impl DirtyFlags {
    pub const NONE: Self = Self(0);
    pub const TRANSFORM: Self = Self(1 << 0);
    pub const PAINT: Self = Self(1 << 1);
    pub const LAYOUT: Self = Self(1 << 2);
    pub const ALL: Self = Self(0b111);

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    pub fn clear(&mut self) {
        self.0 = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_union_contain_and_clear_independently() {
        let mut flags = DirtyFlags::PAINT;
        assert!(flags.contains(DirtyFlags::PAINT));
        assert!(!flags.contains(DirtyFlags::LAYOUT));

        flags.insert(DirtyFlags::LAYOUT);
        assert_eq!(flags, DirtyFlags::PAINT.union(DirtyFlags::LAYOUT));
        assert!(
            !flags.contains(DirtyFlags::ALL),
            "motion dirt stays separate"
        );

        flags.insert(DirtyFlags::TRANSFORM);
        assert!(flags.contains(DirtyFlags::ALL));

        flags.clear();
        assert!(flags.is_empty());
        assert_eq!(flags, DirtyFlags::NONE);
    }
}
