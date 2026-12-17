//! Parity checks for the remaining declarative `*_auto` widgets: each
//! mounts into an arena and the painted parts carry the same declarative
//! styles the styled form would compute from a hovered/pressed/focused
//! `InteractionState`.

use zelo_core::{
    Arena, Color, FlexDirection, FontFamily, NodeId, PhaseError, SemanticRole, TextAlign,
};
use zelo_kit::{
    AccordionState, CollapsibleState, ColorPickerState, ComboboxState, ContextMenuState, El,
    MenuItem, NumberInputState, RangeSliderState, ScrollState, SplitOrientation, SplitState,
    TableColumn, TableState, TextEdit, Theme, TreeNode, TreeState, accordion_auto,
    collapsible_auto, color_picker_auto, combobox_auto, context_menu_auto, number_input_auto,
    range_slider_auto, scrollbar_interactive_auto, split_pane_auto, table_auto, text, tree_auto,
};

fn mount(el: El) -> Result<(Arena, NodeId), PhaseError> {
    let mut arena = Arena::new();
    let id = el.mount(&mut arena)?;
    Ok((arena, id))
}

fn node_at(arena: &Arena, id: NodeId) -> zelo_core::Node {
    let node = arena.get(id).cloned().unwrap_or_default();
    assert!(arena.get(id).is_some(), "mounted node exists");
    node
}

fn child(arena: &Arena, parent: NodeId, index: usize) -> NodeId {
    let found = arena
        .get(parent)
        .and_then(|parent| parent.children.get(index).copied());
    assert!(found.is_some(), "child {index} exists");
    found.unwrap_or_default()
}

fn find_role(arena: &Arena, role: SemanticRole) -> Option<NodeId> {
    arena
        .iter()
        .find(|(_, node)| node.role == role)
        .map(|(id, _)| id)
}

fn styles(node: &zelo_core::Node) -> zelo_core::InteractionStyles {
    assert!(
        node.interaction_styles.is_some(),
        "auto parts carry declarative styles"
    );
    node.interaction_styles
        .as_deref()
        .copied()
        .unwrap_or_default()
}

#[test]
fn table_and_tree_rows_declare_hover_styles() -> Result<(), PhaseError> {
    let theme = Theme::dark();
    let columns = [TableColumn::new("Name", 120.0)];
    let rows = vec![vec!["alpha".to_owned()], vec!["beta".to_owned()]];
    let mut state = TableState::new();
    state.select(Some(1));
    let (arena, root) = mount(table_auto(&theme, &columns, &rows, &mut state, 120.0))?;
    // root -> [header, divider, body scroll view -> pad wrapper -> col -> rows]
    // (Phase 4, C5: the scroll view wraps its content in a pad wrapper;
    // the table passes pad 0 and pads at the container instead.)
    let body = child(&arena, root, 2);
    let wrapper = child(&arena, body, 0);
    let list = child(&arena, wrapper, 0);
    let row0 = node_at(&arena, child(&arena, list, 0));
    let row1 = node_at(&arena, child(&arena, list, 1));
    assert_eq!(row0.bg_color, Some(theme.surface), "even row zebra");
    assert_eq!(styles(&row0).hover_bg, Some(theme.surface_hover));
    assert_eq!(row1.bg_color, Some(theme.accent_subtle), "selected row");
    assert_eq!(
        styles(&row1).hover_bg,
        Some(theme.accent_subtle),
        "selected row does not hover-shift"
    );
    assert_eq!(
        styles(&row0).focus_border_color,
        Some(theme.focus_ring),
        "row focus ring"
    );

    let roots = [TreeNode::with_children(
        "src",
        vec![TreeNode::new("main.rs")],
    )];
    let tree_state = TreeState::default();
    let (arena, root) = mount(tree_auto(&theme, &roots, &tree_state, true))?;
    let row = node_at(&arena, child(&arena, root, 0));
    assert_eq!(row.role, SemanticRole::TreeItem);
    assert_eq!(styles(&row).hover_bg, Some(theme.surface_hover));
    assert_eq!(styles(&row).active_bg, Some(theme.surface_active));
    assert_eq!(styles(&row).focus_border_color, Some(theme.focus_ring));
    Ok(())
}

