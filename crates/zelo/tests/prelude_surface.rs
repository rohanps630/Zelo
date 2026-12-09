//! The prelude must carry the whole declarative widget family: the
//! one-line import every doc teaches has to resolve the widgets the
//! guide recommends, or first contact is a compile error.

#[test]
fn prelude_covers_the_auto_family() {
    use zelo::prelude::*;
    // Referenced as paths only; existence in the prelude is the assertion.
    let _fns: &[fn() -> usize] = &[|| accordion_auto as *const () as usize];
    let _ = _fns;
    fn _signatures() {
        let _: fn(&Theme, &str, bool, bool) -> El = checkbox_auto;
        let _: fn(&Theme, &str, bool, bool) -> El = toggle_auto;
        let _: fn(&Theme, &str, bool, bool) -> El = radio_auto;
        let _: fn(&Theme, &str, bool, f32, bool) -> El = switch_auto;
        let _: fn(&Theme, &str, f32, f32, bool) -> El = slider_auto;
        let _: fn(&Theme, &[&str], usize, bool) -> El = tabs_auto;
        let _: fn(&Theme, &str, Option<&str>, bool) -> El = select_auto;
        let _: fn(&Theme, &[&str], Option<&str>, f32) -> El = select_menu_auto;
        let _: fn(&Theme, &[MenuItem<'_>]) -> El = menu_auto;
        let _: fn(&Theme, &str, bool) -> El = toast_auto;
        let _: fn(&Theme, &[TreeNode], &TreeState, bool) -> El = tree_auto;
        let _: fn(&Theme, &str, &RangeSliderState, f32, bool) -> El = range_slider_auto;
        let _: fn(&Theme, &str, &NumberInputState, &TextEdit, bool) -> El = number_input_auto;
        let _: fn(&Theme, &str, &ColorPickerState, f32, bool) -> El = color_picker_auto;
        let _: fn(&Theme, &str, &[&str], f32, &ComboboxState, bool) -> El = combobox_auto;
        let _: fn(&Theme, &[MenuItem<'_>], &ContextMenuState) -> El = context_menu_auto;
        let _: fn(&Theme, SplitOrientation, &str, &SplitState, El, El) -> El = split_pane_auto;
        let _: fn(&Theme, &[TableColumn<'_>], &[Vec<String>], &mut TableState, f32) -> El =
            table_auto;
        let _: fn(&Theme, f32, &ScrollState, &str) -> El = scrollbar_interactive_auto;
        let _: fn(&Theme, &str, El, CollapsibleState, bool) -> El = collapsible_auto;
        let _: fn(&Theme, Vec<(String, El)>, &AccordionState, bool) -> El = accordion_auto;
        let _: fn(&Theme, &[MenuItem<'_>], fn(&str) -> InteractionState) -> El = menu;
        let _: fn(&Theme, f32, f32, f32) -> El = scrollbar;
        let _: fn(PhaseError) -> String = |e| e.to_string();
    }
}
