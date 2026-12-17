//! P2-04/P2-05 text-cache tests: borrowed lookup (no key-text copy on a
//! hit), exact input identity, hash-collision safety, oversized-entry
//! bypass, and exact key-byte accounting.

use std::sync::Arc;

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

fn inputs(text: &str) -> LayoutInputs<'_> {
    LayoutInputs {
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
    }
}

fn key_for(text: &str) -> LayoutKey {
    LayoutKey::new(inputs(text))
}

fn lookup(text: &str) -> LayoutLookup<'_> {
    LayoutLookup::new(inputs(text))
}

#[test]
fn warm_layout_cache_hit_does_not_allocate_key_text() {
    let layout = sample_layout();
    let mut cache = LayoutCache::default();
    let _ = cache.insert(key_for("warm"), Arc::clone(&layout));
    let text_ptr = cache
        .map
        .values()
        .flatten()
        .next()
        .map(|entry| entry.key.text.as_ptr());
    assert!(text_ptr.is_some(), "the cached key owns its text once");
    let hit = cache.get_borrowed(&lookup("warm"));
    assert!(hit.is_some(), "the warm key hits");
    let after = cache
        .map
        .values()
        .flatten()
        .next()
        .map(|entry| entry.key.text.as_ptr());
    assert_eq!(
        text_ptr, after,
        "a hit never allocates or replaces key text (P2-04)"
    );
    assert_eq!(cache.len(), 1, "a hit adds no entry");
}

#[test]
fn cache_hit_preserves_layout_arc_identity() {
    let layout = sample_layout();
    let mut cache = LayoutCache::default();
    let inserted = cache.insert(key_for("same"), Arc::clone(&layout));
    let first = cache.get_borrowed(&lookup("same"));
    let second = cache.get_borrowed(&lookup("same"));
    assert!(first.is_some() && second.is_some());
    if let (Some(first), Some(second)) = (first, second) {
        assert!(Arc::ptr_eq(&first, &second), "hits share one layout Arc");
        assert!(
            Arc::ptr_eq(&first, &inserted),
            "hits are the inserted layout"
        );
    }
}

#[test]
fn layout_cache_distinguishes_all_shaping_inputs() {
    let layout = sample_layout();
    let mut cache = LayoutCache::default();
    let base = inputs("shape");
    let _ = cache.insert(LayoutKey::new(base), Arc::clone(&layout));
    assert!(cache.get_borrowed(&lookup("shape")).is_some());

    let variants = [
        LayoutInputs {
            font_size: 15.0,
            ..base
        },
        LayoutInputs {
            weight: FontWeight::Bold,
            ..base
        },
        LayoutInputs {
            family: TextFamily::Monospace,
            ..base
        },
        LayoutInputs {
            font_style: FontStyle::Italic,
            ..base
        },
        LayoutInputs {
            tabular_nums: true,
            ..base
        },
        LayoutInputs { scale: 2.0, ..base },
        LayoutInputs {
            max_width: Some(120.0),
            ..base
        },
        LayoutInputs {
            spacing: 0.5,
            ..base
        },
        LayoutInputs {
            height_multiple: 1.5,
            ..base
        },
    ];
    for variant in variants {
        assert!(
            cache.get_borrowed(&LayoutLookup::new(variant)).is_none(),
            "every shaping input must miss: {variant:?}"
        );
    }
    assert!(
        cache.get_borrowed(&lookup("other")).is_none(),
        "different text misses"
    );
    let span = zelo_core::TextSpan::new(0, 2).weight(FontWeight::Bold);
    assert!(
        cache
            .get_borrowed(&LayoutLookup::new(LayoutInputs {
                spans: std::slice::from_ref(&span),
                ..base
            }))
            .is_none(),
        "styled spans change the layout identity"
    );
}