#[test]
fn split_handle_and_scrollbar_thumb_declare_styles() -> Result<(), PhaseError> {
    let theme = Theme::dark();
    let split = SplitState::new(0.5);
    let (arena, root) = mount(split_pane_auto(
        &theme,
        SplitOrientation::Horizontal,
        "Split",
        &split,
        text("L"),
        text("R"),
    ))?;
    let handle_id = find_role(&arena, SemanticRole::Slider).unwrap_or_default();
    assert!(arena.get(handle_id).is_some(), "handle mounted");
    let _ = root;
    let handle = node_at(&arena, handle_id);
    // Phase 4 (C4): the handle is a transparent 12px hit strip; the 1px
    // line child carries the state colours, and focus is the inset
    // border on the strip (visible, never painted over by the next pane).
    assert_eq!(handle.bg_color, None, "hit strip paints no fill");
    assert_eq!(
        styles(&handle).focus_border_color,
        Some(theme.focus_ring),
        "splitter focus is the inset ring"
    );
    assert_eq!(styles(&handle).focus_border_width, Some(theme.border_thick));
    let line = node_at(&arena, child(&arena, handle_id, 0));
    assert_eq!(line.bg_color, Some(theme.border_strong), "resting hairline");
    assert_eq!(styles(&line).hover_bg, Some(theme.text_secondary));
    assert_eq!(styles(&line).active_bg, Some(theme.accent));
    assert_eq!(styles(&line).focus_bg, Some(theme.focus_ring));

    let mut scroll = ScrollState::new(1000.0);
    scroll.set_viewport_height(200.0);
    let (arena, root) = mount(scrollbar_interactive_auto(&theme, 200.0, &scroll, "Page"))?;
    let thumb = node_at(&arena, child(&arena, root, 1));
    // Resting thumb is translucent border_strong (recedes on dark
    // surfaces); hover strengthens to translucent text_muted.
    let strong = theme.border_strong;
    assert_eq!(
        thumb.bg_color,
        Some(Color::rgba(strong.r, strong.g, strong.b, 110)),
        "resting thumb"
    );
    let muted = theme.text_muted;
    assert_eq!(
        styles(&thumb).hover_bg,
        Some(Color::rgba(muted.r, muted.g, muted.b, 205))
    );
    assert_eq!(styles(&thumb).active_bg, Some(theme.accent));
    Ok(())
}

#[test]
fn disclosure_number_range_and_color_autos() -> Result<(), PhaseError> {
    let theme = Theme::dark();
    let (arena, root) = mount(collapsible_auto(
        &theme,
        "More",
        text("body"),
        CollapsibleState::new(true),
        true,
    ))?;
    let header = node_at(&arena, child(&arena, root, 0));
    assert_eq!(header.bg_color, Some(theme.surface));
    assert_eq!(styles(&header).hover_bg, Some(theme.surface_hover));
    assert_eq!(
        styles(&header).focus_ring_color,
        Some(theme.focus_ring),
        "header outer ring"
    );

    let sections = vec![("One".to_owned(), text("a")), ("Two".to_owned(), text("b"))];
    let state = AccordionState::new(2);
    let (arena, root) = mount(accordion_auto(&theme, sections, &state, true))?;
    let first_section = child(&arena, root, 0);
    let header = node_at(&arena, child(&arena, first_section, 0));
    assert_eq!(styles(&header).hover_bg, Some(theme.surface_hover));

    let number = NumberInputState::new(0.0, 0.0, 10.0, 1.0);
    let edit = TextEdit::single_line().with_text("0");
    let (arena, root) = mount(number_input_auto(&theme, "Count", &number, &edit, true))?;
    let minus = node_at(&arena, child(&arena, root, 0));
    let plus = node_at(&arena, child(&arena, root, 2));
    assert!(minus.disabled, "stepper disables at the bound");
    assert!(!plus.disabled, "free stepper stays enabled");
    assert_eq!(styles(&plus).hover_bg, Some(theme.surface_hover));
    let field = node_at(&arena, child(&arena, root, 1));
    assert_eq!(field.role, SemanticRole::TextInput);
    assert_eq!(
        styles(&field).focus_ring_color,
        Some(theme.focus_ring),
        "field outer ring is declarative"
    );

    let range = RangeSliderState::new(50.0, 0.0, 100.0, 5.0);
    let (arena, root) = mount(range_slider_auto(&theme, "Range", &range, 160.0, true))?;
    let node = node_at(&arena, root);
    assert_eq!(node.role, SemanticRole::Slider);
    assert_eq!(
        node.numeric.map(|n| n.value),
        Some(50.0),
        "real value announced"
    );

    let picker = ColorPickerState::new(zelo_core::Color::rgb(200, 30, 30));
    let (arena, root) = mount(color_picker_auto(&theme, "Hue", &picker, 180.0, true))?;
    let slider_id = find_role(&arena, SemanticRole::Slider).unwrap_or_default();
    assert!(arena.get(slider_id).is_some(), "hue slider mounted");
    let _ = root;
    Ok(())
}

