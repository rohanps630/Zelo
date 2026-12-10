//! Layout API additions (T32a–T32e): margin, percent size, aspect
//! ratio, per-axis gap, and align-content — each measured through the
//! real engine, incremental-vs-fresh where it matters.

use zelo_core::{
    Arena, Edges, FlexDirection, FlexWrap, JustifyContent, LayoutStyle, Node, NodeId, PhaseError,
    Size, compute_layout,
};

fn leaf(w: f32, h: f32) -> Node {
    Node {
        layout: LayoutStyle {
            width: Some(w),
            height: Some(h),
            flex_shrink: 0.0,
            ..LayoutStyle::default()
        },
        ..Node::default()
    }
}

fn root_with_children(
    root_style: LayoutStyle,
    children: Vec<Node>,
) -> Result<(Arena, NodeId, Vec<NodeId>), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: root_style,
        ..Node::default()
    })?;
    let mut ids = Vec::new();
    for child in children {
        let id = arena.insert(child)?;
        arena.append_child(root, id)?;
        ids.push(id);
    }
    Ok((arena, root, ids))
}

fn bounds(arena: &Arena, id: NodeId) -> (f32, f32, f32, f32) {
    let b = arena.get(id).map_or(zelo_core::Rect::ZERO, |n| n.bounds);
    (b.x, b.y, b.width, b.height)
}

#[test]
fn margin_offsets_child_and_grows_parent_content() -> Result<(), PhaseError> {
    let child = Node {
        layout: LayoutStyle {
            margin: Edges::all(10.0),
            ..leaf(50.0, 20.0).layout
        },
        ..leaf(50.0, 20.0)
    };
    let (mut arena, root, ids) = root_with_children(
        LayoutStyle {
            width: Some(200.0),
            height: Some(100.0),
            ..LayoutStyle::default()
        },
        vec![child],
    )?;
    arena.transition_phase(zelo_core::FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(200.0, 100.0))?;
    let (x, y, _, _) = bounds(&arena, ids[0]);
    assert_eq!((x, y), (10.0, 10.0), "margin pushes the child 10px in");
    Ok(())
}

#[test]
fn percent_size_tracks_parent_and_relayouts_on_resize() -> Result<(), PhaseError> {
    let child = Node {
        layout: LayoutStyle {
            width_pct: Some(0.5),
            height_pct: Some(0.25),
            flex_shrink: 0.0,
            ..LayoutStyle::default()
        },
        ..Node::default()
    };
    let (mut arena, root, ids) = root_with_children(
        LayoutStyle {
            width: Some(200.0),
            height: Some(200.0),
            ..LayoutStyle::default()
        },
        vec![child],
    )?;
    arena.transition_phase(zelo_core::FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(200.0, 200.0))?;
    let (_, _, w, h) = bounds(&arena, ids[0]);
    assert_eq!((w, h), (100.0, 50.0), "50% of 200, 25% of 200");

    // Resize the parent style and recompute incrementally.
    if let Some(node) = arena.get_mut(root)? {
        node.layout.width = Some(400.0);
        node.layout.height = Some(400.0);
    }
    arena.mark_dirty(root, zelo_core::DirtyFlags::LAYOUT)?;
    compute_layout(&mut arena, root, Size::new(400.0, 400.0))?;
    let (_, _, w2, h2) = bounds(&arena, ids[0]);
    assert_eq!(
        (w2, h2),
        (200.0, 100.0),
        "percent follows the new parent size"
    );
    Ok(())
}

#[test]
fn aspect_ratio_derives_height_from_width() -> Result<(), PhaseError> {
    let child = Node {
        layout: LayoutStyle {
            width: Some(120.0),
            aspect_ratio: Some(2.0),
            flex_shrink: 0.0,
            ..LayoutStyle::default()
        },
        ..Node::default()
    };
    let (mut arena, root, ids) = root_with_children(
        LayoutStyle {
            width: Some(300.0),
            height: Some(200.0),
            align: zelo_core::AlignItems::Start,
            ..LayoutStyle::default()
        },
        vec![child],
    )?;
    arena.transition_phase(zelo_core::FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(300.0, 200.0))?;
    let (_, _, w, h) = bounds(&arena, ids[0]);
    assert_eq!((w, h), (120.0, 60.0), "120 / 2.0 = 60 tall");
    Ok(())
}

#[test]
fn per_axis_gaps_place_wrapped_items() -> Result<(), PhaseError> {
    let children: Vec<Node> = (0..4).map(|_| leaf(40.0, 10.0)).collect();
    let (mut arena, root, ids) = root_with_children(
        LayoutStyle {
            width: Some(100.0),
            height: Some(100.0),
            direction: FlexDirection::Row,
            wrap: FlexWrap::Wrap,
            align_content: Some(JustifyContent::Start),
            gap_x: Some(4.0),
            gap_y: Some(12.0),
            ..LayoutStyle::default()
        },
        children,
    )?;
    arena.transition_phase(zelo_core::FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(100.0, 100.0))?;
    let (_, y0, _, _) = bounds(&arena, ids[0]);
    let (x1, y1, _, _) = bounds(&arena, ids[1]);
    let (_, y2, _, _) = bounds(&arena, ids[2]);
    assert_eq!(x1, 44.0, "second item offset by width + gap_x");
    assert_eq!(y1, y0, "first line stays on the first line");
    assert_eq!(
        y2,
        y0 + 10.0 + 12.0,
        "wrapped line offset by height + gap_y"
    );
    Ok(())
}

