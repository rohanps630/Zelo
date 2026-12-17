//! Shaping-layout LRU (T35a): parley layouts keyed by every input that
//! can change them. A frame shapes each run at least twice (layout
//! measure + paint, plus caret/selection/hit probes); measured cost
//! was ~15 ms per 2,000-label pass on an M4 (release), over the brief's
//! 4 ms decision rule, so the cache exists. Bounded by entry count and
//! total key-text bytes; cleared wholesale when fonts (re)register.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use rustc_hash::FxHashMap;
use zelo_core::{FontFamily, FontStyle, FontWeight, TextSpan};

use super::TextFamily;

type Layout = parley::Layout<[u8; 4]>;

const MAX_LAYOUT_ENTRIES: usize = 4096;
const MAX_LAYOUT_KEY_BYTES: usize = 8 * 1024 * 1024;

/// Identity of one shaped layout: the text plus every style input the
/// builder consumes (effective spacing/height after defaults, so
/// `None` and an explicit default share an entry correctly).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct LayoutKey {
    text: String,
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

impl LayoutKey {
    pub(super) fn new(inputs: LayoutInputs<'_>) -> Self {
        let mut hasher = DefaultHasher::new();
        for span in inputs.spans {
            span.start.hash(&mut hasher);
            span.end.hash(&mut hasher);
            span.color.hash(&mut hasher);
            span.weight.hash(&mut hasher);
            span.underline.hash(&mut hasher);
            span.italic.hash(&mut hasher);
        }
        Self {
            text: inputs.text.to_owned(),
            font_size_bits: inputs.font_size.to_bits(),
            weight: inputs.weight,
            family: inputs.family,
            font_style: inputs.font_style,
            tabular_nums: inputs.tabular_nums,
            scale_bits: inputs.scale.to_bits(),
            // None (0) distinct from Some(w): shifted bits, NaN widths
            // canonicalise at break time anyway.
            max_width_bits: inputs.max_width.map_or(0, |w| w.to_bits().wrapping_add(1)),
            spans_hash: hasher.finish(),
            spacing_bits: inputs.spacing.to_bits(),
            height_bits: inputs.height_multiple.to_bits(),
        }
    }
}

/// FIFO-bounded layout cache with hit/miss counters (T35a). FIFO (not
/// true LRU): hits do not refresh position — bounded and simple, and
/// the working set that matters (one frame's runs) is inserted and
/// re-read within the frame.
#[derive(Default)]
pub(super) struct LayoutCache {
    map: FxHashMap<LayoutKey, Arc<Layout>>,
    order: std::collections::VecDeque<LayoutKey>,
    key_bytes: usize,
    pub(super) hits: usize,
    pub(super) misses: usize,
}

impl LayoutCache {
    pub(super) fn get(&mut self, key: &LayoutKey) -> Option<Arc<Layout>> {
        match self.map.get(key) {
            Some(layout) => {
                self.hits += 1;
                Some(Arc::clone(layout))
            }
            None => {
                self.misses += 1;
                None
            }
        }
    }

    pub(super) fn insert(&mut self, key: LayoutKey, layout: Arc<Layout>) -> Arc<Layout> {
        if self.map.contains_key(&key) {
            return Arc::clone(&layout);
        }
        while self.map.len() >= MAX_LAYOUT_ENTRIES
            || self.key_bytes.saturating_add(key.text.len()) > MAX_LAYOUT_KEY_BYTES
        {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if self.map.remove(&oldest).is_some() {
                self.key_bytes = self.key_bytes.saturating_sub(oldest.text.len());
            }
        }
        self.key_bytes += key.text.len();
        self.order.push_back(key.clone());
        self.map.insert(key, Arc::clone(&layout));
        layout
    }

    pub(super) fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
        self.key_bytes = 0;
        self.hits = 0;
        self.misses = 0;
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.map.len()
    }
}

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
            let resident: usize = cache.map.keys().map(|key| key.text.len()).sum();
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
