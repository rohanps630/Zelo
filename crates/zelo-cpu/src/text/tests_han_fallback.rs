//! Han fallback widening (Windows CI regression).
//!
//! Fontique records ONE system-picked family per (script, locale)
//! fallback key. On Windows that pick can be a Japanese/Traditional
//! face lacking Simplified-only characters. The test forces that
//! condition on any host with such a face, applies the widening, and
//! checks every CHINESE character is covered by the resulting list
//! (the same charmap check parley's shaper runs per cluster).

use super::tests_fallback::{CHINESE, run_stats};
use super::*;
use parley::fontique::{Collection, CollectionOptions, FallbackKey, FamilyId, Script};

/// Faces that exist on some host and may lack Simplified-only Han.
const NON_SIMPLIFIED: &[&str] = &[
    "Hiragino Kaku Gothic ProN",
    "Hiragino Sans",
    "Hiragino Mincho ProN",
    "Yu Gothic",
    "Meiryo",
    "MS Gothic",
    "Noto Sans CJK JP",
    "IPAGothic",
];

fn han_key() -> FallbackKey {
    FallbackKey::new(Script::from_bytes(*b"Hani"), None)
}

/// True when any face of `id` maps `ch` to a real glyph.
fn family_maps(collection: &mut Collection, id: FamilyId, ch: char) -> bool {
    let Some(info) = collection.family(id) else {
        return false;
    };
    info.fonts().iter().any(|font| {
        let Some(blob) = font.load(None) else {
            return false;
        };
        font.charmap_index()
            .charmap(blob.as_ref())
            .and_then(|cm| cm.map(ch))
            .is_some_and(|g| g != 0)
    })
}

fn covers_all(collection: &mut Collection, ids: &[FamilyId], text: &str) -> bool {
    text.chars()
        .all(|ch| ids.iter().any(|&id| family_maps(collection, id, ch)))
}

#[test]
fn widened_han_fallback_covers_simplified_when_system_pick_lacks_it() {
    let mut collection = Collection::new(CollectionOptions {
        shared: false,
        system_fonts: true,
    });
    // A single family that lacks at least one Simplified-only char.
    let mut lacking = None;
    for name in NON_SIMPLIFIED {
        if let Some(id) = collection.family_id(name)
            && !covers_all(&mut collection, &[id], CHINESE)
        {
            eprintln!("using single-family Han pick: {name}");
            lacking = Some(id);
            break;
        }
    }
    let Some(lacking) = lacking else {
        eprintln!("SKIP: host has no CJK face lacking Simplified-only characters");
        return;
    };
    // Reproduce the Windows condition: the system pick is that face.
    collection.set_fallbacks(han_key(), std::iter::once(lacking));
    let before: Vec<_> = collection.fallback_families(han_key()).collect();
    assert!(!covers_all(&mut collection, &before, CHINESE));

    // Whether the host offers extras that, together, cover the sample.
    let extras: Vec<_> = fallback::HAN_FALLBACK_FAMILIES
        .iter()
        .filter_map(|name| collection.family_id(name))
        .collect();
    let host_can_cover = covers_all(&mut collection, &extras, CHINESE);

    fallback::widen_han_fallbacks(&mut collection);

    let after: Vec<_> = collection.fallback_families(han_key()).collect();
    assert_eq!(after.first(), Some(&lacking), "system pick stays first");
    if !host_can_cover {
        eprintln!("SKIP: host has no extra CJK family covering Simplified");
        return;
    }
    assert!(
        covers_all(&mut collection, &after, CHINESE),
        "widened Han list must cover the Chinese sample"
    );
    // Shaping through an engine on that collection has no .notdef.
    let mut engine = TextEngine::with_policy(FontPolicy::SystemOnly);
    engine.font_cx.collection = collection;
    let (total, notdef, _) = run_stats(&mut engine, CHINESE);
    assert!(total > 0);
    assert_eq!(notdef, 0, "{notdef}/{total} .notdef after widening");
}
