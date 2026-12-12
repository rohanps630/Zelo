//! Viewport-aware overlay placement (T28g): context menus clamp inside
//! the viewport using their exact panel size, popovers flip/clamp from a
//! caller-supplied size, and tooltips do the same from a supplied width.

use zelo_core::{
    Arena, FramePhase, Node, PhaseError, Point, Rect, SemanticRole, Size, compute_layout,
};
use zelo_kit::{
    ContextMenuState, El, InteractionState, MenuItem, PopoverState, Theme, col, context_menu,
    context_menu_auto, context_menu_auto_in_viewport, context_menu_in_viewport, menu_size, popover,
    popover_in_viewport, popover_with_label_in_viewport, tooltip, tooltip_in_viewport,
};

const VIEWPORT: Size = Size::new(800.0, 600.0);

fn mount_layout(el: El, viewport: Size) -> Result<Arena, PhaseError> {
    let mut arena = Arena::new();
    // Wrap (never resize) the overlay: it must keep its natural size
    // inside a viewport-sized root so laid-out bounds are meaningful.
    let root = col()
        .w(viewport.width)
        .h(viewport.height)
        .child(el)
        .mount(&mut arena)?;
    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, viewport)?;
    Ok(arena)
}

fn by_role(arena: &Arena, role: SemanticRole) -> Option<Node> {
    arena
        .iter()
        .find(|(_, node)| node.role == role)
        .map(|(_, node)| node.clone())
}

fn assert_inside(bounds: Rect, viewport: Size) {
    assert!(bounds.x >= 0.0, "left edge inside: {bounds:?}");
    assert!(bounds.y >= 0.0, "top edge inside: {bounds:?}");
    assert!(
        bounds.right() <= viewport.width + 0.01,
        "right edge inside {}: {bounds:?}",
        viewport.width
    );
    assert!(
        bounds.bottom() <= viewport.height + 0.01,
        "bottom edge inside {}: {bounds:?}",
        viewport.height
    );
}

#[test]
fn menu_size_matches_the_laid_out_panel() -> Result<(), PhaseError> {
    let theme = Theme::dark();
    let items = [
        MenuItem::new("Cut").shortcut("⌘X"),
        MenuItem::divider(),
        MenuItem::new("Copy"),
    ];
    // Plain context menu at the origin: its laid-out bounds are the
    // ground truth menu_size must reproduce exactly.
    let mut state = ContextMenuState::new();
    state.open_at(Point::new(0.0, 0.0));
    let arena = mount_layout(
        context_menu(&theme, &items, &state, |_| InteractionState::IDLE),
        VIEWPORT,
    )?;
    let panel = by_role(&arena, SemanticRole::Menu).unwrap_or_default();
    let expected = menu_size(&theme, &items);
    assert!(
        (panel.bounds.width - expected.width).abs() < 0.01,
        "width: laid out {} vs menu_size {}",
        panel.bounds.width,
        expected.width
    );
    assert!(
        (panel.bounds.height - expected.height).abs() < 0.01,
        "height: laid out {} vs menu_size {}",
        panel.bounds.height,
        expected.height
    );

    // Empty menu: padding only, no rows, no gaps.
    let empty = menu_size(&theme, &[]);
    assert_eq!(empty.width, expected.width);
    assert!(
        (empty.height - theme.space_xs * 2.0).abs() < 0.01,
        "empty menu is padding only: {empty:?}"
    );
    Ok(())
}

#[test]
fn context_menu_in_viewport_clamps_at_the_bottom_right() -> Result<(), PhaseError> {
    let theme = Theme::dark();
    let items = [
        MenuItem::new("Cut"),
        MenuItem::divider(),
        MenuItem::new("Paste"),
    ];

    // Styled form: cursor near the bottom-right corner.
    let mut state = ContextMenuState::new();
    state.open_at(Point::new(760.0, 580.0));
    let arena = mount_layout(
        context_menu_in_viewport(&theme, &items, &state, |_| InteractionState::IDLE, VIEWPORT),
        VIEWPORT,
    )?;
    let panel = by_role(&arena, SemanticRole::Menu).unwrap_or_default();
    assert_inside(panel.bounds, VIEWPORT);
    let size = menu_size(&theme, &items);
    assert!((panel.bounds.x - (VIEWPORT.width - size.width)).abs() < 0.01);
    assert!((panel.bounds.y - (VIEWPORT.height - size.height)).abs() < 0.01);

    // Auto form, same clamp.
    let arena = mount_layout(
        context_menu_auto_in_viewport(&theme, &items, &state, VIEWPORT),
        VIEWPORT,
    )?;
    let panel = by_role(&arena, SemanticRole::Menu).unwrap_or_default();
    assert_inside(panel.bounds, VIEWPORT);
    assert!((panel.bounds.x - (VIEWPORT.width - size.width)).abs() < 0.01);
    assert!((panel.bounds.y - (VIEWPORT.height - size.height)).abs() < 0.01);

    // Far from the edges the menu stays exactly at the cursor.
    let mut roomy = ContextMenuState::new();
    roomy.open_at(Point::new(40.0, 60.0));
    let arena = mount_layout(
        context_menu_auto_in_viewport(&theme, &items, &roomy, VIEWPORT),
        VIEWPORT,
    )?;
    let panel = by_role(&arena, SemanticRole::Menu).unwrap_or_default();
    assert_eq!((panel.bounds.x, panel.bounds.y), (40.0, 60.0));

    // Closed mounts nothing, viewport or not.
    let arena = mount_layout(
        context_menu_auto_in_viewport(&theme, &items, &ContextMenuState::new(), VIEWPORT),
        VIEWPORT,
    )?;
    assert!(by_role(&arena, SemanticRole::Menu).is_none());
    Ok(())
}

