//! The prelude must carry the whole declarative widget family: the
//! one-line import every doc teaches has to resolve the widgets the
//! guide recommends, or first contact is a compile error.

#[test]
fn prelude_covers_the_auto_family() {
    use zelo::prelude::*;

    // Existence: every name resolves through `zelo::prelude::*`.
    let _ = accordion_auto;
    let _ = checkbox_auto;
    let _ = collapsible_auto;
    let _ = color_picker_auto;
    let _ = combobox_auto;
    let _ = context_menu_auto;
    let _ = menu_auto;
    let _ = number_input_auto;
    let _ = radio_auto;
    let _ = range_slider_auto;
    let _ = scrollbar_interactive_auto;
    let _ = select_auto;
    let _ = select_menu_auto;
    let _ = slider_auto;
    let _ = split_pane_auto;
    let _ = switch_auto;
    let _ = table_auto;
    let _ = tabs_auto;
    let _ = toast_auto;
    let _ = toggle_auto;
    let _ = tree_auto;
    let _ = scrollbar;
    let _ = FontFamily::Monospace;
    let _: fn(PhaseError) -> String = |e| e.to_string();
    let menu_el = menu(&Theme::dark(), &[], |_| InteractionState::IDLE);
    assert_eq!(menu_el.node().role, SemanticRole::Menu);

    // The leaf signature shape (state…, enabled last) actually builds.
    let theme = Theme::dark();
    let button = button_auto(&theme, "Save", ButtonVariant::Primary, true);
    assert_eq!(button.node().label.as_deref(), Some("Save"));
    let disabled = button_auto(&theme, "Save", ButtonVariant::Primary, false);
    assert!(disabled.node().disabled, "enabled=false disables the node");
}
