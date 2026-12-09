//! Paint-IR tests: dirty-region coalescing, pixel snapping, and stale-pixel tracking.

use zelo_core::{
    Arena, BoxShadow, Color, FramePhase, Inset, LayoutStyle, Node, NodeId, Point, Position, Rect,
    Size,
};

use super::*;

#[test]
fn physical_pixel_snapping_aligns_fractional_dpr() {
    let logical = Rect::new(10.3, 20.4, 100.2, 50.1);
    let snapped = snap_rect_to_physical(logical, 1.5);
    assert!(((snapped.x * 1.5) - (snapped.x * 1.5).round()).abs() < 1e-4);
    assert!(((snapped.right() * 1.5) - (snapped.right() * 1.5).round()).abs() < 1e-4);
}

/// The snapping must round to the nearest physical edge, never truncate it.
///
/// Flooring passes every "is on the physical grid" assertion, so a floor bug
/// silently shifts every fractional edge left and up by up to one pixel.
#[test]
fn snapping_rounds_to_the_nearest_physical_edge() {
    let snapped = snap_rect_to_physical(Rect::new(10.6, 20.4, 100.0, 50.0), 1.0);
    assert_eq!(snapped.x, 11.0, "10.6 rounds up to 11");
    assert_eq!(snapped.y, 20.0, "20.4 rounds down to 20");
    assert_eq!(snapped.width, 100.0, "the right edge snaps independently");

    let half = snap_rect_to_physical(Rect::new(0.25, 0.75, 10.0, 10.0), 2.0);
    assert_eq!(half.x, 0.5, "0.25 lands on the 2x half-pixel grid");
    assert_eq!(half.y, 1.0, "0.75 rounds up to a whole logical pixel");
}

#[test]
fn snapping_sanitises_non_finite_inputs() {
    let nan_rect =
        snap_rect_to_physical(Rect::new(f32::NAN, f32::INFINITY, f32::NAN, 10.0), f32::NAN);
    assert!(nan_rect.x.is_finite() && nan_rect.y.is_finite());
    assert!(nan_rect.width.is_finite() && nan_rect.height.is_finite());
    assert_eq!(nan_rect, Rect::new(0.0, 0.0, 0.0, 10.0));

    let inf_scale = snap_rect_to_physical(Rect::new(1.2, 1.2, 10.0, 10.0), f32::INFINITY);
    assert_eq!(inf_scale.x, 1.0, "infinite scale falls back to 1.0");
    assert!(inf_scale.width.is_finite() && inf_scale.height.is_finite());
}

