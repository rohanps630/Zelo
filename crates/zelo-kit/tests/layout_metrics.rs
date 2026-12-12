//! Phase 4 layout/container geometry (C1–C8, H11): arena bounds, not
//! screenshots. Every assertion here fails on the pre-Phase-4 tree
//! (fields sized to placeholders, 260px panels over 152px triggers,
//! 16px-tall captions at the wrong edge, 6px splitter bars, flush
//! scroll rows, a bar-less VirtualList, a borderless disclosure body,
//! and the 36/30/28/32/38 height scatter) — see `evidence/phase-4`.

use zelo_core::{Arena, FramePhase, NodeId, PhaseError, SemanticRole, Size, compute_layout};
use zelo_kit::{
    ComboboxState, El, ScrollState, SplitOrientation, SplitState, TextEdit, Theme, badge, col,
    combobox_auto, dropdown_panel_width, field_column_width, field_with_width, progress,
    scroll_view, scroll_view_stateful, select_auto, select_menu_auto, split_pane_auto, text,
};

const EPS: f32 = 0.6;

fn mount(el: El, width: f32, height: f32) -> Result<(Arena, NodeId), PhaseError> {
    let mut arena = Arena::new();
    // Wrap (never re-size `el`): a widget's own width is part of the
    // geometry under test.
    let root = col().w(width).h(height).child(el).mount(&mut arena)?;
    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(width, height))?;
    Ok((arena, root))
}

fn by_text(arena: &Arena, label: &str) -> Option<(NodeId, zelo_core::Rect)> {
    arena
        .iter()
        .find(|(_, n)| n.visible && n.text.as_deref() == Some(label))
        .map(|(id, n)| (id, n.bounds))
}

fn by_label(arena: &Arena, label: &str) -> Option<(NodeId, zelo_core::Rect)> {
    arena
        .iter()
        .find(|(_, n)| n.visible && n.label.as_deref() == Some(label))
        .map(|(id, n)| (id, n.bounds))
}

fn by_role(arena: &Arena, role: SemanticRole) -> Option<(NodeId, zelo_core::Rect)> {
    arena
        .iter()
        .find(|(_, n)| n.visible && n.role == role)
        .map(|(id, n)| (id, n.bounds))
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= EPS
}

/// C1: one field column — every field pins to `field_column_width`,
/// at desktop width and shrunk at 320-derived widths.
#[test]
fn fields_share_one_column_and_shrink_to_fit() -> Result<(), Box<dyn std::error::Error>> {
    let theme = Theme::dark();
    assert_eq!(
        field_column_width(&theme, 900.0),
        480.0,
        "capped at field_max_w"
    );
    assert_eq!(
        field_column_width(&theme, 252.0),
        252.0,
        "shrinks to the container"
    );
    assert_eq!(field_column_width(&theme, f32::NAN), 480.0);

    for width in [800.0_f32, 320.0] {
        let col_w = field_column_width(&theme, width - theme.space_lg * 2.0);
        let (arena, _) = mount(
            col().gap(theme.space_md).children([
                field_with_width(
                    &theme,
                    "Full name",
                    true,
                    TextEdit::single_line()
                        .with_placeholder("Full name")
                        .view_auto(&theme, true),
                    Some("As it appears on invoices."),
                    None,
                    col_w,
                ),
                field_with_width(
                    &theme,
                    "Email",
                    true,
                    TextEdit::single_line()
                        .with_placeholder("you@example.com")
                        .view_auto(&theme, true),
                    Some("We never share your address."),
                    None,
                    col_w,
                ),
                field_with_width(
                    &theme,
                    "Plan",
                    false,
                    select_auto(&theme, "Choose a plan", None, true),
                    Some("Pick a plan."),
                    None,
                    col_w,
                ),
            ]),
            width,
            400.0,
        )?;
        let mut rects = Vec::new();
        for (_, node) in arena.iter() {
            if matches!(node.role, SemanticRole::TextInput | SemanticRole::ComboBox) {
                rects.push(node.bounds);
            }
        }
        assert_eq!(rects.len(), 3, "three controls at {width}px: {rects:?}");
        for rect in &rects {
            assert!(
                close(rect.width, col_w),
                "field width {} != column {col_w} at {width}px",
                rect.width
            );
            assert!(close(rect.x, rects[0].x), "shared left edge at {width}px");
            assert!(
                rect.right() <= width + EPS,
                "column fits {width}px: right {}",
                rect.right()
            );
        }
    }
    Ok(())
}

/// C2: panel = trigger width, in the helper and in the mounted widgets.
#[test]
fn dropdown_panels_match_trigger_width() -> Result<(), Box<dyn std::error::Error>> {
    let theme = Theme::dark();
    assert_eq!(dropdown_panel_width(152.0, 1280.0), 152.0);
    assert_eq!(
        dropdown_panel_width(480.0, 320.0),
        304.0,
        "clamped inside 320"
    );

    // Select panel at the trigger width the catalog passes.
    let width = dropdown_panel_width(152.0, 1280.0);
    let (arena, _) = mount(
        select_menu_auto(&theme, &["Alpha", "Beta"], None, width),
        400.0,
        300.0,
    )?;
    let (_, panel) = by_role(&arena, SemanticRole::Menu).ok_or("select panel")?;
    assert!(
        close(panel.width, 152.0),
        "panel {} != trigger 152",
        panel.width
    );

    // Combobox: trigger and panel share the width by construction.
    let mut state = ComboboxState::default();
    state.toggle();
    let (arena, _) = mount(
        combobox_auto(
            &theme,
            "Pick a framework",
            &["egui", "iced"],
            300.0,
            &state,
            true,
        ),
        500.0,
        300.0,
    )?;
    let (_, trigger) = by_label(&arena, "Pick a framework").ok_or("combobox trigger")?;
    let (_, panel) = by_role(&arena, SemanticRole::Menu).ok_or("combobox panel")?;
    assert!(close(trigger.width, 300.0), "trigger {}", trigger.width);
    assert!(close(panel.width, trigger.width), "panel == trigger width");
    Ok(())
}

