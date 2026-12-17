//! Shaping-layout cache (T35a): parley layouts keyed by every input that
//! can change them. A frame shapes each run at least twice (layout
//! measure + paint, plus caret/selection/hit probes); measured cost
//! was ~15 ms per 2,000-label pass on an M4 (release), over the brief's
//! 4 ms decision rule, so the cache exists. Bounded by entry count and
//! total key-text bytes; cleared wholesale when fonts (re)register.
//!
//! Lookups are borrowed (P2-04): hashing and comparing never copy the
//! run's text — the owned key (with its shared `Arc<str>` text) is built
//! only on a miss. One entry's key text is stored once and shared
//! between the hash index and the FIFO order (P2-05); a single oversized
//! entry bypasses the cache instead of evicting the working set.

use std::collections::VecDeque;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use rustc_hash::FxHashMap;
use zelo_core::{FontFamily, FontStyle, FontWeight, TextSpan};

use super::TextFamily;

type Layout = parley::Layout<[u8; 4]>;

const MAX_LAYOUT_ENTRIES: usize = 4096;
const MAX_LAYOUT_KEY_BYTES: usize = 8 * 1024 * 1024;
/// Largest single key text the cache will hold (P2-05): a run whose text
/// alone exceeds this would evict most of the working set for one entry
/// that can never fit the budget, so it bypasses the cache instead.
const MAX_LAYOUT_ENTRY_KEY_BYTES: usize = MAX_LAYOUT_KEY_BYTES / 4;

/// Identity of one shaped layout: the text plus every style input the
/// builder consumes (effective spacing/height after defaults, so
/// `None` and an explicit default share an entry correctly).
///
/// The text is an `Arc<str>`: the FIFO order shares the same allocation
/// instead of owning a second copy (P2-05).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct LayoutKey {
    text: Arc<str>,
    font_size_bits: u32,
    weight: FontWeight,
    family: TextFamily,
    font_style: FontStyle,
    tabular_nums: bool,
    scale_bits: u32,
    max_width_bits: u32,
    spans_hash: u64,
    spacing_bits: u32,
    height_bits: u32,
}

/// Style inputs for one layout (effective values, post-defaults).
#[derive(Debug, Clone, Copy)]
pub(super) struct LayoutInputs<'a> {
    pub text: &'a str,
    pub font_size: f32,
    pub weight: FontWeight,
    pub family: FontFamily,
    pub font_style: FontStyle,
    pub tabular_nums: bool,
    pub scale: f32,
    pub max_width: Option<f32>,
    pub spans: &'a [TextSpan],
    pub spacing: f32,
    pub height_multiple: f32,
}

/// Hash of the styled spans (their boundaries and per-span styles).
fn spans_hash_of(spans: &[TextSpan]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for span in spans {
        span.start.hash(&mut hasher);
        span.end.hash(&mut hasher);
        span.color.hash(&mut hasher);
        span.weight.hash(&mut hasher);
        span.underline.hash(&mut hasher);
        span.italic.hash(&mut hasher);
    }
    hasher.finish()
}

/// `Some(w)` as a value distinct from `None` (0): shifted bits; NaN
/// widths canonicalise at break time anyway.
fn max_width_bits(max_width: Option<f32>) -> u32 {
    max_width.map_or(0, |width| width.to_bits().wrapping_add(1))
}

/// Hash of every layout input, in the same field order the derived
/// `Hash` on [`LayoutKey`] uses (with `Arc<str>` hashing as `str`), so a
/// borrowed lookup and an owned key hash alike (P2-04).
fn hash_inputs(inputs: &LayoutInputs<'_>, spans_hash: u64) -> u64 {
    let mut hasher = DefaultHasher::new();
    inputs.text.hash(&mut hasher);
    inputs.font_size.to_bits().hash(&mut hasher);
    inputs.weight.hash(&mut hasher);
    inputs.family.hash(&mut hasher);
    inputs.font_style.hash(&mut hasher);
    inputs.tabular_nums.hash(&mut hasher);
    inputs.scale.to_bits().hash(&mut hasher);
    max_width_bits(inputs.max_width).hash(&mut hasher);
    spans_hash.hash(&mut hasher);
    inputs.spacing.to_bits().hash(&mut hasher);
    inputs.height_multiple.to_bits().hash(&mut hasher);
    hasher.finish()
}

impl LayoutKey {
    pub(super) fn new(inputs: LayoutInputs<'_>) -> Self {
        let spans_hash = spans_hash_of(inputs.spans);
        Self {
            text: Arc::from(inputs.text),
            font_size_bits: inputs.font_size.to_bits(),
            weight: inputs.weight,
            family: inputs.family,
            font_style: inputs.font_style,
            tabular_nums: inputs.tabular_nums,
            scale_bits: inputs.scale.to_bits(),
            max_width_bits: max_width_bits(inputs.max_width),
            spans_hash,
            spacing_bits: inputs.spacing.to_bits(),
            height_bits: inputs.height_multiple.to_bits(),
        }
    }

