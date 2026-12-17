use zelo_core::{Arena, DirtyFlags, Node};

#[test]
fn empty_marks_do_not_increment_dirty_count() -> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let id = arena.insert(Node::default())?;
    arena.clear_all_dirty()?;

    arena.mark_dirty(id, DirtyFlags::NONE)?;
    assert!(!arena.has_dirty());
    assert!(!arena.mark_dirty_local(id, DirtyFlags::NONE));
    assert!(!arena.has_dirty());
    Ok(())
}

#[test]
fn public_mutation_reconciles_dirty_count_and_paint_baseline()
-> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let id = arena.insert(Node::default())?;
    arena.clear_all_dirty()?;
    assert!(!arena.has_dirty());

    if let Some(node) = arena.get_mut(id)? {
        node.dirty = DirtyFlags::PAINT;
        node.bounds.width = 42.0;
    }
    assert!(arena.has_dirty());
    arena.commit_paint()?;
    assert!(arena.has_dirty());
    assert_eq!(arena.get(id).map(|node| node.prev_bounds.width), Some(42.0));

    arena.clear_all_dirty()?;
    assert!(!arena.has_dirty());
    assert!(arena.get(id).is_some_and(|node| node.dirty.is_empty()));
    Ok(())
}

#[test]
fn removal_and_slot_reuse_keep_the_count_exact() -> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let id = arena.insert(Node::default())?;
    arena.clear_all_dirty()?;
    arena.mark_dirty(id, DirtyFlags::PAINT)?;
    assert!(arena.has_dirty());
    arena.remove_subtree(id)?;
    assert!(!arena.has_dirty());

    let replacement = arena.insert(Node::default())?;
    assert!(arena.has_dirty());
    arena.clear_all_dirty()?;
    assert!(!arena.has_dirty());
    assert!(arena.get(replacement).is_some());
    Ok(())
}
