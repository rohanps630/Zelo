//! Painted-transition checks for composite `*_auto` controls: the
//! declared styles must land on the painted parts (fill/thumb), not
//! merely exist on some node. Companion to kit's declaration-level
//! parity tests in `zelo-kit/tests/auto_variants.rs`.

use zelo_core::{PhaseError, Rect};

fn mount(el: zelo::prelude::El) -> Result<(zelo_core::Arena, zelo_core::NodeId), PhaseError> {
    let mut arena = zelo_core::Arena::new();
    let id = el.mount(&mut arena)?;
    Ok((arena, id))
}

fn child(arena: &zelo_core::Arena, parent: zelo_core::NodeId, index: usize) -> zelo_core::NodeId {
    let found = arena
        .get(parent)
        .and_then(|parent| parent.children.get(index).copied());
    assert!(found.is_some(), "child {index} exists");
    found.unwrap_or_default()
}

#[test]
fn slider_auto_hover_paints_the_fill_and_thumb_not_the_lane() -> Result<(), PhaseError> {
    use zelo::prelude::*;
    use zelo_core::{Arena, NodeId};
    use zelo_core::{FramePhase, Size, compute_layout};
    use zelo_paint::{DirtyRegions, PaintArena, PaintCommand, emit_arena_with_interaction};

    let theme = Theme::dark();
    let (mut arena, root) = mount(slider_auto(&theme, "Volume", 0.5, 200.0, true))?;
    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(240.0, 60.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;

    // Children: [halo, track, fill, thumb].
    // Emission snaps rects to physical pixels; compare snapped.
    let snap = |index: usize| {
        arena
            .get(child(&arena, root, index))
            .map(|n| zelo_paint::snap_rect_to_physical(n.bounds, 1.0))
            .unwrap_or_default()
    };
    let fill_rect = snap(2);
    let thumb_rect = snap(3);
    let lane_rect = snap(1);

    let mut paint = PaintArena::new();
    let mut list = paint.begin_frame(1.0);
    emit_arena_with_interaction(
        &arena,
        root,
        &mut list,
        &mut DirtyRegions::new(),
        Some(root),
        None,
    );

    let fill_of = |rect: zelo_core::Rect| {
        list.commands().iter().find_map(|c| match c {
            PaintCommand::RoundedRect { rect: r, fill, .. } if *r == rect => Some(*fill),
            _ => None,
        })
    };
    let border_of = |rect: zelo_core::Rect| {
        list.commands().iter().find_map(|c| match c {
            PaintCommand::RoundedRect {
                rect: r,
                border_color,
                ..
            } if *r == rect => Some(*border_color),
            _ => None,
        })
    };
    assert_eq!(
        fill_of(fill_rect),
        Some(theme.accent_hover),
        "hovered slider fill takes the hover accent (inherited target)"
    );
    assert_eq!(
        border_of(thumb_rect),
        Some(theme.accent_hover),
        "thumb edge follows the fill on hover"
    );
    assert_eq!(
        fill_of(lane_rect),
        Some(theme.border),
        "the unfilled lane does not brighten"
    );
    Ok(())
}
