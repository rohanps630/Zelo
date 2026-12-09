//! Headless performance and rendering checks for the virtualized list and text editing.

use std::time::{Duration, Instant};

use zelo_core::{
    Arena, Color, Edges, FlexDirection, FramePhase, LayoutStyle, Node, NodeId, Overflow, Size,
    TextAlign, compute_layout,
};
use zelo_harness::{HeadlessSession, check_invariants};
use zelo_kit::{TextEdit, Theme, VirtualList, col, text};

const ROWS: usize = 100_000;
const ROW_HEIGHT: f32 = 28.0;
const VIEWPORT: Size = Size::new(600.0, 400.0);

fn build_frame(list: &VirtualList) -> Result<(Arena, NodeId), Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let root = col()
        .p(0.0)
        .w(VIEWPORT.width)
        .h(VIEWPORT.height)
        .bg(Color::rgb(16, 17, 20))
        .mount(&mut arena)?;
    let mounted = list.mount_into(&mut arena, root, |index| {
        text(format!("Row {index}"))
            .font_size(13.0)
            .fg(Color::rgb(230, 232, 236))
            .px(12.0, 6.0)
    })?;
    assert!(mounted <= 40, "only viewport rows mount: {mounted}");
    Ok((arena, root))
}

#[test]
fn hundred_thousand_row_list_lays_out_and_renders_within_budget()
-> Result<(), Box<dyn std::error::Error>> {
    let mut list = VirtualList::new(ROWS, ROW_HEIGHT).with_overscan(2);
    list.set_viewport_height(VIEWPORT.height);

    let mut session = HeadlessSession::new(VIEWPORT, 1.0);
    let mut layout_budget = Duration::ZERO;
    let mut render_budget = Duration::ZERO;
    let mut worst_nodes = 0usize;

    for offset in [0.0_f32, 1_400_000.0, 2_799_600.0] {
        list.scroll_to_offset(offset);
        let (mut arena, root) = build_frame(&list)?;
        worst_nodes = worst_nodes.max(arena.len());

        arena.transition_phase(FramePhase::LayoutFlush)?;
        let layout_start = Instant::now();
        compute_layout(&mut arena, root, VIEWPORT)?;
        let layout_time = layout_start.elapsed();

        arena.transition_phase(FramePhase::PaintReadOnly)?;
        // The first frame is a cold glyph-atlas miss; measure the steady-state repaint.
        session.render_arena(&arena, root, Color::rgb(16, 17, 20));
        let render_start = Instant::now();
        session.render_arena(&arena, root, Color::rgb(16, 17, 20));
        let render_time = render_start.elapsed();
        arena.transition_phase(FramePhase::InputMutation)?;

        let violations = check_invariants(&arena, session.viewport_rect());
        assert!(violations.is_empty(), "{violations:?}");
        assert!(session.encode_png()?.starts_with(&[137, 80, 78, 71]));

        layout_budget = layout_budget.max(layout_time);
        render_budget = render_budget.max(render_time);
    }

    assert!(
        worst_nodes <= 48,
        "arena stays viewport-sized, not row-sized: {worst_nodes} nodes"
    );

    // Laying out a 100,000-row list is a viewport-sized operation, never row-sized.
    // Debug layout is unoptimised; the limit still catches row-sized blowups
    // (which would take seconds) without flaking on loaded runners.
    let layout_limit = if cfg!(debug_assertions) {
        Duration::from_millis(50)
    } else {
        Duration::from_millis(1)
    };
    assert!(
        layout_budget < layout_limit,
        "layout took {layout_budget:?}"
    );
    // A warm repaint only blends cached glyph masks; debug builds are much slower
    // than release because the per-pixel loops are unoptimised.
    let render_limit = if cfg!(debug_assertions) {
        Duration::from_millis(80)
    } else {
        Duration::from_millis(1)
    };
    assert!(
        render_budget < render_limit,
        "render took {render_budget:?}"
    );
    Ok(())
}

#[test]
fn scrolling_the_virtual_list_only_remounts_the_viewport() -> Result<(), Box<dyn std::error::Error>>
{
    let mut list = VirtualList::new(ROWS, ROW_HEIGHT).with_overscan(0);
    list.set_viewport_height(VIEWPORT.height);
    let (first, _) = build_frame(&list)?;
    let first_nodes = first.len();

    list.scroll_to_index(90_000);
    let (second, _) = build_frame(&list)?;
    assert_eq!(
        second.len(),
        first_nodes,
        "the arena size never grows with rows"
    );

    let range = list.visible_range();
    assert!(range.start <= 90_000 && range.end > 90_000);
    assert!(range.len() <= 24, "range={range:?}");
    Ok(())
}