    /// Hash bucket this key lives in (see [`hash_inputs`]).
    fn hash(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.text.hash(&mut hasher);
        self.font_size_bits.hash(&mut hasher);
        self.weight.hash(&mut hasher);
        self.family.hash(&mut hasher);
        self.font_style.hash(&mut hasher);
        self.tabular_nums.hash(&mut hasher);
        self.scale_bits.hash(&mut hasher);
        self.max_width_bits.hash(&mut hasher);
        self.spans_hash.hash(&mut hasher);
        self.spacing_bits.hash(&mut hasher);
        self.height_bits.hash(&mut hasher);
        hasher.finish()
    }

    /// Length of the key's text in bytes (the memory budget's unit).
    fn text_bytes(&self) -> usize {
        self.text.len()
    }
}

/// Borrowed lookup identity (P2-04): hashes and compares against a
/// stored [`LayoutKey`] without copying the run's text. Allocate the
/// owned key — and its `Arc<str>` text — only on a miss.
pub(super) struct LayoutLookup<'a> {
    inputs: LayoutInputs<'a>,
    spans_hash: u64,
    hash: u64,
}

impl<'a> LayoutLookup<'a> {
    pub(super) fn new(inputs: LayoutInputs<'a>) -> Self {
        let spans_hash = spans_hash_of(inputs.spans);
        let hash = hash_inputs(&inputs, spans_hash);
        Self {
            inputs,
            spans_hash,
            hash,
        }
    }

    /// True when `key` holds exactly these shaping inputs — every field
    /// is compared, so a hash collision can never return a wrong layout.
    fn matches(&self, key: &LayoutKey) -> bool {
        key.font_size_bits == self.inputs.font_size.to_bits()
            && key.weight == self.inputs.weight
            && key.family == self.inputs.family
            && key.font_style == self.inputs.font_style
            && key.tabular_nums == self.inputs.tabular_nums
            && key.scale_bits == self.inputs.scale.to_bits()
            && key.max_width_bits == max_width_bits(self.inputs.max_width)
            && key.spans_hash == self.spans_hash
            && key.spacing_bits == self.inputs.spacing.to_bits()
            && key.height_bits == self.inputs.height_multiple.to_bits()
            && &*key.text == self.inputs.text
    }
}

/// One cached layout. The index and the FIFO order share the same
/// `Arc<Cached>`, so the key text is stored once (P2-05).
struct Cached {
    key: LayoutKey,
    layout: Arc<Layout>,
    hash: u64,
}

/// FIFO-bounded layout cache with hit/miss counters (T35a). FIFO (not
/// true LRU): hits do not refresh position — bounded and simple, and
/// the working set that matters (one frame's runs) is inserted and
/// re-read within the frame.
#[derive(Default)]
pub(super) struct LayoutCache {
    /// Buckets keyed by the inputs' hash: a collision holds several
    /// entries, each compared field-by-field on lookup.
    map: FxHashMap<u64, Vec<Arc<Cached>>>,
    order: VecDeque<Arc<Cached>>,
    key_bytes: usize,
    entries: usize,
    pub(super) hits: usize,
    pub(super) misses: usize,
}

impl LayoutCache {
    /// Borrowed lookup (P2-04): no key text is copied on a hit.
    pub(super) fn get_borrowed(&mut self, lookup: &LayoutLookup<'_>) -> Option<Arc<Layout>> {
        if let Some(bucket) = self.map.get(&lookup.hash)
            && let Some(entry) = bucket.iter().find(|entry| lookup.matches(&entry.key))
        {
            self.hits += 1;
            return Some(Arc::clone(&entry.layout));
        }
        self.misses += 1;
        None
    }

    /// Owned-key lookup (tests and internal probes): the same field-by-
    /// field bucket comparison as the borrowed path.
    #[cfg(test)]
    pub(super) fn get(&mut self, key: &LayoutKey) -> Option<Arc<Layout>> {
        if let Some(bucket) = self.map.get(&key.hash())
            && let Some(entry) = bucket.iter().find(|entry| entry.key == *key)
        {
            self.hits += 1;
            return Some(Arc::clone(&entry.layout));
        }
        self.misses += 1;
        None
    }

    pub(super) fn insert(&mut self, key: LayoutKey, layout: Arc<Layout>) -> Arc<Layout> {
        let hash = key.hash();
        if let Some(bucket) = self.map.get(&hash)
            && let Some(existing) = bucket.iter().find(|entry| entry.key == key)
        {
            // A duplicate insert keeps the resident entry: no second
            // copy, no double-counted bytes (P2-05).
            return Arc::clone(&existing.layout);
        }
        let bytes = key.text_bytes();
        if bytes > MAX_LAYOUT_ENTRY_KEY_BYTES {
            // One oversized entry bypasses the cache instead of
            // evicting the whole working set for a key that can never
            // fit the budget (P2-05).
            return layout;
        }
        while self.entries >= MAX_LAYOUT_ENTRIES
            || self.key_bytes.saturating_add(bytes) > MAX_LAYOUT_KEY_BYTES
        {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.remove_entry(&oldest);
        }
        let entry = Arc::new(Cached {
            key,
            layout: Arc::clone(&layout),
            hash,
        });
        self.key_bytes += bytes;
        self.entries += 1;
        self.order.push_back(Arc::clone(&entry));
        self.map.entry(hash).or_default().push(entry);
        layout
    }