/// C3: badge fit-content; progress caption flush with the bar's start.
#[test]
fn badge_fits_content_and_caption_aligns_with_bar() -> Result<(), Box<dyn std::error::Error>> {
    let theme = Theme::dark();
    let (arena, _) = mount(
        col().w(206.0).children([
            badge(&theme, "In progress", true).align_self(zelo_core::AlignSelf::Start),
            progress(&theme, 0.62, 160.0),
        ]),
        300.0,
        160.0,
    )?;
    let (_, badge_rect) = by_text(&arena, "In progress").ok_or("badge")?;
    assert!(
        badge_rect.width < 120.0,
        "badge {}px for ~70px of text (was stretched to the column)",
        badge_rect.width
    );
    assert!(
        badge_rect.width > 60.0,
        "badge still wraps its text: {}",
        badge_rect.width
    );
    let (_, bar) = by_role(&arena, SemanticRole::ProgressBar).ok_or("bar")?;
    let (_, caption) = by_text(&arena, "62%").ok_or("caption")?;
    assert!(
        close(caption.x, bar.x),
        "caption left {} == bar left {}",
        caption.x,
        bar.x
    );
    assert!(caption.width < bar.width, "caption node fits its text");
    Ok(())
}

/// C4: 1px line in a >=8px hit strip, both orientations; drag math intact.
#[test]
fn splitter_is_a_hairline_in_a_wide_hit_strip() -> Result<(), Box<dyn std::error::Error>> {
    let theme = Theme::dark();
    for orientation in [SplitOrientation::Horizontal, SplitOrientation::Vertical] {
        let (arena, _) = mount(
            split_pane_auto(
                &theme,
                orientation,
                "Split",
                &SplitState::new(0.5),
                text("Left"),
                text("Right"),
            ),
            400.0,
            200.0,
        )?;
        let (handle_id, handle) = by_label(&arena, "Split").ok_or("split handle")?;
        let line_id = arena
            .get(handle_id)
            .and_then(|n| n.children.first().copied())
            .ok_or("line child")?;
        let line = arena.get(line_id).map(|n| n.bounds).unwrap_or_default();
        match orientation {
            SplitOrientation::Horizontal => {
                assert!(
                    close(handle.width, 12.0) && handle.width >= 8.0,
                    "hit strip w={}",
                    handle.width
                );
                assert!(
                    close(line.width, theme.border_hairline),
                    "1px line w={}",
                    line.width
                );
                assert!(close(line.height, handle.height), "line spans the strip");
            }
            SplitOrientation::Vertical => {
                assert!(
                    close(handle.height, 12.0) && handle.height >= 8.0,
                    "hit strip h={}",
                    handle.height
                );
                assert!(
                    close(line.height, theme.border_hairline),
                    "1px line h={}",
                    line.height
                );
                assert!(close(line.width, handle.width), "line spans the strip");
            }
        }
    }
    Ok(())
}

/// C5: scroll containers inset their content by `scroll_pad`.
#[test]
fn scroll_containers_inset_by_the_shared_pad() -> Result<(), Box<dyn std::error::Error>> {
    let theme = Theme::dark();
    let pad = theme.scroll_pad;
    assert!(
        pad >= theme.focus_gap + theme.border_thick,
        "pad reserves ring reach"
    );

    let content = || {
        col().gap(4.0).children(
            (0..8)
                .map(|i| text(format!("Row {i}")).font_size(theme.font_sm))
                .collect::<Vec<_>>(),
        )
    };
    // Stateful: first row insets left+top by the pad at offset 0.
    let mut state = ScrollState::new(400.0).with_viewport(120.0);
    let _ = state.scroll_to(0.0);
    let (arena, root) = mount(
        col()
            .w(300.0)
            .child(scroll_view_stateful(&theme, 120.0, &state, content())),
        300.0,
        200.0,
    )?;
    let frame = arena
        .get(root)
        .and_then(|n| n.children.first().copied())
        .and_then(|id| arena.get(id))
        .map(|n| n.bounds)
        .unwrap_or_default();
    let (_, first) = by_text(&arena, "Row 0").ok_or("first row")?;
    assert!(
        close(first.x, frame.x + pad),
        "row x {} != frame+pad {}",
        first.x,
        frame.x + pad
    );
    assert!(
        close(first.y, frame.y + pad),
        "row y {} != frame+pad {}",
        first.y,
        frame.y + pad
    );

    // Stateless clip: same inset.
    let (arena, root) = mount(
        col().w(300.0).child(scroll_view(&theme, 120.0, content())),
        300.0,
        200.0,
    )?;
    let frame = arena
        .get(root)
        .and_then(|n| n.children.first().copied())
        .and_then(|id| arena.get(id))
        .map(|n| n.bounds)
        .unwrap_or_default();
    let (_, first) = by_text(&arena, "Row 0").ok_or("first row")?;
    assert!(
        close(first.x, frame.x + pad),
        "stateless row x {} != frame+pad",
        first.x
    );
    Ok(())
}