#[test]
fn selected_text_input_renders_a_highlight_and_glyphs() -> Result<(), Box<dyn std::error::Error>> {
    let theme = Theme::dark();
    let mut edit = TextEdit::single_line()
        .with_text("Selectable text ✓")
        .with_placeholder("Type here");
    edit.select_all();

    let mut arena = Arena::new();
    let root = col()
        .p(12.0)
        .gap(8.0)
        .w(320.0)
        .h(120.0)
        .bg(theme.bg)
        .mount(&mut arena)?;
    let input = edit.mount(&mut arena, &theme)?;
    arena.append_child(root, input)?;

    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(320.0, 120.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;

    let mut session = HeadlessSession::new(Size::new(320.0, 120.0), 2.0);
    let violations = check_invariants(&arena, session.viewport_rect());
    assert!(violations.is_empty(), "{violations:?}");
    session.render_arena(&arena, root, theme.bg);

    let surface = session.renderer().surface();
    let mut highlighted = 0usize;
    let mut glyphs = 0usize;
    for y in 0..surface.height() {
        for x in 0..surface.width() {
            if let Some(px) = surface.pixel_at(x, y) {
                // The highlight is the only blue-dominant band in the well.
                if px.b > 110 && px.b > px.r.saturating_add(40) && px.g > px.r {
                    highlighted += 1;
                }
                if px.r > 200 && px.g > 200 && px.b > 200 {
                    glyphs += 1;
                }
            }
        }
    }
    assert!(
        highlighted > 200,
        "selection highlight pixels: {highlighted}"
    );
    assert!(glyphs > 50, "glyph pixels: {glyphs}");
    Ok(())
}

#[test]
fn textarea_edits_multiline_text_with_undo_and_ime() -> Result<(), Box<dyn std::error::Error>> {
    let theme = Theme::light();
    let mut area = TextEdit::multiline().with_placeholder("Message");
    area.insert("hello\nwörld 🎉");
    area.set_cursor(0);
    area.move_line_end(true);
    assert_eq!(area.cursor(), 5);
    assert_eq!(
        area.selection(),
        Some((0, 5)),
        "extend selects to the line end"
    );
    area.move_line_end(false);
    assert_eq!(
        area.selection(),
        None,
        "plain movement collapses the selection"
    );
    area.backspace();
    assert_eq!(area.text(), "hell\nwörld 🎉");
    area.undo();
    assert_eq!(area.text(), "hello\nwörld 🎉");
    let end = area.text().len();
    area.set_cursor(end);
    area.set_preedit(Some("かいぎょう"), None);
    area.commit_preedit();
    assert_eq!(area.text(), "hello\nwörld 🎉かいぎょう");

    let mut arena = Arena::new();
    let root = col()
        .p(12.0)
        .w(320.0)
        .h(160.0)
        .bg(theme.bg)
        .mount(&mut arena)?;
    let input = area.mount(&mut arena, &theme)?;
    arena.append_child(root, input)?;

    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(320.0, 160.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;

    let mut session = HeadlessSession::new(Size::new(320.0, 160.0), 1.0);
    session.render_arena(&arena, root, theme.bg);
    assert!(session.encode_png()?.len() > 100);
    Ok(())
}

#[test]
fn clipped_rows_never_paint_outside_the_scroll_viewport() -> Result<(), Box<dyn std::error::Error>>
{
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            direction: FlexDirection::Column,
            overflow: Overflow::Hidden,
            padding: Edges::all(10.0),
            ..LayoutStyle::default()
        },
        bg_color: Some(Color::rgb(30, 30, 30)),
        ..Node::default()
    })?;
    let tall = arena.insert(Node {
        layout: LayoutStyle {
            height: Some(400.0),
            ..LayoutStyle::default()
        },
        bg_color: Some(Color::rgb(200, 40, 40)),
        text: Some("Clipped".to_owned()),
        text_align: TextAlign::End,
        ..Node::default()
    })?;
    arena.append_child(root, tall)?;

    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(120.0, 60.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;

    let mut session = HeadlessSession::new(Size::new(120.0, 60.0), 1.0);
    session.render_arena(&arena, root, Color::rgb(10, 10, 10));

    let surface = session.renderer().surface();
    let bottom = surface.pixel_at(60, surface.height() - 1);
    assert!(
        bottom.is_some_and(|px| px.r < 100),
        "content below the clip is not painted: {bottom:?}"
    );
    Ok(())
}