#[test]
fn combobox_and_context_menu_autos() -> Result<(), PhaseError> {
    let theme = Theme::dark();
    let mut state = ComboboxState::new();
    state.toggle();
    let (arena, root) = mount(combobox_auto(
        &theme,
        "Pick",
        &["Alpha", "Beta"],
        180.0,
        &state,
        true,
    ))?;
    let trigger = node_at(&arena, child(&arena, root, 0));
    assert_eq!(trigger.role, SemanticRole::ComboBox);
    assert_eq!(styles(&trigger).hover_bg, Some(theme.surface_hover));
    let panel = child(&arena, root, 1);
    let option = node_at(&arena, child(&arena, panel, 1));
    assert_eq!(styles(&option).hover_bg, Some(theme.surface_hover));

    let mut menu_state = ContextMenuState::new();
    menu_state.open_at(zelo_core::Point::new(10.0, 10.0));
    let items = [MenuItem::new("Cut")];
    let (arena, root) = mount(context_menu_auto(&theme, &items, &menu_state))?;
    let row = node_at(&arena, child(&arena, root, 0));
    assert_eq!(styles(&row).hover_bg, Some(theme.surface_hover));
    assert_eq!(styles(&row).active_bg, Some(theme.surface_active));

    let closed = ContextMenuState::new();
    let (arena, root) = mount(context_menu_auto(&theme, &items, &closed))?;
    let node = node_at(&arena, root);
    assert_eq!(node.bounds.width, 0.0, "closed menu mounts empty");
    let _ = (FlexDirection::Column, FontFamily::Sans, TextAlign::Start);
    Ok(())
}

#[test]
fn toast_auto_pill_declares_its_focus_ring() -> Result<(), PhaseError> {
    let theme = Theme::dark();
    let (arena, root) = mount(zelo_kit::toast_auto(&theme, "Saved", true))?;
    let pill = node_at(&arena, child(&arena, root, 0));
    assert_eq!(pill.role, SemanticRole::Button);
    assert_eq!(
        styles(&pill).focus_ring_color,
        Some(theme.focus_ring),
        "dismiss pill outer ring is declarative"
    );
    assert_eq!(pill.border_color, theme.border, "resting hairline");
    Ok(())
}

#[test]
fn state_setters_are_exercised() {
    use zelo_kit::{CollapsibleState, VirtualList};

    // Colour picker setters clamp and report change.
    let mut picker = ColorPickerState::new(zelo_core::Color::rgb(200, 30, 30));
    assert!(picker.set_saturation(0.5));
    assert_eq!(picker.saturation(), 0.5);
    assert!(picker.set_value(0.25));
    assert_eq!(picker.value(), 0.25);
    assert!(!picker.set_value(0.25), "unchanged value reports no change");

    // Collapsible open setter.
    let mut collapsible = CollapsibleState::new(false);
    assert!(collapsible.set_open(true));
    assert!(collapsible.is_open());
    assert!(
        !collapsible.set_open(true),
        "already-open reports no change"
    );

    // Number input decrement mirrors increment.
    let mut number = NumberInputState::new(1.0, 0.0, 10.0, 1.0);
    assert!(number.decrement());
    assert_eq!(number.value(), 0.0);
    assert!(!number.decrement(), "at min, decrement is a no-op");

    // Virtual list recount clamps the visible window.
    let mut list = VirtualList::new(100, 28.0).with_overscan(2);
    list.set_viewport_height(10_000.0);
    list.set_item_count(5);
    let range = list.visible_range();
    assert!(
        range.end <= 5,
        "visible range respects the new count: {range:?}"
    );

    // TextEdit redo affordance.
    let mut edit = TextEdit::single_line();
    edit.insert("a");
    assert!(!edit.can_redo(), "fresh edit has nothing to redo");
    edit.undo();
    assert!(edit.can_redo(), "undo offers redo");
    edit.redo();
    assert!(!edit.can_redo(), "redo consumes the redo stack");
}
