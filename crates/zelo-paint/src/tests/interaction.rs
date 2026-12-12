//! Interaction-state emission: descendant inheritance, caret gating.

use super::*;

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

    // Pressed parent: grandchild paints the ACTIVE fill, but the BORDER
    // is the focus colour — Phase 3/B3 made borders focus-first, so a
    // focused control under a press keeps its ring colour. (The parent
    // is focused from birth in this fixture.)
    let (fill, border) = with_emitted(&arena, root, None, Some(parent), |list| {
        (fill_at(list, leaf_rect), border_at(list, leaf_rect))
    });
    assert_eq!(fill, Some(green), "press fill inherits");
    assert_eq!(
        border,
        Some((3.0, yellow)),
        "focus border wins over press border"
    );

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

fn ring_rects(list: &PaintList<'_>, fill: Rect) -> Vec<Rect> {
    list.commands()
        .iter()
        .filter_map(|command| match command {
            PaintCommand::RoundedRect {
                rect,
                fill: rounded_fill,
                border_width,
                ..
            } if *rect != fill && *border_width > 0.0 && rounded_fill.a == 0 => Some(*rect),
            _ => None,
        })
        .collect()
}

#[test]
fn outer_focus_ring_paints_outside_bounds_and_expands_dirty_regions()
-> Result<(), zelo_core::PhaseError> {
    // Phase 3 focus system: the ring is a transparent-filled stroked
    // rect expanded past the bounds by gap+width, painted only while
    // (effectively) focused; dirty regions always include its reach so
    // the frame that loses focus erases it and the frame that gains it
    // repaints it.
    let magenta = Color::rgb(255, 0, 255);
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            width: Some(300.0),
            height: Some(160.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let button = arena.insert(Node {
        focusable: true,
        label: Some("Ringed".to_owned()),
        interaction_styles: Some(Box::new(zelo_core::InteractionStyles {
            focus_ring_width: Some(2.0),
            focus_ring_color: Some(magenta),
            focus_ring_gap: Some(2.0),
            ..zelo_core::InteractionStyles::default()
        })),
        layout: LayoutStyle {
            width: Some(120.0),
            height: Some(40.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    arena.append_child(root, button)?;
    arena.transition_phase(FramePhase::LayoutFlush)?;
    zelo_core::compute_layout(&mut arena, root, Size::new(300.0, 160.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    let rect = arena.get(button).map(|n| n.bounds).unwrap_or_default();
    let mut paint = PaintArena::new();

    // Unfocused baseline frame committed, then focus moves and the
    // button alone is marked PAINT (what the runtime's B1 fix does).
    {
        let mut list = paint.begin_frame(1.0);
        let _ = emit_arena_regions(&arena, root, &mut list);
    }
    arena.transition_phase(FramePhase::InputMutation)?;
    arena.clear_all_dirty()?;
    arena.commit_paint()?;
    zelo_core::set_focus(&mut arena, Some(button))?;
    arena.mark_dirty(button, zelo_core::DirtyFlags::PAINT)?;
    arena.transition_phase(FramePhase::LayoutFlush)?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;

    {
        let mut list = paint.begin_frame(1.0);
        let mut regions = DirtyRegions::new();
        emit_arena_with_interaction(&arena, root, &mut list, &mut regions, None, None);
        let rings = ring_rects(&list, rect);
        assert_eq!(rings.len(), 1, "focused node paints one ring: {rings:?}");
        let ring = rings.first().copied().unwrap_or_default();
        assert_eq!(
            ring,
            Rect::new(
                rect.x - 4.0,
                rect.y - 4.0,
                rect.width + 8.0,
                rect.height + 8.0
            ),
            "ring sits 2px gap + 2px stroke outside the bounds"
        );
        let dirty = regions.bounding_rect();
        assert!(
            dirty.contains(Point::new(rect.x - 3.0, rect.y - 3.0))
                && dirty.contains(Point::new(
                    rect.x + rect.width + 3.0,
                    rect.y + rect.height + 3.0
                )),
            "dirty regions cover the ring reach: {dirty:?}"
        );
    }

    // Losing focus: no ring command, but the dirty region still covers
    // the reach so the stale ring pixels erase.
    arena.transition_phase(FramePhase::InputMutation)?;
    arena.clear_all_dirty()?;
    arena.commit_paint()?;
    zelo_core::set_focus(&mut arena, Option::<NodeId>::None)?;
    arena.mark_dirty(button, zelo_core::DirtyFlags::PAINT)?;
    arena.transition_phase(FramePhase::LayoutFlush)?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    let mut list = paint.begin_frame(1.0);
    let mut regions = DirtyRegions::new();
    emit_arena_with_interaction(&arena, root, &mut list, &mut regions, None, None);
    assert!(
        ring_rects(&list, rect).is_empty(),
        "unfocused node paints no ring"
    );
    assert!(
        regions
            .bounding_rect()
            .contains(Point::new(rect.x - 3.0, rect.y - 3.0)),
        "losing focus still dirties the ring reach: {:?}",
        regions.bounding_rect()
    );
    Ok(())
}
