//! Prelude completeness guard: every name the facade advertises must
//! resolve through `zelo::prelude` (widget suite included), so the
//! "most-used widgets missing from the prelude" regression cannot recur.
//!
//! This is intentionally a compile-time test (T31j): the `let _ =`
//! bindings exist only to force name resolution; runtime behaviour is
//! covered by the widget journeys. Since ADR 0011 the baked
//! `InteractionState` widget forms are `zelo_kit`-only (catalog
//! specimens) and intentionally absent here.

use zelo::prelude::*;

#[test]
fn every_prelude_name_resolves() {
    // Core + platform + paint names.
    let _ = std::mem::size_of::<ActionId>();
    let _ = std::mem::size_of::<Arena>();
    let _ = std::mem::size_of::<Color>();
    let _ = std::mem::size_of::<DirtyFlags>();
    let _ = std::mem::size_of::<Easing>();
    let _ = std::mem::size_of::<Edges>();
    let _ = std::mem::size_of::<FramePhase>();
    let _ = std::mem::size_of::<GradientStop>();
    let _ = std::mem::size_of::<IconKind>();
    let _ = std::mem::size_of::<ImageData>();
    let _ = std::mem::size_of::<ImageId>();
    let _ = std::mem::size_of::<ImageStore>();
    let _ = std::mem::size_of::<Inset>();
    let _ = std::mem::size_of::<KeyChord>();
    let _ = std::mem::size_of::<Keymap>();
    let _ = std::mem::size_of::<LayoutStyle>();
    let _ = std::mem::size_of::<Live>();
    let _ = std::mem::size_of::<LinearGradient>();
    let _ = std::mem::size_of::<MotionRegistry>();
    let _ = std::mem::size_of::<NodeKey>();
    let _ = std::mem::size_of::<NumericValue>();
    let _ = std::mem::size_of::<PathData>();
    let _ = std::mem::size_of::<PathId>();
    let _ = std::mem::size_of::<PathStore>();
    let _ = std::mem::size_of::<PathStyle>();
    let _ = std::mem::size_of::<Point>();
    let _ = std::mem::size_of::<Rect>();
    let _ = std::mem::size_of::<SemanticRole>();
    let _ = std::mem::size_of::<Size>();
    let _ = std::mem::size_of::<SpringConfig>();
    let _ = std::mem::size_of::<SpringTrack>();
    let _ = std::mem::size_of::<TextSpan>();
    let _ = std::mem::size_of::<TweenTrack>();
    let _ = std::mem::size_of::<DirtyRegions>();
    let _ = std::mem::size_of::<PaintArena>();
    let _ = std::mem::size_of::<PaintCommand<'_>>();
    let _ = std::mem::size_of::<PaintList<'_>>();
    let _ = std::mem::size_of::<TextRunSpec<'_>>();
    let _ = std::mem::size_of::<CursorIcon>();
    let _ = std::mem::size_of::<MenuBarSpec>();
    let _ = std::mem::size_of::<MenuItemSpec>();
    let _ = std::mem::size_of::<MenuSpec>();
    let _ = std::mem::size_of::<PlatformError>();
    let _ = std::mem::size_of::<PlatformEvent>();
    let _ = std::mem::size_of::<PointerButton>();
    let _ = std::mem::size_of::<WindowOptions>();
    let _ = std::mem::size_of::<RenderResources>();
    let _ = std::mem::size_of::<El>();
    let _ = std::mem::size_of::<Style>();
    let _ = std::mem::size_of::<Theme>();
    let _ = std::mem::size_of::<TextEdit>();
    let _ = std::mem::size_of::<VirtualList>();
    let _ = std::mem::size_of::<InteractionState>();
    let _ = std::mem::size_of::<FieldResult>();
    let _ = std::mem::size_of::<ButtonVariant>();
    let _ = std::mem::size_of::<MenuItem<'_>>();
    let _ = std::mem::size_of::<AccordionState>();
    let _ = std::mem::size_of::<CollapsibleState>();
    let _ = std::mem::size_of::<ColorPickerState>();
    let _ = std::mem::size_of::<ComboboxState>();
    let _ = std::mem::size_of::<ContextMenuState>();
    let _ = std::mem::size_of::<DrawerState>();
    let _ = std::mem::size_of::<NumberInputState>();
    let _ = std::mem::size_of::<OverlayHost>();
    let _ = std::mem::size_of::<OverlayKind>();
    let _ = std::mem::size_of::<PopoverState>();
    let _ = std::mem::size_of::<RangeSliderState>();
    let _ = std::mem::size_of::<ScrollState>();
    let _ = std::mem::size_of::<ScrollThumbMetrics>();
    let _ = std::mem::size_of::<SortOrder>();
    let _ = std::mem::size_of::<SplitOrientation>();
    let _ = std::mem::size_of::<SplitState>();
    let _ = std::mem::size_of::<TableColumn<'_>>();
    let _ = std::mem::size_of::<TableState>();
    let _ = std::mem::size_of::<TreeNode>();
    let _ = std::mem::size_of::<TreeState>();

    // Widget constructor functions: the public `*_auto` family plus
    // the non-paired constructors (ADR 0011).
    let _ = accordion_auto;
    let _ = badge;
    let _: fn(String) -> El = button;
    let _: fn(&Theme, String, ButtonVariant, bool) -> El = button_auto;
    let _ = card;
    let _ = checkbox_auto;
    let _ = col;
    let _ = collapsible_auto;
    let _ = color_picker_auto;
    let _ = combobox_auto;
    let _ = context_menu_auto;
    let _ = context_menu_auto_in_viewport;
    let _ = menu_auto;
    let _ = popover_in_viewport;
    let _ = tooltip_in_viewport;
    let _ = dialog;
    let _ = divider;
    let _ = divider_vertical;
    let _ = drawer;
    let _ = email_basic;
    let _ = field;
    let _ = field_with;
    let _ = first_error;
    let _: fn(Vec<GridTrack>) -> El = grid;
    let _ = image;
    let _ = max_len;
    let _ = min_len;
    let _ = number_input_auto;
    let _ = popover;
    let _ = progress;
    let _ = radio_auto;
    let _ = range_slider_auto;
    let _ = required;
    let _ = row;
    let _ = scroll_view;
    let _ = scroll_view_stateful;
    let _ = scrollbar;
    let _ = scrollbar_interactive_auto;
    let _ = select_auto;
    let _ = select_menu_auto;
    let _ = slider_auto;
    let _ = split_pane_auto;
    let _ = switch_auto;
    let _ = table_auto;
    let _ = tabs_auto;
    let _: fn(String) -> El = text;
    let _ = text_input;
    let _ = textarea;
    let _ = toast_auto;
    let _ = toggle_auto;
    let _ = tooltip;
    let _ = tree_auto;
}