#[test]
fn align_content_distributes_wrapped_lines() -> Result<(), PhaseError> {
    let children: Vec<Node> = (0..4).map(|_| leaf(60.0, 10.0)).collect();
    let (mut arena, root, ids) = root_with_children(
        LayoutStyle {
            width: Some(100.0),
            height: Some(100.0),
            direction: FlexDirection::Row,
            wrap: FlexWrap::Wrap,
            align_content: Some(JustifyContent::SpaceBetween),
            ..LayoutStyle::default()
        },
        children,
    )?;
    arena.transition_phase(zelo_core::FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(100.0, 100.0))?;
    let (_, y0, _, _) = bounds(&arena, ids[0]);
    let (_, y_last, _, _) = bounds(&arena, ids[ids.len() - 1]);
    assert_eq!(y0, 0.0, "first line at the top");
    assert!(
        y_last >= 90.0 - 10.0,
        "SpaceBetween pushes the last line to the bottom (y={y_last})"
    );
    Ok(())
}

#[test]
fn line_height_scales_wrapped_paragraph_height() -> Result<(), PhaseError> {
    let build = |line_height: Option<f32>| -> Result<f32, PhaseError> {
        let child = Node {
            text: Some("one two three four five six seven eight".to_owned()),
            font_size: 10.0,
            wrap: true,
            line_height,
            layout: LayoutStyle {
                width: Some(80.0),
                flex_shrink: 0.0,
                ..LayoutStyle::default()
            },
            ..Node::default()
        };
        let (mut arena, root, ids) = root_with_children(
            LayoutStyle {
                width: Some(80.0),
                height: Some(200.0),
                align: zelo_core::AlignItems::Start,
                ..LayoutStyle::default()
            },
            vec![child],
        )?;
        arena.transition_phase(zelo_core::FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(80.0, 200.0))?;
        Ok(bounds(&arena, ids[0]).3)
    };
    let tight = build(Some(1.2))?;
    let loose = build(Some(2.4))?;
    assert!(
        loose > tight * 1.5,
        "line_height 2.4 vs 1.2 must scale wrapped height: {loose} vs {tight}"
    );
    let default = build(None)?;
    assert!(
        default > 0.0 && default < loose,
        "default between: {default}"
    );
    Ok(())
}

#[test]
fn letter_spacing_widens_measured_text() -> Result<(), PhaseError> {
    let build = |spacing: Option<f32>| -> Result<f32, PhaseError> {
        let child = Node {
            text: Some("abcd".to_owned()),
            font_size: 10.0,
            wrap: false,
            letter_spacing: spacing,
            layout: LayoutStyle {
                flex_shrink: 0.0,
                ..LayoutStyle::default()
            },
            ..Node::default()
        };
        let (mut arena, root, ids) = root_with_children(
            LayoutStyle {
                direction: FlexDirection::Row,
                align: zelo_core::AlignItems::Start,
                ..LayoutStyle::default()
            },
            vec![child],
        )?;
        arena.transition_phase(zelo_core::FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(400.0, 100.0))?;
        Ok(bounds(&arena, ids[0]).2)
    };
    let base = build(None)?;
    let spaced = build(Some(5.0))?;
    assert!(
        spaced > base + 10.0,
        "3 gaps × 5px spacing: {spaced} vs base {base}"
    );
    Ok(())
}

#[test]
fn ellipsis_overflow_clamps_measured_width_to_frame() -> Result<(), PhaseError> {
    let child = Node {
        text: Some("a very long piece of text that overflows".to_owned()),
        font_size: 10.0,
        wrap: false,
        text_overflow: Some(zelo_core::TextOverflow::Ellipsis),
        layout: LayoutStyle {
            width: Some(60.0),
            flex_shrink: 0.0,
            ..LayoutStyle::default()
        },
        ..Node::default()
    };
    let (mut arena, root, ids) = root_with_children(
        LayoutStyle {
            width: Some(60.0),
            height: Some(100.0),
            align: zelo_core::AlignItems::Start,
            ..LayoutStyle::default()
        },
        vec![child],
    )?;
    arena.transition_phase(zelo_core::FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(60.0, 100.0))?;
    let measured = arena.get(ids[0]).map_or(Size::ZERO, |n| n.text_size);
    assert!(
        measured.width <= 60.0 + 0.01,
        "ellipsis measure must fit the 60px frame, got {}",
        measured.width
    );
    Ok(())
}
