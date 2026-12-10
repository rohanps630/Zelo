//! Advanced-widget tests (pure-move extraction from `advanced.rs`
//! for the per-file LOC ratchet); contents unchanged.

use super::super::{ColorPickerState, TreeNode, TreeState, color_picker, tree};
use super::*;
use crate::col;
use zelo_core::{Arena, FramePhase, Node, Size, compute_layout};

fn mount(el: El) -> Result<Arena, zelo_core::PhaseError> {
    let mut arena = Arena::new();
    let root = el.w(480.0).h(480.0).mount(&mut arena)?;
    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(480.0, 480.0))?;
    Ok(arena)
}

#[test]
fn hsv_round_trips_through_rgb() {
    for color in [
        Color::rgb(255, 0, 0),
        Color::rgb(0, 200, 40),
        Color::rgb(30, 60, 240),
        Color::rgb(128, 128, 128),
    ] {
        let state = ColorPickerState::new(color);
        assert_eq!(state.color(), color, "{color:?} round-trips");
    }
    let mut picker = ColorPickerState::new(Color::rgb(255, 0, 0));
    assert!(picker.set_hue(120.0));
    assert_eq!(picker.color(), Color::rgb(0, 255, 0));
}

#[test]
fn tree_state_toggles_expansion_by_path() {
    let mut state = TreeState::new();
    assert!(!state.is_expanded(&[0]));
    assert!(state.toggle(&[0]));
    assert!(state.is_expanded(&[0]));
    assert!(!state.toggle(&[0]));
}

fn by_label<'a>(arena: &'a Arena, label: &str) -> Option<&'a Node> {
    arena
        .iter()
        .find(|(_, node)| node.label.as_deref() == Some(label))
        .map(|(_, node)| node)
}

#[test]
fn advanced_widgets_carry_state_position_and_visibility() -> Result<(), Box<dyn std::error::Error>>
{
    let theme = Theme::dark();

    // Drawer: closed mounts no dialog; open mounts one titled "Settings".
    let closed = DrawerState::new("Settings");
    let arena = mount(drawer(&theme, &closed, crate::text("Body")))?;
    assert!(
        by_label(&arena, "Settings").is_none(),
        "closed drawer mounts nothing"
    );
    let mut opened = DrawerState::new("Settings");
    opened.open();
    let arena = mount(drawer(&theme, &opened, crate::text("Body")))?;
    assert!(
        by_label(&arena, "Settings").is_some(),
        "open drawer mounts its title"
    );

    // Popover floats 4px below its anchor.
    let mut popover_state = PopoverState::new();
    popover_state.toggle();
    let anchor = Rect::new(10.0, 10.0, 80.0, 30.0);
    let arena = mount(popover(&theme, anchor, &popover_state, crate::text("Hi")))?;
    let panel = by_label(&arena, "Popover").ok_or("popover panel")?;
    assert!(
        (panel.bounds.y - (anchor.bottom() + 4.0)).abs() < 0.01,
        "popover sits below the anchor: {:?}",
        panel.bounds
    );

    // Context menu lands exactly on its recorded position.
    let mut menu_state = ContextMenuState::new();
    menu_state.open_at(Point::new(40.0, 60.0));
    let arena = mount(context_menu(
        &theme,
        &[MenuItem::new("Cut")],
        &menu_state,
        |_| InteractionState::IDLE,
    ))?;
    let menu_node = arena
        .iter()
        .find(|(_, node)| node.role == SemanticRole::Menu)
        .map(|(_, node)| node)
        .ok_or("context menu panel")?;
    assert_eq!((menu_node.bounds.x, menu_node.bounds.y), (40.0, 60.0));

    // Tree: collapsed hides children; expanded shows them indented, and
    // only branch rows announce expanded.
    let roots = vec![TreeNode::with_children(
        "src",
        vec![TreeNode::new("main.rs")],
    )];
    let arena = mount(tree(&theme, &roots, &TreeState::new(), |_| {
        InteractionState::IDLE
    }))?;
    assert!(by_label(&arena, "main.rs").is_none());
    let mut expanded = TreeState::new();
    expanded.expand(&[0]);
    let arena = mount(tree(&theme, &roots, &expanded, |_| InteractionState::IDLE))?;
    let src = by_label(&arena, "src").ok_or("src row")?;
    assert_eq!(src.expanded, Some(true));
    let leaf = by_label(&arena, "main.rs").ok_or("leaf row")?;
    assert_eq!(leaf.expanded, None, "leaves leave expanded unset");
    let text_x = |label: &str| {
        arena
            .iter()
            .find(|(_, node)| node.text.as_deref() == Some(label))
            .map(|(_, node)| node.bounds.x)
            .unwrap_or(0.0)
    };
    assert!(
        text_x("main.rs") > text_x("src"),
        "children indent past parents"
    );

    // Combobox: closed shows no options; open shows them; choose closes.
    let mut combo = ComboboxState::new();
    assert!(!combo.is_open());
    combo.toggle();
    let arena = mount(combobox(
        &theme,
        &["Alpha", "Beta"],
        &combo,
        InteractionState::IDLE,
    ))?;
    assert!(
        by_label(&arena, "Beta").is_some(),
        "open combobox lists options"
    );
    assert!(combo.choose(1));
    assert_eq!(combo.selected(), Some(1));
    assert!(!combo.is_open());

    // Colour picker shows the hex of its current colour.
    let arena = mount(color_picker(
        &theme,
        "Tint",
        &ColorPickerState::new(Color::rgb(240, 80, 40)),
        180.0,
        InteractionState::IDLE,
    ))?;
    assert!(
        arena
            .iter()
            .any(|(_, node)| node.text.as_deref() == Some("#F05028")),
        "hex caption shows the current colour"
    );
    Ok(())
}

#[test]
fn advanced_widgets_mount_cleanly() -> Result<(), zelo_core::PhaseError> {
    let theme = Theme::dark();
    let mut drawer_state = DrawerState::new("Settings");
    drawer_state.open();
    let mut popover_state = PopoverState::new();
    popover_state.toggle();
    let mut menu_state = ContextMenuState::new();
    menu_state.open_at(Point::new(40.0, 40.0));
    let roots = vec![TreeNode::with_children(
        "src",
        vec![TreeNode::new("main.rs"), TreeNode::new("lib.rs")],
    )];
    let mut tree_state = TreeState::new();
    tree_state.expand(&[0]);
    let arena = mount(col().children([
        drawer(&theme, &drawer_state, crate::text("Body")),
        popover(
            &theme,
            Rect::new(10.0, 10.0, 80.0, 30.0),
            &popover_state,
            crate::text("Hi"),
        ),
        context_menu(
            &theme,
            &[MenuItem::new("Cut"), MenuItem::new("Copy")],
            &menu_state,
            |_| InteractionState::IDLE,
        ),
        tree(&theme, &roots, &tree_state, |_| InteractionState::IDLE),
        combobox(
            &theme,
            &["Alpha", "Beta"],
            &ComboboxState::default(),
            InteractionState::IDLE,
        ),
        color_picker(
            &theme,
            "Tint",
            &ColorPickerState::new(Color::rgb(240, 80, 40)),
            180.0,
            InteractionState::IDLE,
        ),
    ]))?;
    assert!(arena.len() > 15, "every widget mounted: {}", arena.len());
    Ok(())
}
