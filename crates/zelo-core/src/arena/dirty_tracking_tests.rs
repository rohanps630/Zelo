use super::*;

#[test]
fn drain_dirty_hands_over_the_queue_without_allocating_a_replacement() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node::default())?;
    let child = arena.insert(Node::default())?;
    arena.append_child(root, child)?;
    arena.clear_all_dirty()?;
    assert!(arena.drain_dirty().is_empty(), "queue clean after commit");
    arena.mark_dirty(child, DirtyFlags::PAINT)?;
    let drained = arena.drain_dirty();
    assert!(!drained.is_empty(), "re-dirtied node is queued");
    assert!(drained.contains(&child));
    assert!(arena.drain_dirty().is_empty(), "second drain is empty");
    Ok(())
}

#[test]
fn work_queue_drain_preserves_deduplicated_commit_ids() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let id = arena.insert(Node::default())?;
    arena.clear_all_dirty()?;

    arena.mark_dirty_local(id, DirtyFlags::PAINT);
    arena.mark_dirty_local(id, DirtyFlags::TRANSFORM);
    assert_eq!(arena.dirty_queue.len(), 1);
    assert_eq!(arena.dirty_commit_queue, [id]);
    assert_eq!(arena.drain_dirty(), [id]);
    assert_eq!(arena.dirty_commit_queue, [id]);
    arena.clear_all_dirty()?;
    assert!(arena.dirty_commit_queue.is_empty());
    Ok(())
}

#[test]
fn clean_clear_discards_stale_work_without_a_node_walk() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let id = arena.insert(Node::default())?;
    arena.clear_all_dirty()?;
    arena.mark_dirty_local(id, DirtyFlags::PAINT);
    arena.remove_subtree(id)?;
    assert!(!arena.has_dirty());
    assert_eq!(arena.dirty_queue, [id]);
    arena.clear_all_dirty()?;
    assert!(arena.dirty_queue.is_empty());
    Ok(())
}
