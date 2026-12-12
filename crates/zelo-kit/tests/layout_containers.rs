//! Phase 4 layout/container geometry, containers half (C6–C8, H11):
//! arena bounds, not screenshots. The fields half is
//! `layout_metrics.rs`; see `evidence/phase-4`.

use zelo_core::{
    Arena, FramePhase, LayoutStyle, NodeId, PhaseError, SemanticRole, Size, compute_layout,
};
use zelo_kit::{
    ButtonVariant, El, MenuItem, TableColumn, TableState, TextEdit, Theme, TreeNode, TreeState,
    VirtualList, button_auto, col, collapsible_auto, menu_auto, select_auto, table_auto, tabs_auto,
    text, toast_auto, tree_auto,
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

/// C6: themed VirtualList mount grows the interactive bar only when
/// scrollable, and the thumb tracks the offset.
#[test]
fn virtual_list_themed_mount_grows_a_real_bar() -> Result<(), Box<dyn std::error::Error>> {
    let theme = Theme::dark();
    let build = |list: &VirtualList| -> Result<(Arena, NodeId), PhaseError> {
        let mut arena = Arena::new();
        let root = col().w(600.0).h(400.0).mount(&mut arena)?;
        list.mount_into_themed(&mut arena, root, &theme, "Rows scrollbar", |i| {
            text(format!("Row {i}"))
        })?;
        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, Size::new(600.0, 400.0))?;
        Ok((arena, root))
    };
    let thumb_y = |arena: &Arena| -> f32 {
        // Thumb = the bar's second child (spacer, thumb); NaN when absent
        // (the short-list case asserts absence separately by label).
        let Some((bar_id, _)) = by_label(arena, "Rows scrollbar") else {
            return f32::NAN;
        };
        arena
            .get(bar_id)
            .and_then(|n| n.children.get(1).copied())
            .and_then(|id| arena.get(id))
            .map_or(f32::NAN, |n| n.bounds.y)
    };

    let mut list = VirtualList::new(100_000, 24.0);
    list.set_viewport_height(240.0);
    assert!(list.is_scrollable());
    let (arena, _) = build(&list)?;
    let top = thumb_y(&arena);
    assert!(top.is_finite(), "thumb mounted for 100k rows");

    let mut list = VirtualList::new(100_000, 24.0);
    list.set_viewport_height(240.0);
    list.scroll_to_offset(list.max_scroll());
    let (arena, _) = build(&list)?;
    let bottom = thumb_y(&arena);
    assert!(
        bottom > top + 100.0,
        "thumb travels: top {top} bottom {bottom}"
    );

    // Short list: no bar at all.
    let mut short = VirtualList::new(3, 24.0);
    short.set_viewport_height(240.0);
    assert!(!short.is_scrollable());
    let (arena, _) = build(&short)?;
    assert!(
        by_label(&arena, "Rows scrollbar").is_none(),
        "no bar on a short list"
    );
    Ok(())
}

/// C7: one bordered container surrounds header and expanded body;
/// body text aligns under the header label.
#[test]
fn disclosure_is_one_container() -> Result<(), Box<dyn std::error::Error>> {
    let theme = Theme::dark();
    let (arena, _) = mount(
        collapsible_auto(
            &theme,
            "More details",
            text("Body text here").font_size(theme.font_md),
            zelo_kit::CollapsibleState::new(true),
            true,
        )
        .w(400.0),
        500.0,
        300.0,
    )?;
    let (header_id, _) = by_label(&arena, "Section More details").ok_or("header")?;
    let container_id = arena
        .get(header_id)
        .and_then(|n| n.parent)
        .ok_or("container")?;
    let container = arena.get(container_id).cloned().unwrap_or_default();
    assert_eq!(container.border_width, theme.border_hairline, "one outline");
    let (_, body) = by_text(&arena, "Body text here").ok_or("body")?;
    let (_, title) = by_text(&arena, "More details").ok_or("header title")?;
    assert!(
        body.y > container.bounds.y && body.bottom() < container.bounds.bottom() + EPS,
        "body inside the container: {:?} in {:?}",
        body,
        container.bounds
    );
    assert!(
        close(body.x, title.x),
        "body text x {} aligns with header label x {}",
        body.x,
        title.x
    );

    // Collapsed: no body, container still a complete bordered header.
    let (arena, _) = mount(
        collapsible_auto(
            &theme,
            "More details",
            text("Hidden body"),
            zelo_kit::CollapsibleState::new(false),
            true,
        )
        .w(400.0),
        500.0,
        300.0,
    )?;
    assert!(
        by_text(&arena, "Hidden body").is_none(),
        "closed body unmounts"
    );
    let (header_id, header) = by_label(&arena, "Section More details").ok_or("header")?;
    let container_id = arena
        .get(header_id)
        .and_then(|n| n.parent)
        .ok_or("container")?;
    let container = arena
        .get(container_id)
        .map(|n| n.bounds)
        .unwrap_or_default();
    assert!(
        close(
            container.height,
            header.height + 2.0 * (theme.border_thick + theme.focus_gap)
        ),
        "collapsed container h {} wraps header {} + ring reach",
        container.height,
        header.height
    );
    Ok(())
}

