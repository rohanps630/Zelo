//! Prelude tour (Phase 10, B1): one compiled call site for every
//! widget constructor re-exported by `zelo::prelude`, so the frozen
//! surface is exercised by `cargo test`'s example build and by the
//! doc-test harness contract. Canonical form is the `*_auto`
//! constructor (ADR 0011: the only widget form in the prelude); the
//! baked `InteractionState` forms below are imported from `zelo_kit`
//! directly, where they remain for catalog specimens.
//! Run: `cargo run -p zelo --example prelude_tour`.

use std::process::ExitCode;

use zelo::prelude::*;
use zelo_kit::{
    accordion, button_styled, checkbox, collapsible, color_picker, combobox, combobox_styled,
    context_menu, context_menu_in_viewport, menu, number_input, number_input_styled, radio,
    range_slider, scrollbar_interactive, select, select_menu, slider, split_pane, switch, table,
    tabs, toast, toast_styled, toggle, tree,
};

fn main() -> ExitCode {
    let theme = Theme::dark();
    let idle = InteractionState::IDLE;
    let by_label = |_: &str| idle;
    let by_index = |_: usize| idle;

    let edit = TextEdit::single_line();
    let number_state = NumberInputState::new(1.0, 0.0, 10.0, 1.0);
    let range_state = RangeSliderState::new(0.5, 0.0, 1.0, 0.1);
    let color_state = ColorPickerState::new(Color::rgb(200, 40, 40));
    let combo_state = ComboboxState::new();
    let mut context_state = ContextMenuState::new();
    context_state.open_at(Point::new(10.0, 10.0));
    let mut drawer_state = DrawerState::new("Drawer");
    drawer_state.open();
    let mut popover_state = PopoverState::new();
    popover_state.toggle();
    let scroll_state = ScrollState::new(1000.0);
    let mut table_state = TableState::new();

    let elements: Vec<El> = vec![
        // Containers and text.
        col().child(text("column")),
        row().child(text("row")),
        grid(vec![GridTrack::Px(100.0)]).child(text("grid")),
        text("plain text"),
        badge(&theme, "New", true),
        progress(&theme, 0.5, 160.0),
        image(ImageId::from_raw(1)),
        divider(&theme),
        divider_vertical(&theme),
        card(&theme, "Title", text("Body")),
        // Buttons and toggles (baked kit forms + canonical auto forms).
        button("Plain"),
        button_auto(&theme, "Save", ButtonVariant::Primary, true),
        button_styled(&theme, "Styled", ButtonVariant::Secondary, idle),
        toggle(&theme, "Toggle", true, idle),
        toggle_auto(&theme, "Toggle", true, true),
        switch(&theme, "Switch", true, 0.5, idle),
        switch_auto(&theme, "Switch", true, 0.5, true),
        checkbox(&theme, "Check", false, idle),
        checkbox_auto(&theme, "Check", true, true),
        radio(&theme, "Radio", true, idle),
        radio_auto(&theme, "Radio", false, true),
        // Sliders and fields.
        slider(&theme, "Volume", 0.5, 160.0, idle),
        slider_auto(&theme, "Volume", 0.5, 160.0, true),
        range_slider(&theme, "Range", &range_state, 160.0, idle),
        range_slider_auto(&theme, "Range", &range_state, 160.0, true),
        text_input(&edit, &theme),
        textarea(&edit, &theme),
        field(&theme, "Name", text("value")),
        field_with(&theme, "Name", true, text("value"), Some("hint"), None),
        number_input(&theme, "Qty", &number_state, &edit, idle),
        number_input_auto(&theme, "Qty", &number_state, &edit, true),
        number_input_styled(&theme, "Qty", &number_state, &edit, idle, idle, idle),
        // Selects, combobox, color.
        select(&theme, "Choose", Some("A"), idle),
        select_auto(&theme, "Choose", None, true),
        select_menu(&theme, &["A", "B"], Some("A"), 160.0, by_label),
        select_menu_auto(&theme, &["A", "B"], Some("A"), 160.0),
        combobox(&theme, &["A", "B"], &combo_state, idle),
        combobox_auto(&theme, "Pick", &["A", "B"], 160.0, &combo_state, true),
        combobox_styled(
            &theme,
            "Pick",
            &["A", "B"],
            160.0,
            &combo_state,
            idle,
            by_label,
        ),
        color_picker(&theme, "Color", &color_state, 160.0, idle),
        color_picker_auto(&theme, "Color", &color_state, 160.0, true),
        // Data.
        table(
            &theme,
            &[TableColumn::new("Name", 120.0)],
            &[vec!["a.txt".to_owned()]],
            &mut table_state,
            200.0,
            by_index,
        ),
        table_auto(
            &theme,
            &[TableColumn::new("Name", 120.0)],
            &[vec!["a.txt".to_owned()]],
            &mut TableState::new(),
            200.0,
        ),
        tree(
            &theme,
            &[TreeNode::new("Root")],
            &TreeState::new(),
            by_label,
        ),
        tree_auto(&theme, &[TreeNode::new("Root")], &TreeState::new(), true),
        // Overlays and menus.
        dialog(
            &theme,
            "Title",
            text("Body"),
            button_auto(&theme, "OK", ButtonVariant::Primary, true),
        ),
        drawer(&theme, &drawer_state, text("Body")),
        popover(
            &theme,
            Rect::new(0.0, 0.0, 100.0, 24.0),
            &popover_state,
            text("Panel"),
        ),
        popover_in_viewport(
            &theme,
            Rect::new(0.0, 0.0, 100.0, 24.0),
            Size::new(200.0, 100.0),
            Size::new(800.0, 600.0),
            &popover_state,
            text("Panel"),
        ),
        menu(&theme, &[MenuItem::new("Open")], by_label),
        menu_auto(&theme, &[MenuItem::new("Open")]),
        context_menu(&theme, &[MenuItem::new("Open")], &context_state, by_label),
        context_menu_in_viewport(
            &theme,
            &[MenuItem::new("Open")],
            &context_state,
            by_label,
            Size::new(800.0, 600.0),
        ),
        context_menu_auto(&theme, &[MenuItem::new("Open")], &context_state),
        context_menu_auto_in_viewport(
            &theme,
            &[MenuItem::new("Open")],
            &context_state,
            Size::new(800.0, 600.0),
        ),
        toast(&theme, "Saved"),
        toast_auto(&theme, "Saved", true),
        toast_styled(&theme, "Saved", idle),
        tooltip(&theme, "Hint", Rect::new(0.0, 0.0, 100.0, 24.0)),
        tooltip_in_viewport(
            &theme,
            "Hint",
            Rect::new(0.0, 0.0, 100.0, 24.0),
            120.0,
            Size::new(800.0, 600.0),
        ),
        // Navigation, scrolling, layout.
        tabs(&theme, &["One", "Two"], 0, by_label),
        tabs_auto(&theme, &["One", "Two"], 0, true),
        scroll_view(&theme, 100.0, text("content")),
        scroll_view_stateful(&theme, 100.0, &scroll_state, text("content")),
        scrollbar(&theme, 100.0, 0.0, 1000.0),
        scrollbar_interactive(&theme, 100.0, &scroll_state, idle, "Scroll"),
        scrollbar_interactive_auto(&theme, 100.0, &scroll_state, "Scroll"),
        split_pane(
            &theme,
            SplitOrientation::Horizontal,
            "Split",
            &SplitState::new(0.5),
            text("A"),
            text("B"),
            idle,
        ),
        split_pane_auto(
            &theme,
            SplitOrientation::Horizontal,
            "Split",
            &SplitState::new(0.5),
            text("A"),
            text("B"),
        ),
        collapsible(
            &theme,
            "Head",
            text("Body"),
            CollapsibleState::new(true),
            idle,
        ),
        collapsible_auto(
            &theme,
            "Head",
            text("Body"),
            CollapsibleState::new(false),
            true,
        ),
        accordion(
            &theme,
            vec![("S1".to_owned(), text("Body"))],
            &AccordionState::new(1),
            by_index,
        ),
        accordion_auto(
            &theme,
            vec![("S1".to_owned(), text("Body"))],
            &AccordionState::new(1),
            true,
        ),
    ];

    // Validators are pure functions, exercised for their results.
    let first = required("");
    let second = min_len(2)("a");
    let third = max_len(1)("abc");
    let fourth = email_basic("nope");
    let picked = first_error("x", &[&required, &min_len(3)]);
    let failures = [first, second, third, fourth]
        .iter()
        .filter(|result| result.is_err())
        .count();
    eprintln!(
        "prelude tour: {} elements, {failures} expected validation failures, picked={picked:?}",
        elements.len()
    );

    let mut mounted = 0usize;
    for element in elements {
        let mut arena = Arena::new();
        if element.mount(&mut arena).is_ok() {
            mounted += arena.len();
        }
    }
    if mounted > 0 {
        println!("prelude_tour: mounted {mounted} nodes across all constructors");
        ExitCode::SUCCESS
    } else {
        eprintln!("prelude_tour: nothing mounted");
        ExitCode::FAILURE
    }
}
