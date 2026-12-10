//! Prelude completeness guard: every name the facade advertises must
//! resolve through `zelo::prelude` (widget suite included), so the
//! "most-used widgets missing from the prelude" regression cannot recur.
//!
//! This is intentionally a compile-time test (T31j): the `let _ =`
//! bindings exist only to force name resolution; runtime behaviour is
//! covered by the widget journeys.

use zelo::prelude::*;

type ByIndex = fn(usize) -> InteractionState;
type ByLabel = fn(&str) -> InteractionState;
type AccordionFn = fn(&Theme, Vec<(String, El)>, &AccordionState, ByIndex) -> El;
type ContextMenuFn = fn(&Theme, &[MenuItem<'_>], &ContextMenuState, ByLabel) -> El;
type ContextMenuViewportFn = fn(&Theme, &[MenuItem<'_>], &ContextMenuState, ByLabel, Size) -> El;
type SelectMenuFn = fn(&Theme, &[&str], Option<&str>, f32, ByLabel) -> El;
type TableFn = fn(&Theme, &[TableColumn<'_>], &[Vec<String>], &mut TableState, f32, ByIndex) -> El;
type TabsFn = fn(&Theme, &[&str], usize, ByLabel) -> El;
type TreeFn = fn(&Theme, &[TreeNode], &TreeState, ByLabel) -> El;
type ComboboxStyledFn =
    fn(&Theme, &str, &[&str], f32, &ComboboxState, InteractionState, ByLabel) -> El;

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

    // Widget constructor functions.
    let _: AccordionFn = accordion;
    let _ = badge;
    let _: fn(String) -> El = button;
    let _: fn(&Theme, String, ButtonVariant, InteractionState) -> El = button_styled;
    let _: fn(&Theme, String, ButtonVariant, bool) -> El = button_auto;
    let _ = card;
    let _ = checkbox;
    let _ = col;
    let _ = collapsible;
    let _ = color_picker;
    let _ = combobox;
    let _: ComboboxStyledFn = combobox_styled;
    let _: ContextMenuFn = context_menu;
    let _: ContextMenuViewportFn = context_menu_in_viewport;
    let _ = context_menu_auto_in_viewport;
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
    let _ = number_input;
    let _ = number_input_styled;
    let _ = popover;
    let _ = progress;
    let _ = radio;
    let _ = range_slider;
    let _ = required;
    let _ = row;
    let _ = scroll_view;
    let _ = scroll_view_stateful;
    let _ = scrollbar_interactive;
    let _ = select;
    let _: SelectMenuFn = select_menu;
    let _ = slider;
    let _ = split_pane;
    let _ = switch;
    let _: TableFn = table;
    let _: TabsFn = tabs;
    let _: fn(String) -> El = text;
    let _ = text_input;
    let _ = textarea;
    let _ = toast;
    let _ = toast_styled;
    let _ = toggle;
    let _ = tooltip;
    let _: TreeFn = tree;
}