#[test]
fn elevation_extends_dirty_regions_past_its_surface() -> Result<(), zelo_core::PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            width: Some(200.0),
            height: Some(120.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let card = arena.insert(Node {
        layout: LayoutStyle {
            width: Some(100.0),
            height: Some(60.0),
            ..LayoutStyle::default()
        },
        shadow: Some(BoxShadow::new(0.0, 4.0, 10.0, 0.0, Color::BLACK)),
        ..Node::default()
    })?;
    arena.append_child(root, card)?;

    arena.transition_phase(FramePhase::LayoutFlush)?;
    zelo_core::compute_layout(&mut arena, root, Size::new(200.0, 120.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;

    let mut paint = PaintArena::new();
    let mut list = paint.begin_frame(1.0);
    let dirty = emit_arena_regions(&arena, root, &mut list);
    let region = dirty.bounding_rect();
    assert!(
        region.height >= 60.0 + 4.0 + 10.0,
        "the shadow band repaints: {region:?}"
    );
    assert!(
        list.commands()
            .iter()
            .any(|command| matches!(command, PaintCommand::BoxShadow { .. })),
        "the shadow itself is painted"
    );
    Ok(())
}

#[test]
fn bump_arena_reuses_memory_across_frames() {
    let mut arena = PaintArena::new();
    {
        let mut list = arena.begin_frame(2.0);
        list.push_rounded_rect(
            Rect::new(0.0, 0.0, 100.0, 40.0),
            8.0,
            Color::WHITE,
            1.0,
            Color::BLACK,
        );
        list.push_text_run(
            TextRunSpec::new(Point::new(10.0, 12.0), "Zelo", 16.0, Color::BLACK)
                .frame(Size::new(80.0, 20.0))
                .wrap(true),
        );
        assert_eq!(list.commands().len(), 2);
    }
    {
        let list = arena.begin_frame(2.0);
        assert!(list.commands().is_empty());
    }
}

/// Disjoint rects survive coalescing; overlapping ones become their union.
#[test]
fn coalescing_merges_overlaps_and_keeps_disjoint_rects() {
    let mut dirty = DirtyRegions::new();
    dirty.push(Rect::new(0.0, 0.0, 10.0, 10.0));
    dirty.push(Rect::new(100.0, 100.0, 10.0, 10.0));
    dirty.coalesce();
    assert_eq!(dirty.len(), 2, "disjoint rects are never dropped");
    assert_eq!(
        dirty.as_slice(),
        &[
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Rect::new(100.0, 100.0, 10.0, 10.0)
        ]
    );

    let mut overlapping = DirtyRegions::new();
    overlapping.push(Rect::new(0.0, 0.0, 10.0, 10.0));
    overlapping.push(Rect::new(5.0, 5.0, 10.0, 10.0));
    overlapping.coalesce();
    assert_eq!(overlapping.len(), 1, "overlaps collapse into one region");
    assert_eq!(overlapping.as_slice(), &[Rect::new(0.0, 0.0, 15.0, 15.0)]);
}

/// A node that moves must repaint where it *was*, not only where it is.
///
/// Ignoring `prev_bounds` leaves the old pixels on screen, so dragging a row
/// smears a trail of stale copies behind it.
#[test]
fn a_moved_node_repaints_its_old_and_new_bounds() -> Result<(), zelo_core::PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            width: Some(400.0),
            height: Some(300.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let child = arena.insert(Node {
        layout: position_style(),
        ..Node::default()
    })?;
    arena.append_child(root, child)?;

    arena.transition_phase(FramePhase::LayoutFlush)?;
    zelo_core::compute_layout(&mut arena, root, Size::new(400.0, 300.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    let mut paint = PaintArena::new();
    {
        let mut list = paint.begin_frame(1.0);
        let _ = emit_arena_regions(&arena, root, &mut list);
    }

    // Commit the painted baseline, then move the node without dirtying it.
    arena.transition_phase(FramePhase::InputMutation)?;
    arena.clear_all_dirty()?;
    arena.commit_paint()?;
    if let Some(node) = arena.get_mut(child)? {
        node.bounds = Rect::new(260.0, 180.0, 120.0, 40.0);
    }

    arena.transition_phase(FramePhase::LayoutFlush)?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    let mut list = paint.begin_frame(1.0);
    let dirty = emit_arena_regions(&arena, root, &mut list);

    let region = dirty.bounding_rect();
    assert!(
        region.contains(Point::new(10.0, 10.0)),
        "the old position is repainted: {region:?}"
    );
    assert!(
        region.contains(Point::new(300.0, 200.0)),
        "the new position is repainted: {region:?}"
    );
    Ok(())
}

/// Hiding a node emits no paint, so the only pixels that can change are the
/// ones the node painted last frame. They must still be dirtied.
#[test]
fn hiding_a_node_dirties_its_previous_bounds() -> Result<(), zelo_core::PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            width: Some(200.0),
            height: Some(120.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let child = arena.insert(Node {
        layout: position_style(),
        bg_color: Some(Color::rgb(200, 40, 40)),
        ..Node::default()
    })?;
    arena.append_child(root, child)?;

    arena.transition_phase(FramePhase::LayoutFlush)?;
    zelo_core::compute_layout(&mut arena, root, Size::new(200.0, 120.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    let mut paint = PaintArena::new();
    {
        let mut list = paint.begin_frame(1.0);
        let _ = emit_arena_regions(&arena, root, &mut list);
    }

    // Commit the painted baseline, then hide the node without a LAYOUT change.
    arena.transition_phase(FramePhase::InputMutation)?;
    arena.clear_all_dirty()?;
    arena.commit_paint()?;
    if let Some(node) = arena.get_mut(child)? {
        node.visible = false;
    }

    arena.transition_phase(FramePhase::LayoutFlush)?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    let mut list = paint.begin_frame(1.0);
    let dirty = emit_arena_regions(&arena, root, &mut list);

    assert!(
        dirty.bounding_rect().contains(Point::new(10.0, 10.0)),
        "the hidden node's old pixels are repainted: {:?}",
        dirty.bounding_rect()
    );
    assert!(
        !list
            .commands()
            .iter()
            .any(|cmd| matches!(cmd, PaintCommand::RoundedRect { .. })),
        "the hidden node paints nothing"
    );
    Ok(())
}

/// A transform-only change wraps the subtree in Push/PopTransform and dirties
/// both the old and the new screen positions, without any layout movement.
#[test]
fn offset_and_opacity_emit_a_transform_and_dirty_both_positions()
-> Result<(), zelo_core::PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            width: Some(400.0),
            height: Some(300.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let child = arena.insert(Node {
        layout: position_style(),
        bg_color: Some(Color::rgb(40, 120, 240)),
        ..Node::default()
    })?;
    arena.append_child(root, child)?;

    arena.transition_phase(FramePhase::LayoutFlush)?;
    zelo_core::compute_layout(&mut arena, root, Size::new(400.0, 300.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    let mut paint = PaintArena::new();
    {
        let mut list = paint.begin_frame(1.0);
        let _ = emit_arena_regions(&arena, root, &mut list);
    }

    // Same layout, new transform: layout epoch must not move.
    arena.transition_phase(FramePhase::InputMutation)?;
    arena.clear_all_dirty()?;
    arena.commit_paint()?;
    let epoch = arena.layout_epoch();
    if let Some(node) = arena.get_mut(child)? {
        node.offset = Point::new(150.0, 90.0);
        node.opacity = 0.5;
    }

    arena.transition_phase(FramePhase::LayoutFlush)?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    let mut list = paint.begin_frame(1.0);
    let dirty = emit_arena_regions(&arena, root, &mut list);

    assert_eq!(
        arena.layout_epoch(),
        epoch,
        "transforms never reflow layout"
    );
    let region = dirty.bounding_rect();
    assert!(
        region.contains(Point::new(10.0, 10.0)),
        "the old screen position repaints: {region:?}"
    );
    assert!(
        region.contains(Point::new(200.0, 110.0)),
        "the new screen position repaints: {region:?}"
    );
    let commands = list.commands();
    let push = commands.iter().position(|cmd| {
        matches!(
            cmd,
            PaintCommand::PushTransform { offset, opacity }
                if *offset == Point::new(150.0, 90.0) && *opacity == 0.5
        )
    });
    let pop = commands
        .iter()
        .position(|cmd| matches!(cmd, PaintCommand::PopTransform));
    assert!(
        push.is_some_and(|push| pop.is_some_and(|pop| push < pop)),
        "the subtree is wrapped in a balanced transform: {commands:?}"
    );
    Ok(())
}

/// A gradient node emits one LinearGradient command instead of a flat fill.
#[test]
fn gradient_nodes_emit_linear_gradient_commands() -> Result<(), zelo_core::PhaseError> {
    use zelo_core::LinearGradient;

    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            width: Some(200.0),
            height: Some(120.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let child = arena.insert(Node {
        layout: position_style(),
        gradient: Some(LinearGradient::two_stop(
            90.0,
            Color::rgb(255, 0, 0),
            Color::rgb(0, 0, 255),
        )),
        ..Node::default()
    })?;
    arena.append_child(root, child)?;

    arena.transition_phase(FramePhase::LayoutFlush)?;
    zelo_core::compute_layout(&mut arena, root, Size::new(200.0, 120.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    let mut paint = PaintArena::new();
    let mut list = paint.begin_frame(1.0);
    let _ = emit_arena_regions(&arena, root, &mut list);

    assert!(
        list.commands().iter().any(|cmd| matches!(
            cmd,
            PaintCommand::LinearGradient { angle_degrees: 90.0, stops, .. } if stops.len() == 2
        )),
        "the gradient command is emitted: {:?}",
        list.commands()
    );
    Ok(())
}

/// The absolute, far-edge placement used by the moved-node test.
fn position_style() -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Inset::at(0.0, 0.0),
        width: Some(120.0),
        height: Some(40.0),
        ..LayoutStyle::default()
    }
}

/// Fill of the rounded-rect command painted at exactly `rect`.
fn fill_at(list: &PaintList<'_>, rect: Rect) -> Option<Color> {
    list.commands().iter().find_map(|command| match command {
        PaintCommand::RoundedRect { rect: r, fill, .. } if *r == rect => Some(*fill),
        _ => None,
    })
}

#[test]
fn descendants_inherit_interaction_but_nested_controls_do_not() -> Result<(), zelo_core::PhaseError>
{
    let red = Color::rgb(255, 0, 0);
    let blue = Color::rgb(0, 0, 255);
    let styles = || {
        Box::new(zelo_core::InteractionStyles {
            hover_bg: Some(red),
            ..zelo_core::InteractionStyles::default()
        })
    };
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            width: Some(200.0),
            height: Some(100.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    // The hovered control: a focusable row whose visible part is its box child.
    let parent = arena.insert(Node {
        focusable: true,
        label: Some("Parent".to_owned()),
        layout: LayoutStyle {
            width: Some(120.0),
            height: Some(40.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let box_child = arena.insert(Node {
        bg_color: Some(blue),
        interaction_styles: Some(styles()),
        layout: LayoutStyle {
            width: Some(20.0),
            height: Some(20.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    // A nested control inside the hovered one: its own styles must not fire
    // just because an ancestor is hovered.
    let nested = arena.insert(Node {
        focusable: true,
        label: Some("Nested".to_owned()),
        bg_color: Some(blue),
        interaction_styles: Some(styles()),
        layout: LayoutStyle {
            width: Some(30.0),
            height: Some(20.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    arena.append_child(root, parent)?;
    arena.append_child(parent, box_child)?;
    arena.append_child(parent, nested)?;
    arena.transition_phase(FramePhase::LayoutFlush)?;
    zelo_core::compute_layout(&mut arena, root, Size::new(200.0, 100.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    let box_rect = arena.get(box_child).map(|n| n.bounds).unwrap_or_default();
    let nested_rect = arena.get(nested).map(|n| n.bounds).unwrap_or_default();

    let mut paint = PaintArena::new();
    let mut list = paint.begin_frame(1.0);
    emit_arena_with_interaction(
        &arena,
        root,
        &mut list,
        &mut DirtyRegions::new(),
        Some(parent),
        None,
    );
    assert_eq!(
        fill_at(&list, box_rect),
        Some(red),
        "a part of the hovered control paints its hover fill"
    );
    assert_eq!(
        fill_at(&list, nested_rect),
        Some(blue),
        "but a nested control does not inherit its ancestor's hover"
    );
    Ok(())
}

/// Emits one frame under the given interaction targets and hands the
/// resulting command list to `f` (the list borrows the bump arena).
fn with_emitted<T>(
    arena: &Arena,
    root: NodeId,
    hovered: Option<NodeId>,
    pressed: Option<NodeId>,
    f: impl FnOnce(&PaintList<'_>) -> T,
) -> T {
    let mut paint = PaintArena::new();
    let mut list = paint.begin_frame(1.0);
    emit_arena_with_interaction(
        arena,
        root,
        &mut list,
        &mut DirtyRegions::new(),
        hovered,
        pressed,
    );
    f(&list)
}

fn text_runs(list: &PaintList<'_>) -> Vec<(Option<(usize, usize)>, zelo_core::FontFamily)> {
    list.commands()
        .iter()
        .filter_map(|c| match c {
            PaintCommand::TextRun {
                selection, family, ..
            } => Some((*selection, *family)),
            _ => None,
        })
        .collect()
}

fn border_at(list: &PaintList<'_>, rect: Rect) -> Option<(f32, Color)> {
    list.commands().iter().find_map(|c| match c {
        PaintCommand::RoundedRect {
            rect: r,
            border_width,
            border_color,
            ..
        } if *r == rect => Some((*border_width, *border_color)),
        _ => None,
    })
}

#[test]
fn caret_paints_only_when_focused_but_highlights_always() -> Result<(), zelo_core::PhaseError> {
    let build =
        |focused: bool, selection: (usize, usize)| -> Result<Arena, zelo_core::PhaseError> {
            let mut arena = Arena::new();
            let root = arena.insert(Node {
                layout: LayoutStyle {
                    width: Some(200.0),
                    height: Some(100.0),
                    ..LayoutStyle::default()
                },
                ..Node::default()
            })?;
            let field = arena.insert(Node {
                focusable: true,
                focused,
                text: Some("hello".to_owned()),
                selection: Some(selection),
                font_family: zelo_core::FontFamily::Monospace,
                layout: LayoutStyle {
                    width: Some(120.0),
                    height: Some(24.0),
                    ..LayoutStyle::default()
                },
                ..Node::default()
            })?;
            arena.append_child(root, field)?;
            arena.transition_phase(FramePhase::LayoutFlush)?;
            zelo_core::compute_layout(&mut arena, root, Size::new(200.0, 100.0))?;
            arena.transition_phase(FramePhase::PaintReadOnly)?;
            Ok(arena)
        };
    let root_of = |arena: &Arena| arena.root().unwrap_or_default();

    // Unfocused caret: gated off at emission; family threads through.
    let arena = build(false, (5, 5))?;
    let runs = with_emitted(&arena, root_of(&arena), None, None, text_runs);
    assert_eq!(
        runs,
        vec![(None, zelo_core::FontFamily::Monospace)],
        "unfocused caret must not paint; family must thread through"
    );

    // Focused caret paints.
    let arena = build(true, (5, 5))?;
    let runs = with_emitted(&arena, root_of(&arena), None, None, text_runs);
    assert_eq!(runs[0].0, Some((5, 5)), "focused caret paints");

    // A real range highlights even unfocused.
    let arena = build(false, (1, 4))?;
    let runs = with_emitted(&arena, root_of(&arena), None, None, text_runs);
    assert_eq!(runs[0].0, Some((1, 4)), "range highlight paints unfocused");
    Ok(())
}

#[test]
fn inheritance_covers_press_focus_depth_and_nested_children() -> Result<(), zelo_core::PhaseError> {
    let red = Color::rgb(255, 0, 0);
    let green = Color::rgb(0, 200, 0);
    let yellow = Color::rgb(255, 200, 0);
    let blue = Color::rgb(0, 0, 255);
    let styles = || {
        Box::new(zelo_core::InteractionStyles {
            hover_bg: Some(red),
            active_bg: Some(green),
            hover_border_color: Some(red),
            active_border_color: Some(green),
            focus_border_color: Some(yellow),
            focus_border_width: Some(3.0),
            ..zelo_core::InteractionStyles::default()
        })
    };
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            width: Some(300.0),
            height: Some(120.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    // Focused from birth, so the focus channel is live in every emit below.
    let parent = arena.insert(Node {
        focusable: true,
        focused: true,
        label: Some("Parent".to_owned()),
        layout: LayoutStyle {
            width: Some(200.0),
            height: Some(120.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let mid = arena.insert(Node {
        layout: LayoutStyle {
            width: Some(100.0),
            height: Some(60.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let leaf = arena.insert(Node {
        bg_color: Some(blue),
        border_width: 1.0,
        border_color: blue,
        interaction_styles: Some(styles()),
        layout: LayoutStyle {
            width: Some(20.0),
            height: Some(20.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let nested = arena.insert(Node {
        focusable: true,
        label: Some("Nested".to_owned()),
        layout: LayoutStyle {
            width: Some(60.0),
            height: Some(30.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let nested_leaf = arena.insert(Node {
        bg_color: Some(blue),
        interaction_styles: Some(styles()),
        layout: LayoutStyle {
            width: Some(16.0),
            height: Some(16.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    arena.append_child(root, parent)?;
    arena.append_child(parent, mid)?;
    arena.append_child(mid, leaf)?;
    arena.append_child(parent, nested)?;
    arena.append_child(nested, nested_leaf)?;
    arena.transition_phase(FramePhase::LayoutFlush)?;
    zelo_core::compute_layout(&mut arena, root, Size::new(300.0, 120.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    let leaf_rect = arena.get(leaf).map(|n| n.bounds).unwrap_or_default();
    let nested_leaf_rect = arena.get(nested_leaf).map(|n| n.bounds).unwrap_or_default();

    // No pointer: the grandchild paints the FOCUS border (focus inherits).
    let border = with_emitted(&arena, root, None, None, |list| border_at(list, leaf_rect));
    assert_eq!(
        border,
        Some((3.0, yellow)),
        "focus border inherits two levels"
    );

    // Pressed parent: grandchild paints the ACTIVE fill + border.
    let (fill, border) = with_emitted(&arena, root, None, Some(parent), |list| {
        (fill_at(list, leaf_rect), border_at(list, leaf_rect))
    });
    assert_eq!(fill, Some(green), "press fill inherits");
    assert_eq!(border, Some((3.0, green)), "press border inherits");

    // Hovered parent: hover fill; nested part stays at rest.
    let (fill, nested_fill) = with_emitted(&arena, root, Some(parent), None, |list| {
        (fill_at(list, leaf_rect), fill_at(list, nested_leaf_rect))
    });
    assert_eq!(fill, Some(red), "hover fill inherits");
    assert_eq!(nested_fill, Some(blue), "nested part ignores outer hover");

    // Nested part takes its OWN control's hover.
    let nested_fill = with_emitted(&arena, root, Some(nested), None, |list| {
        fill_at(list, nested_leaf_rect)
    });
    assert_eq!(nested_fill, Some(red), "nested part takes its own hover");
    Ok(())
}