#[test]
fn layout_cache_handles_hash_collisions_correctly() {
    let layout = sample_layout();
    let mut cache = LayoutCache::default();
    let alpha = key_for("alpha");
    let beta = key_for("beta");
    // Simulate a hash collision: store alpha under beta's bucket.
    let beta_hash = beta.hash();
    let collision = Arc::new(Cached {
        hash: beta_hash,
        key: alpha.clone(),
        layout: Arc::clone(&layout),
    });
    cache
        .map
        .entry(beta_hash)
        .or_default()
        .push(Arc::clone(&collision));
    cache.order.push_back(collision);
    cache.entries += 1;
    cache.key_bytes += alpha.text_bytes();
    assert!(
        cache.get_borrowed(&lookup("beta")).is_none(),
        "a shared bucket must never return the wrong layout"
    );
    let inserted = cache.insert(beta, Arc::clone(&layout));
    let hit = cache.get_borrowed(&lookup("beta"));
    assert!(
        hit.as_ref().is_some_and(|hit| Arc::ptr_eq(hit, &inserted)),
        "the colliding key finds its own entry"
    );
}

#[test]
fn oversized_layout_bypasses_cache_without_evicting_working_set() {
    let layout = sample_layout();
    let mut cache = LayoutCache::default();
    let _ = cache.insert(key_for("small"), Arc::clone(&layout));
    let huge = "x".repeat(MAX_LAYOUT_ENTRY_KEY_BYTES + 1);
    let _ = cache.insert(key_for(&huge), Arc::clone(&layout));
    assert!(
        cache.get_borrowed(&lookup("small")).is_some(),
        "the working set survives an oversized entry (P2-05)"
    );
    assert_eq!(cache.len(), 1, "the oversized entry is not cached");
    assert!(
        cache.get_borrowed(&lookup(&huge)).is_none(),
        "an oversized key is never resident"
    );
}

#[test]
fn layout_cache_resident_key_bytes_respect_budget() {
    let layout = sample_layout();
    let mut cache = LayoutCache::default();
    let chunk = "y".repeat(1024 * 1024);
    for index in 0..12_usize {
        let text = format!("{chunk}{index}");
        let _ = cache.insert(key_for(&text), Arc::clone(&layout));
        let resident: usize = cache
            .map
            .values()
            .flatten()
            .map(|entry| entry.key.text_bytes())
            .sum();
        assert_eq!(cache.key_bytes, resident, "byte accounting exact");
        assert!(cache.key_bytes <= MAX_LAYOUT_KEY_BYTES);
    }
    assert!(cache.len() < 12, "the budget evicts");
}

#[test]
fn layout_cache_eviction_releases_shared_key_storage() {
    let layout = sample_layout();
    let mut cache = LayoutCache::default();
    for index in 0..(MAX_LAYOUT_ENTRIES + 4) {
        let text = format!("evict-{index}");
        let _ = cache.insert(key_for(&text), Arc::clone(&layout));
    }
    assert_eq!(cache.len(), MAX_LAYOUT_ENTRIES);
    assert_eq!(cache.order.len(), cache.len(), "order and entries agree");
    assert!(
        cache.get_borrowed(&lookup("evict-0")).is_none(),
        "the oldest key was evicted"
    );
    let resident: usize = cache.order.iter().map(|entry| entry.key.text_bytes()).sum();
    assert_eq!(cache.key_bytes, resident, "eviction released its bytes");
    let bucket_entries: usize = cache.map.values().map(Vec::len).sum();
    assert_eq!(bucket_entries, cache.len(), "evicted entries left buckets");
}

#[test]
fn layout_cache_clear_resets_all_accounting() {
    let layout = sample_layout();
    let mut cache = LayoutCache::default();
    let _ = cache.insert(key_for("clear"), Arc::clone(&layout));
    cache.clear();
    assert_eq!(cache.len(), 0);
    assert_eq!(cache.key_bytes, 0);
    assert!(cache.map.is_empty());
    assert!(cache.order.is_empty());
    assert_eq!((cache.hits, cache.misses), (0, 0));
}

#[test]
fn duplicate_insert_does_not_double_count_memory() {
    let layout = sample_layout();
    let mut cache = LayoutCache::default();
    let first = cache.insert(key_for("dup"), Arc::clone(&layout));
    let second = cache.insert(key_for("dup"), Arc::clone(&layout));
    assert!(Arc::ptr_eq(&first, &second), "the resident layout is kept");
    assert_eq!(cache.len(), 1, "one entry");
    assert_eq!(cache.key_bytes, "dup".len(), "bytes counted once");
}