#[test]
fn popover_in_viewport_flips_above_and_clamps_right() -> Result<(), PhaseError> {
    let theme = Theme::dark();
    let mut state = PopoverState::new();
    state.toggle();
    // Fixed-size content: panel padding (space_md each side) makes the
    // laid-out panel 144x64, the size handed to the placement helper.
    let content = || El::new().w(120.0).h(40.0);
    let size = Size::new(120.0 + theme.space_md * 2.0, 40.0 + theme.space_md * 2.0);

    // Anchor at the bottom-right: flips above, clamps inside right edge.
    let anchor = Rect::new(720.0, 540.0, 60.0, 30.0);
    let arena = mount_layout(
        popover_in_viewport(&theme, anchor, size, VIEWPORT, &state, content()),
        VIEWPORT,
    )?;
    let panel = by_role(&arena, SemanticRole::Popover).unwrap_or_default();
    assert_inside(panel.bounds, VIEWPORT);
    assert!(
        (panel.bounds.y - (anchor.y - 4.0 - size.height)).abs() < 0.01,
        "flipped above the anchor: {:?}",
        panel.bounds
    );
    assert!(
        (panel.bounds.x - (VIEWPORT.width - size.width)).abs() < 0.01,
        "clamped inside the right edge: {:?}",
        panel.bounds
    );

    // Labelled form agrees; roomy spots keep below-anchor placement.
    let roomy = Rect::new(100.0, 100.0, 60.0, 30.0);
    let arena = mount_layout(
        popover_with_label_in_viewport(&theme, roomy, size, VIEWPORT, &state, "Help", content()),
        VIEWPORT,
    )?;
    let panel = by_role(&arena, SemanticRole::Popover).unwrap_or_default();
    assert_eq!(panel.label.as_deref(), Some("Help"));
    assert!((panel.bounds.y - (roomy.bottom() + 4.0)).abs() < 0.01);
    assert!((panel.bounds.x - roomy.x).abs() < 0.01);

    // The plain popover keeps anchor-only placement (no viewport known).
    let arena = mount_layout(popover(&theme, anchor, &state, content()), VIEWPORT)?;
    let panel = by_role(&arena, SemanticRole::Popover).unwrap_or_default();
    assert!(
        (panel.bounds.y - (anchor.bottom() + 4.0)).abs() < 0.01,
        "plain popover unchanged: {:?}",
        panel.bounds
    );

    // Closed mounts nothing.
    let arena = mount_layout(
        popover_in_viewport(
            &theme,
            anchor,
            size,
            VIEWPORT,
            &PopoverState::new(),
            content(),
        ),
        VIEWPORT,
    )?;
    assert!(by_role(&arena, SemanticRole::Popover).is_none());
    Ok(())
}

#[test]
fn tooltip_in_viewport_flips_and_clamps() -> Result<(), PhaseError> {
    let theme = Theme::dark();
    // Anchor low and right: the pill flips above (6px gap) and clamps left.
    let anchor = Rect::new(760.0, 580.0, 30.0, 14.0);
    let arena = mount_layout(
        tooltip_in_viewport(&theme, "Hint", anchor, 120.0, VIEWPORT),
        VIEWPORT,
    )?;
    let tip = arena
        .iter()
        .find(|(_, node)| node.text.as_deref() == Some("Hint"))
        .map(|(_, node)| node.clone())
        .unwrap_or_default();
    assert_inside(tip.bounds, VIEWPORT);
    // Phase 5 (D2): the pill is 28px tall now (was 22px; +6px vertical
    // padding), so the flip lands 6px higher.
    assert!(
        (tip.bounds.y - (anchor.y - 6.0 - 28.0)).abs() < 0.01,
        "flipped above with the tooltip gap: {:?}",
        tip.bounds
    );
    assert!(
        (tip.bounds.x - (VIEWPORT.width - 120.0)).abs() < 0.01,
        "clamped inside the right edge: {:?}",
        tip.bounds
    );

    // Roomy anchor: plain below-anchor placement, matching tooltip().
    let roomy = Rect::new(100.0, 100.0, 30.0, 14.0);
    let arena = mount_layout(
        tooltip_in_viewport(&theme, "Hint", roomy, 120.0, VIEWPORT),
        VIEWPORT,
    )?;
    let tip = arena
        .iter()
        .find(|(_, node)| node.text.as_deref() == Some("Hint"))
        .map(|(_, node)| node.clone())
        .unwrap_or_default();
    assert!((tip.bounds.y - (roomy.bottom() + 6.0)).abs() < 0.01);
    assert!((tip.bounds.x - roomy.x).abs() < 0.01);

    // Plain tooltip() is untouched.
    let arena = mount_layout(tooltip(&theme, "Hint", anchor), VIEWPORT)?;
    let tip = arena
        .iter()
        .find(|(_, node)| node.text.as_deref() == Some("Hint"))
        .map(|(_, node)| node.clone())
        .unwrap_or_default();
    assert!((tip.bounds.y - (anchor.bottom() + 6.0)).abs() < 0.01);
    Ok(())
}

#[test]
fn context_menu_auto_is_the_unclamped_twin() -> Result<(), PhaseError> {
    // Guard the contrast the viewport form exists for: the plain auto
    // form still lands exactly on the recorded position, even off-edge.
    let theme = Theme::dark();
    let mut state = ContextMenuState::new();
    state.open_at(Point::new(760.0, 580.0));
    let arena = mount_layout(
        context_menu_auto(&theme, &[MenuItem::new("Cut")], &state),
        VIEWPORT,
    )?;
    let panel = by_role(&arena, SemanticRole::Menu).unwrap_or_default();
    assert_eq!((panel.bounds.x, panel.bounds.y), (760.0, 580.0));
    Ok(())
}
