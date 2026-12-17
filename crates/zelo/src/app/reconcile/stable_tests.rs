use super::*;
use zelo_kit::{col, text};

#[test]
fn unchanged_reconciliation_keeps_dirty_accounting_exact() -> Result<(), PhaseError> {
    let plan = || {
        col()
            .children([text("a").key("a"), text("b").key("b")])
            .into_plan()
    };
    let mut arena = Arena::new();
    let root = plan().mount(&mut arena)?;
    arena.clear_all_dirty()?;
    let stats = reconcile_sensitive(&mut arena, root, plan(), &[])?;
    assert_eq!(stats.reused, 3);
    assert!(
        !arena.has_dirty(),
        "identical nodes need no full arena reconciliation"
    );
    let single = col().child(text("a").key("a")).into_plan();
    let stats = reconcile_sensitive(&mut arena, root, single, &[])?;
    assert_eq!(stats.removed, 1);
    assert!(arena.has_dirty());
    Ok(())
}

#[test]
fn stable_wide_siblings_still_reconcile_descendants_and_detect_late_reorders()
-> Result<(), PhaseError> {
    let plan = |keys: [&str; 6], nested: bool| {
        col()
            .children(keys.map(|key| {
                let row = col().key(key);
                if nested && key == "e" {
                    row.child(text("nested"))
                } else {
                    row
                }
            }))
            .into_plan()
    };
    let mut arena = Arena::new();
    let keys = ["a", "b", "c", "d", "e", "f"];
    let root = plan(keys, false).mount(&mut arena)?;
    let original = arena
        .get(root)
        .map(|node| node.children.clone())
        .ok_or(PhaseError::CycleOrDepthLimit)?;
    let stats = reconcile_sensitive(&mut arena, root, plan(keys, true), &[])?;
    assert_eq!(stats.inserted, 1);
    assert!(
        arena
            .get(original[4])
            .is_some_and(|node| node.children.len() == 1)
    );
    let stats = reconcile_sensitive(
        &mut arena,
        root,
        plan(["a", "b", "c", "d", "f", "e"], false),
        &[],
    )?;
    assert_eq!(stats.removed, 1);
    assert_eq!(
        arena.get(root).map(|node| node.children[5]),
        Some(original[4])
    );
    // into_plan normalizes duplicates itself, so inject a duplicate into
    // the completed plan to exercise reconciliation's own fallback.
    let mut duplicate_plan = plan(keys, false);
    duplicate_plan.children[5].key = duplicate_plan.children[4].key;
    duplicate_plan.children[5].node.key = Some(duplicate_plan.children[4].key);
    let duplicate = reconcile_sensitive(&mut arena, root, duplicate_plan, &[])?;
    assert_eq!(duplicate.duplicate_keys, 1);
    Ok(())
}
