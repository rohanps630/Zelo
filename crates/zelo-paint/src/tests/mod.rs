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

/// Reference insertion merge (the pre-grid algorithm), used to prove
/// the spatial-grid coalesce computes the same closure as a set.
fn reference_merge(rects: &[Rect]) -> Vec<Rect> {
    let mut merged: Vec<Rect> = Vec::new();
    for &rect in rects {
        let mut current = rect;
        let mut index = 0;
        while index < merged.len() {
            if let Some(other) = merged.get(index).copied()
                && other.intersects(current)
            {
                current = other.union(current);
                let _ = merged.swap_remove(index);
                index = 0;
                continue;
            }
            index += 1;
        }
        merged.push(current);
    }
    merged
}

fn sorted_keys(rects: &[Rect]) -> Vec<(u32, u32, u32, u32)> {
    let mut keys: Vec<(u32, u32, u32, u32)> = rects
        .iter()
        .map(|rect| {
            (
                rect.x.to_bits(),
                rect.y.to_bits(),
                rect.width.to_bits(),
                rect.height.to_bits(),
            )
        })
        .collect();
    keys.sort_unstable();
    keys
}

/// The grid coalesce (large sets) must produce exactly the insertion
/// scan's closure on bridging-prone random rects (Phase 6).
#[test]
fn grid_coalesce_matches_the_insertion_scan() {
    // Deterministic LCG; small integer rects maximise overlap bridging,
    // with occasional oversized rects for the always-scanned list.
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = move || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as u32
    };
    for _trial in 0..40_u32 {
        let mut rects = Vec::with_capacity(200);
        for _ in 0..200 {
            let x = (next() % 400) as f32;
            let y = (next() % 400) as f32;
            let (w, h) = if next() % 16 == 0 {
                (1500.0, 1500.0)
            } else {
                (1.0 + (next() % 180) as f32, 1.0 + (next() % 180) as f32)
            };
            rects.push(Rect::new(x, y, w, h));
        }
        let expected = reference_merge(&rects);

        let mut dirty = DirtyRegions::new();
        for &rect in &rects {
            dirty.push(rect);
        }
        dirty.coalesce();
        assert_eq!(
            sorted_keys(dirty.as_slice()),
            sorted_keys(&expected),
            "coalesce closure matches the insertion scan"
        );

        let mut out = Vec::new();
        let mut raw = DirtyRegions::new();
        for &rect in &rects {
            raw.push(rect);
        }
        raw.merged_into(&mut out);
        assert_eq!(
            sorted_keys(&out),
            sorted_keys(&expected),
            "merged_into closure matches the insertion scan"
        );
    }
}

/// Oversized rects live in the always-scanned list; a small rect
/// inside (or crossing) one must still merge into it (Phase 6).
#[test]
fn oversized_rects_merge_via_the_large_list() {
    let mut dirty = DirtyRegions::new();
    dirty.push(Rect::new(0.0, 0.0, 2000.0, 2000.0));
    dirty.push(Rect::new(100.0, 100.0, 50.0, 50.0));
    dirty.push(Rect::new(1990.0, 100.0, 50.0, 50.0));
    dirty.push(Rect::new(5000.0, 5000.0, 10.0, 10.0));
    // Pad past the grid threshold with disjoint rects.
    for index in 0..70_usize {
        dirty.push(Rect::new(10_000.0 + (index * 20) as f32, 0.0, 10.0, 10.0));
    }
    dirty.coalesce();
    let regions = dirty.as_slice();
    assert_eq!(regions.len(), 72, "backdrop union + far rect + padding");
    assert!(
        regions.contains(&Rect::new(0.0, 0.0, 2040.0, 2000.0)),
        "the crossing rect grows the backdrop: {regions:?}"
    );
    assert!(
        regions.contains(&Rect::new(5000.0, 5000.0, 10.0, 10.0)),
        "the far rect stays separate: {regions:?}"
    );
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

/// More than MAX_GRADIENT_STOPS stops resample uniformly to the cap,
/// preserving both endpoints (V6-27): truncation used to drop the
/// final colour of a directly constructed stops vector.
#[test]
fn many_stops_resample_preserving_both_endpoints() {
    use zelo_core::{GradientStop, LinearGradient};

    let first = Color::rgb(200, 30, 30);
    let last_colour = Color::rgb(30, 30, 220);
    let mut stops = Vec::with_capacity(40);
    for index in 0..40_usize {
        let offset = index as f32 / 39.0;
        let colour = match index {
            0 => first,
            39 => last_colour,
            _ => Color::rgb((index * 5) as u8, 90, 120),
        };
        stops.push(GradientStop::new(offset, colour));
    }
    let gradient = LinearGradient {
        angle_degrees: 90.0,
        stops: stops.into_iter().collect(),
    };

    let mut paint = PaintArena::new();
    let mut list = paint.begin_frame(1.0);
    list.push_linear_gradient(Rect::new(0.0, 0.0, 100.0, 100.0), 0.0, &gradient);

    let emitted = list.commands().iter().find_map(|command| match command {
        PaintCommand::LinearGradient { stops, .. } => Some(*stops),
        _ => None,
    });
    assert!(
        emitted.is_some(),
        "the gradient command is emitted: {:?}",
        list.commands()
    );
    let emitted = emitted.unwrap_or_default();
    assert_eq!(
        emitted.len(),
        MAX_GRADIENT_STOPS,
        "resampled to the rasterizer cap"
    );
    assert_eq!(emitted.first().map(|stop| stop.color), Some(first));
    assert_eq!(emitted.first().map(|stop| stop.offset), Some(0.0));
    assert_eq!(
        emitted.last().map(|stop| stop.color),
        Some(last_colour),
        "the true end colour survives resampling"
    );
    assert_eq!(emitted.last().map(|stop| stop.offset), Some(1.0));
    assert!(
        emitted
            .windows(2)
            .all(|pair| pair[1].offset > pair[0].offset),
        "resampled offsets strictly increase: {emitted:?}"
    );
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

mod dirty;
mod interaction;