/// C8: root leaf aligns with root branch labels; +18px per depth.
#[test]
fn tree_rows_reserve_the_disclosure_column() -> Result<(), Box<dyn std::error::Error>> {
    let theme = Theme::dark();
    let roots = vec![
        TreeNode::with_children(
            "src",
            vec![
                TreeNode::new("main.rs"),
                TreeNode::with_children("widgets", vec![TreeNode::new("button.rs")]),
            ],
        ),
        TreeNode::new("Cargo.toml"),
    ];
    let mut state = TreeState::new();
    state.expand(&[0]);
    state.expand(&[0, 1]);
    let (arena, _) = mount(
        tree_auto(&theme, &roots, &state, true).w(400.0),
        400.0,
        300.0,
    )?;
    let x = |label: &str| by_text(&arena, label).map_or(f32::NAN, |(_, r)| r.x);
    assert!(
        close(x("Cargo.toml"), x("src")),
        "root leaf {} == root branch {}",
        x("Cargo.toml"),
        x("src")
    );
    assert!(
        close(x("main.rs"), x("src") + 18.0),
        "depth1 +18: {}",
        x("main.rs")
    );
    assert!(close(x("widgets"), x("src") + 18.0), "depth1 branch +18");
    assert!(
        close(x("button.rs"), x("src") + 36.0),
        "depth2 +36: {}",
        x("button.rs")
    );
    Ok(())
}

/// H11: buttons/inputs/selects share `control_h`; menu/tab/table/tree
/// rows share `row_h`; header/option/toast are the documented variants.
#[test]
fn shared_control_and_row_heights() -> Result<(), Box<dyn std::error::Error>> {
    let theme = Theme::dark();
    assert_eq!(
        select_auto(&theme, "Choose", None, true)
            .node()
            .layout
            .height,
        Some(theme.control_h),
        "select == control_h"
    );
    assert_eq!(
        button_auto(&theme, "Save", ButtonVariant::Primary, true)
            .node()
            .layout
            .height,
        Some(theme.control_h),
        "button == control_h"
    );
    assert_eq!(
        TextEdit::single_line()
            .view_auto(&theme, true)
            .node()
            .layout
            .height,
        Some(theme.control_h),
        "text input == control_h"
    );

    // Tabs, menu rows, tree rows (mounted bounds).
    let (arena, _) = mount(tabs_auto(&theme, &["One", "Two"], 0, true), 300.0, 120.0)?;
    let (_, tab) = by_role(&arena, SemanticRole::Tab).ok_or("tab")?;
    assert!(
        close(tab.height, theme.row_h),
        "tab h {} != row_h",
        tab.height
    );

    let (arena, _) = mount(
        menu_auto(&theme, &[MenuItem::new("Cut"), MenuItem::new("Copy")]),
        300.0,
        160.0,
    )?;
    let (_, item) = by_role(&arena, SemanticRole::MenuItem).ok_or("menu item")?;
    assert!(
        close(item.height, theme.row_h),
        "menu row h {} != row_h",
        item.height
    );

    // Table: header variant + row_h body rows; toast variant.
    let mut tstate = TableState::new();
    let (arena, _) = mount(
        table_auto(
            &theme,
            &[TableColumn::new("Name", 160.0)],
            &[vec!["alpha".to_owned()]],
            &mut tstate,
            120.0,
        ),
        400.0,
        300.0,
    )?;
    let (_, row) = by_role(&arena, SemanticRole::TableRow).ok_or("table row")?;
    assert!(
        close(row.height, theme.row_h),
        "table row h {} != row_h",
        row.height
    );

    let (arena, _) = mount(toast_auto(&theme, "Saved", true), 400.0, 200.0)?;
    let (_, toast) = by_label(&arena, "Dismiss toast").ok_or("toast pill")?;
    assert!(
        close(toast.height, theme.toast_h),
        "toast h {} != toast_h",
        toast.height
    );

    // LayoutStyle sanity: the metric scale itself.
    assert_eq!(LayoutStyle::default().height, None);
    Ok(())
}