    /// Removes one evicted entry and releases its accounting.
    fn remove_entry(&mut self, entry: &Arc<Cached>) {
        if let Some(bucket) = self.map.get_mut(&entry.hash) {
            bucket.retain(|candidate| !Arc::ptr_eq(candidate, entry));
            if bucket.is_empty() {
                self.map.remove(&entry.hash);
            }
        }
        self.entries = self.entries.saturating_sub(1);
        self.key_bytes = self.key_bytes.saturating_sub(entry.key.text_bytes());
    }

    pub(super) fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
        self.key_bytes = 0;
        self.entries = 0;
        self.hits = 0;
        self.misses = 0;
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.entries
    }
}

#[cfg(test)]
mod extra_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{TextEngine, TextFamily};
    use zelo_core::{FontStyle, FontWeight};

    fn sample_layout() -> Arc<Layout> {
        let mut engine = TextEngine::new();
        engine.build_layout(
            "sample",
            14.0,
            FontWeight::Regular,
            TextFamily::Sans,
            FontStyle::Normal,
            false,
            1.0,
            None,
            &[],
            None,
            None,
        )
    }

    fn key_for(text: &str) -> LayoutKey {
        LayoutKey::new(LayoutInputs {
            text,
            font_size: 14.0,
            weight: FontWeight::Regular,
            family: TextFamily::Sans,
            font_style: FontStyle::Normal,
            tabular_nums: false,
            scale: 1.0,
            max_width: None,
            spans: &[],
            spacing: 0.0,
            height_multiple: 1.34,
        })
    }

    #[test]
    fn entry_cap_evicts_oldest_first() {
        // Phase 5a budget pin: the entry cap is a hard bound and
        // eviction is FIFO (oldest inserted goes first).
        let layout = sample_layout();
        let mut cache = LayoutCache::default();
        let total = MAX_LAYOUT_ENTRIES + 16;
        for i in 0..total {
            let text = format!("cache-probe-{i}");
            cache.insert(key_for(&text), Arc::clone(&layout));
            assert!(
                cache.len() <= MAX_LAYOUT_ENTRIES,
                "entry cap respected at insert {i}: {}",
                cache.len()
            );
        }
        assert_eq!(cache.len(), MAX_LAYOUT_ENTRIES);
        let oldest = key_for("cache-probe-0");
        let newest = key_for(&format!("cache-probe-{}", total - 1));
        assert!(cache.get(&oldest).is_none(), "oldest entry evicted");
        assert!(cache.get(&newest).is_some(), "newest entry retained");
    }

    #[test]
    fn key_byte_cap_evicts_and_accounting_is_exact() {
        // Phase 5a budget pin: total key-text bytes never exceed the
        // cap, and `key_bytes` always equals the sum of resident key
        // lengths (a drift here would silently unbound the cache).
        let layout = sample_layout();
        let mut cache = LayoutCache::default();
        let chunk = "x".repeat(1024 * 1024);
        for i in 0..12_usize {
            let text = format!("{chunk}{i}");
            cache.insert(key_for(&text), Arc::clone(&layout));
            let resident: usize = cache
                .map
                .values()
                .flatten()
                .map(|entry| entry.key.text_bytes())
                .sum();
            assert_eq!(cache.key_bytes, resident, "byte accounting exact");
            assert!(
                cache.key_bytes <= MAX_LAYOUT_KEY_BYTES,
                "key-byte cap respected: {}",
                cache.key_bytes
            );
        }
        assert!(
            cache.len() < 12,
            "byte cap must evict before 12 insertions fit: {}",
            cache.len()
        );
    }

    #[test]
    fn clear_resets_entries_bytes_and_counters() {
        let layout = sample_layout();
        let mut cache = LayoutCache::default();
        let key = key_for("clear-me");
        let _ = cache.insert(key_for("other"), Arc::clone(&layout));
        assert!(cache.get(&key).is_none());
        let _ = cache.insert(key.clone(), Arc::clone(&layout));
        assert!(cache.get(&key).is_some(), "inserted key hits");
        assert!(cache.get(&key_for("absent")).is_none());
        assert!(cache.hits >= 1 && cache.misses >= 1);
        cache.clear();
        assert_eq!(cache.len(), 0);
        assert_eq!(cache.key_bytes, 0);
        assert_eq!(cache.hits, 0, "hit counter resets on clear");
        assert_eq!(cache.misses, 0, "miss counter resets on clear");
        assert!(cache.order.is_empty());
    }
}
