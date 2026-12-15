use super::*;
use zelo_core::Point;
use zelo_core::{Arena, FramePhase, Size, compute_layout};

#[test]
fn split_state_drags_clamps_and_lays_out_both_panes() -> Result<(), zelo_core::PhaseError> {
    let mut split = SplitState::new(0.4).with_bounds(0.2, 0.8);
    let bounds = Rect::new(0.0, 0.0, 500.0, 300.0);
    split.pointer_down();
    assert!(split.pointer_move(
        SplitOrientation::Horizontal,
        bounds,
        Point::new(350.0, 100.0)
    ));
    assert!((split.ratio() - 0.7).abs() < 0.001);
    // Clamping past max_ratio holds at 0.8.
    assert!(split.pointer_move(
        SplitOrientation::Horizontal,
        bounds,
        Point::new(490.0, 100.0)
    ));
    assert!((split.ratio() - 0.8).abs() < 0.001);
    assert!(split.pointer_up());

    let theme = Theme::dark();
    let mut arena = Arena::new();
    let root = split_pane(
        &theme,
        SplitOrientation::Horizontal,
        "Split handle",
        &split,
        crate::text("Left"),
        crate::text("Right"),
        InteractionState::IDLE,
    )
    .w(500.0)
    .h(300.0)
    .mount(&mut arena)?;
    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(500.0, 300.0))?;
    let children = arena
        .get(root)
        .map(|n| n.children.clone())
        .unwrap_or_default();
    assert_eq!(children.len(), 3);
    let left_w = arena.get(children[0]).map_or(0.0, |n| n.bounds.width);
    let right_w = arena.get(children[2]).map_or(0.0, |n| n.bounds.width);
    assert!(
        left_w > right_w * 3.0,
        "0.8 split allocates ~4x to left pane"
    );
    Ok(())
}

#[test]
fn table_state_toggles_sort_navigates_selection_and_mounts() -> Result<(), zelo_core::PhaseError> {
    let mut state = TableState::new();
    state.toggle_sort(1);
    assert_eq!(state.sort, Some((1, SortOrder::Ascending)));
    state.toggle_sort(1);
    assert_eq!(state.sort, Some((1, SortOrder::Descending)));
    assert!(state.select_next(3));
    assert_eq!(state.selected, Some(0));
    assert!(state.select_next(3));
    assert_eq!(state.selected, Some(1));
    assert!(state.select_prev(3));
    assert_eq!(state.selected, Some(0));

    let theme = Theme::dark();
    let columns = [
        TableColumn::new("Name", 160.0).sortable(),
        TableColumn::new("Size", 80.0).align(TextAlign::End),
    ];
    let rows = vec![
        vec!["alpha.rs".to_owned(), "12 KB".to_owned()],
        vec!["beta.rs".to_owned(), "4 KB".to_owned()],
    ];
    let mut arena = Arena::new();
    let root = table(&theme, &columns, &rows, &mut state, 120.0, |_| {
        InteractionState::IDLE
    })
    .w(260.0)
    .mount(&mut arena)?;
    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(260.0, 200.0))?;
    assert!(arena.get(root).is_some_and(|n| n.bounds.height > 120.0));
    Ok(())
}
