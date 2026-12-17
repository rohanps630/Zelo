//! Prelude freeze (Phase 10, B1): the `zelo::prelude` export list is
//! pinned. Any addition, removal, or rename in
//! `crates/zelo/src/lib.rs` fails this test until the frozen list
//! below is updated in the same reviewed change. The list is parsed
//! out of the actual `pub use` block, so it cannot drift silently.

/// The frozen prelude surface for 1.0 (sorted). Count: 190 names
/// (207 minus the 26 baked `InteractionState` widget forms removed
/// from the prelude by ADR 0011; they remain in `zelo_kit`).
const FROZEN_PRELUDE: [&str; 190] = [
    "AccordionState",
    "ActionId",
    "AlignItems",
    "AlignSelf",
    "App",
    "AppEvent",
    "ApproxTextMeasure",
    "Arena",
    "ButtonVariant",
    "CalloutTone",
    "CollapsibleState",
    "Color",
    "ColorPickerState",
    "ComboboxState",
    "ContextMenuState",
    "ControlSize",
    "CursorIcon",
    "Cx",
    "Diagnostic",
    "Direction",
    "DirtyFlags",
    "DirtyRegions",
    "Display",
    "DrawerState",
    "Easing",
    "Edges",
    "El",
    "ErrorCode",
    "FieldResult",
    "FlexDirection",
    "FlexWrap",
    "FontFamily",
    "FontStyle",
    "FramePhase",
    "GradientStop",
    "GridPlacement",
    "GridTemplate",
    "GridTrack",
    "IconKind",
    "ImageData",
    "ImageFit",
    "ImageId",
    "ImageStore",
    "Inset",
    "InteractionState",
    "JustifyContent",
    "Key",
    "KeyChord",
    "Keymap",
    "LayoutEngine",
    "LayoutStyle",
    "LinearGradient",
    "Live",
    "MenuBarSpec",
    "MenuItem",
    "MenuItemSpec",
    "MenuSpec",
    "Modifiers",
    "MotionRegistry",
    "Node",
    "NodeId",
    "NodeKey",
    "NumberInputState",
    "NumericValue",
    "Overflow",
    "OverlayHost",
    "OverlayKind",
    "PaintArena",
    "PaintCommand",
    "PaintList",
    "PathData",
    "PathId",
    "PathSegment",
    "PathStore",
    "PathStyle",
    "PhaseError",
    "PlatformError",
    "PlatformEvent",
    "PlatformWindow",
    "Point",
    "PointerButton",
    "PopoverState",
    "Position",
    "Presenter",
    "RangeSliderState",
    "Rect",
    "RenderBackend",
    "RenderResources",
    "Renderer",
    "Runtime",
    "ScrollState",
    "ScrollThumbMetrics",
    "SemanticRole",
    "Size",
    "SoftbufferPresenter",
    "SortOrder",
    "SplitOrientation",
    "SplitState",
    "SpringConfig",
    "SpringTrack",
    "Style",
    "TableColumn",
    "TableState",
    "TaskSlot",
    "TaskToken",
    "TextAlign",
    "TextEdit",
    "TextMeasure",
    "TextRunSpec",
    "TextSpan",
    "Theme",
    "TimerId",
    "TreeNode",
    "TreeState",
    "TweenTrack",
    "Update",
    "VirtualList",
    "WakeCallback",
    "WakeupSender",
    "WindowOptions",
    "WorkerMessage",
    "accordion_auto",
    "badge",
    "button",
    "button_auto",
    "button_sized",
    "callout",
    "card",
    "checkbox_auto",
    "col",
    "collapsible_auto",
    "color_picker_auto",
    "combobox_auto",
    "compute_layout",
    "compute_layout_with_measure",
    "context_menu_auto",
    "context_menu_auto_in_viewport",
    "dialog",
    "divider",
    "divider_vertical",
    "drawer",
    "email_basic",
    "emit_arena",
    "empty_state",
    "field",
    "field_with",
    "first_error",
    "focus_next",
    "focus_prev",
    "grid",
    "hit_test",
    "icon_button",
    "image",
    "kbd",
    "max_len",
    "menu_auto",
    "min_len",
    "next_focusable",
    "number_input_auto",
    "popover",
    "popover_in_viewport",
    "progress",
    "radio_auto",
    "range_slider_auto",
    "required",
    "row",
    "run",
    "scroll_view",
    "scroll_view_stateful",
    "scrollbar",
    "scrollbar_interactive_auto",
    "segmented_control",
    "select_auto",
    "select_menu_auto",
    "set_focus",
    "slider_auto",
    "snap_rect_to_physical",
    "spinner",
    "split_pane_auto",
    "switch_auto",
    "table_auto",
    "tabs_auto",
    "text",
    "text_input",
    "textarea",
    "toast_auto",
    "toggle_auto",
    "tooltip",
    "tooltip_in_viewport",
    "tree_auto",
];

fn prelude_names_in_source() -> Vec<String> {
    let source = include_str!("../src/lib.rs");
    let start = source.find("pub mod prelude {").unwrap_or(usize::MAX);
    assert!(start != usize::MAX, "prelude module must exist in lib.rs");
    let body = &source[start..];
    let mut names: Vec<String> = Vec::new();
    for segment in body.split("pub use ") {
        let Some(semi) = segment.find(';') else {
            continue;
        };
        let stmt = &segment[..semi];
        if let (Some(open), Some(close)) = (stmt.find('{'), stmt.rfind('}')) {
            for token in stmt[open + 1..close].split(',') {
                let token = token.trim();
                if !token.is_empty() {
                    names.push(token.to_owned());
                }
            }
        }
    }
    names.sort_unstable();
    names
}

#[test]
fn prelude_export_list_is_frozen() {
    let actual = prelude_names_in_source();
    let mut expected: Vec<String> = FROZEN_PRELUDE.iter().map(|s| (*s).to_owned()).collect();
    expected.sort_unstable();
    assert_eq!(
        actual.len(),
        expected.len(),
        "prelude name count changed ({} -> {}); update the frozen          list in this test only in the same reviewed change",
        expected.len(),
        actual.len()
    );
    for (want, got) in expected.iter().zip(actual.iter()) {
        assert_eq!(want, got, "prelude export drift at {want:?}");
    }
}
