//! Byte-budgeted LRU texture cache (T18): mask and image textures share
//! one budget; eviction removes least-recently-used entries (and their
//! bind groups, via the caller) instead of clearing everything at an
//! entry-count cap — the cliff measured at 256 text runs in G6.

use std::collections::HashMap;

use zelo_core::ImageId;

/// Default byte budget for cached GPU textures (working sets measured in
/// `g6_gpu_frame_cost_with_many_text_runs` fit with wide headroom).
pub(super) const TEXTURE_CACHE_BUDGET_BYTES: usize = 64 * 1024 * 1024;

/// Stable identity of one cached texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum TextureKey {
    Mask(u64),
    Image(ImageId),
}

impl TextureKey {
    /// Bind-group cache key `(id, linear)` for this texture.
    pub(super) const fn group_key(&self) -> (u64, bool) {
        match self {
            TextureKey::Mask(key) => (*key, false),
            TextureKey::Image(id) => (id.raw(), true),
        }
    }
}

struct Entry<V> {
    value: V,
    bytes: usize,
    /// Recency epoch of the last `get`/`insert` touching this entry.
    last_used: u64,
}

/// LRU cache with a byte budget. `get` and `insert` mark recency in
/// O(1) via a monotonic epoch counter (no ordered-list scan per
/// lookup — the Phase 8a profile showed the old `VecDeque` position
/// scan cost ~half the 10k-text GPU frame time); inserting past the
/// budget evicts the lowest-epoch entries (never the just-inserted
/// one) and returns their keys for group cleanup.
pub(super) struct TextureCache<V> {
    entries: HashMap<TextureKey, Entry<V>>,
    tick: u64,
    bytes: usize,
    budget: usize,
    hits: usize,
    misses: usize,
}

impl<V> TextureCache<V> {
    pub(super) fn new(budget: usize) -> Self {
        Self {
            entries: HashMap::new(),
            tick: 0,
            bytes: 0,
            budget,
            hits: 0,
            misses: 0,
        }
    }

    #[cfg(test)]
    #[must_use]
    pub(super) fn bytes(&self) -> usize {
        self.bytes
    }

    #[cfg(test)]
    #[must_use]
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    #[must_use]
    pub(super) fn stats(&self) -> (usize, usize) {
        (self.hits, self.misses)
    }

    fn touch(&mut self, key: TextureKey) {
        self.tick = self.tick.wrapping_add(1);
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.last_used = self.tick;
        }
    }

    /// Presence check only: no stats change, no recency touch.
    #[must_use]
    pub(crate) fn contains(&self, key: TextureKey) -> bool {
        self.entries.contains_key(&key)
    }

    pub(super) fn get(&mut self, key: TextureKey) -> Option<&V> {
        if self.entries.contains_key(&key) {
            self.hits += 1;
            self.touch(key);
            self.entries.get(&key).map(|entry| &entry.value)
        } else {
            self.misses += 1;
            None
        }
    }

    /// Inserts (or replaces) `key` with `bytes` of GPU memory, evicting
    /// LRU entries until the budget holds. Returns evicted keys.
    pub(super) fn insert(&mut self, key: TextureKey, value: V, bytes: usize) -> Vec<TextureKey> {
        if let Some(old) = self.entries.insert(
            key,
            Entry {
                value,
                bytes,
                last_used: 0,
            },
        ) {
            self.bytes = self.bytes.saturating_sub(old.bytes);
        }
        self.bytes = self.bytes.saturating_add(bytes);
        self.touch(key);
        let mut evicted = Vec::new();
        while self.bytes > self.budget && self.entries.len() > 1 {
            // Eviction is the rare path: a linear min-epoch scan here
            // keeps every lookup O(1).
            let victim = self
                .entries
                .iter()
                .filter(|(candidate, _)| **candidate != key)
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(candidate, _)| *candidate);
            let Some(victim) = victim else {
                break;
            };
            if let Some(entry) = self.entries.remove(&victim) {
                self.bytes = self.bytes.saturating_sub(entry.bytes);
                evicted.push(victim);
            }
        }
        evicted
    }
}

impl<V> std::fmt::Debug for TextureCache<V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextureCache")
            .field("entries", &self.entries.len())
            .field("bytes", &self.bytes)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask(key: u64) -> TextureKey {
        TextureKey::Mask(key)
    }

    #[test]
    fn evicts_least_recently_used_first() {
        let mut cache = TextureCache::new(100);
        assert!(cache.insert(mask(1), 1_u32, 40).is_empty());
        assert!(cache.insert(mask(2), 2_u32, 40).is_empty());
        // Touch 1 so 2 becomes least-recently-used.
        assert_eq!(cache.get(mask(1)), Some(&1));
        let evicted = cache.insert(mask(3), 3_u32, 40);
        assert_eq!(evicted, vec![mask(2)], "LRU entry evicted first");
        assert_eq!(cache.bytes(), 80);
        assert_eq!(cache.get(mask(2)), None);
        assert_eq!(cache.get(mask(1)), Some(&1));
    }

    #[test]
    fn entry_used_by_latest_insert_is_never_the_victim() {
        let mut cache = TextureCache::new(50);
        let evicted = cache.insert(mask(1), 1_u32, 80);
        assert!(evicted.is_empty(), "single oversized entry stays");
        assert_eq!(cache.bytes(), 80);
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn replacement_updates_byte_accounting() {
        let mut cache = TextureCache::new(1000);
        let _ = cache.insert(mask(1), 1_u32, 40);
        let _ = cache.insert(mask(1), 2_u32, 25);
        assert_eq!(cache.bytes(), 25);
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.get(mask(1)), Some(&2));
    }

    #[test]
    fn recency_stays_exact_after_many_touches() {
        let mut cache = TextureCache::new(120);
        for key in 1..=4_u64 {
            assert!(cache.insert(mask(key), key as u32, 30).is_empty());
        }
        assert_eq!(cache.get(mask(1)), Some(&1));
        // 2 is now least-recently-used.
        assert_eq!(cache.insert(mask(5), 5, 30), vec![mask(2)]);
        assert_eq!(cache.get(mask(3)), Some(&3));
        assert_eq!(cache.get(mask(4)), Some(&4));
        // 1 is now least-recently-used.
        assert_eq!(cache.insert(mask(6), 6, 30), vec![mask(1)]);
        assert_eq!(cache.get(mask(1)), None);
        assert_eq!(cache.get(mask(2)), None);
        for key in [3_u64, 4, 5, 6] {
            assert_eq!(cache.get(mask(key)), Some(&(key as u32)));
        }
        assert_eq!(cache.bytes(), 120);
    }

    #[test]
    fn accounting_is_exact_across_evictions() {
        let mut cache = TextureCache::new(90);
        for key in 0..10_u64 {
            let _ = cache.insert(mask(key), key as u32, 30);
        }
        let retained: usize = (0..10_u64)
            .filter(|key| cache.get(mask(*key)).is_some())
            .map(|_| 30)
            .sum();
        assert_eq!(cache.bytes(), retained, "bytes == sum of live entries");
        assert!(cache.bytes() <= 90, "budget holds after every insert");
    }
}
