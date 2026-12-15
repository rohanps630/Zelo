//! Zelo: lean, CPU-first native Rust UI framework.

pub use zelo_core as core;
pub use zelo_cpu as cpu;
#[cfg(feature = "gpu")]
pub use zelo_gpu as gpu;
#[cfg(feature = "harness")]
pub use zelo_harness as harness;
pub use zelo_kit as kit;
pub use zelo_paint as paint;
pub use zelo_platform as platform;

pub mod app;
#[cfg(feature = "catalog")]
pub mod catalog;
#[cfg(feature = "harness")]
pub mod harness_runtime;

#[cfg(feature = "gpu")]
pub use app::run_gpu;
pub use app::{
    App, AppEvent, Cx, Runtime, TaskSlot, TaskToken, TimerId, Update, WakeupSender, WorkerMessage,
    run,
};
#[cfg(feature = "catalog")]
pub use catalog::Catalog;

/// Re-exports for application code: core types, the widget suite, paint and
/// platform seams, so `use zelo::prelude::*;` is all a typical app needs.
///
/// This list is **frozen for 1.0**: `crates/zelo/tests/prelude_freeze.rs`
/// pins every name (changes require a reviewed update of the frozen
/// list). Canonical widget form: prefer the state-free `*_auto`
/// constructors (hover/press/focus paint declaratively; the app owns
/// all values — every widget is controlled) and reach for the styled
/// forms only when the view already reads `InteractionState`. Per-
/// family contracts (roles, states, ownership, owning tests) are in
/// `docs/COMPONENT_CONTRACTS.md` and the machine-readable
/// `docs/component-manifest.json`; `crates/zelo/examples/prelude_tour.rs`
/// exercises every constructor below.
///
/// # Example
///
/// ```
/// use zelo::prelude::*;
///
/// let theme = Theme::dark();
/// let save = button_auto(&theme, "Save", ButtonVariant::Primary, true);
/// let agreed = checkbox_auto(&theme, "I agree", false, true);
/// assert_eq!(save.node().role, SemanticRole::Button);
/// assert_eq!(ErrorCode::DuplicateSiblingKey.code(), "ZELO-001");
/// ```
pub mod prelude {
    pub use crate::app::{
        App, AppEvent, Cx, ErrorCode, Runtime, TaskSlot, TaskToken, TimerId, Update, WakeupSender,
        WorkerMessage, run,
    };
    pub use zelo_core::{
        ActionId, AlignItems, AlignSelf, ApproxTextMeasure, Arena, Color, Diagnostic, Direction,
        DirtyFlags, Display, Easing, Edges, FlexDirection, FlexWrap, FontFamily, FontStyle,
        FramePhase, GradientStop, GridPlacement, GridTemplate, GridTrack, IconKind, ImageData,
        ImageFit, ImageId, ImageStore, Inset, JustifyContent, Key, KeyChord, Keymap, LayoutEngine,
        LayoutStyle, LinearGradient, Live, Modifiers, MotionRegistry, Node, NodeId, NodeKey,
        NumericValue, Overflow, PathData, PathId, PathSegment, PathStore, PathStyle, PhaseError,
        Point, Position, Rect, SemanticRole, Size, SpringConfig, SpringTrack, TextAlign,
        TextMeasure, TextSpan, TweenTrack, compute_layout, compute_layout_with_measure, focus_next,
        focus_prev, hit_test, next_focusable, set_focus,
    };
    pub use zelo_cpu::{RenderBackend, RenderResources};
    pub use zelo_kit::{
        AccordionState, ButtonVariant, CollapsibleState, ColorPickerState, ComboboxState,
        ContextMenuState, DrawerState, El, FieldResult, InteractionState, MenuItem,
        NumberInputState, OverlayHost, OverlayKind, PopoverState, RangeSliderState, ScrollState,
        ScrollThumbMetrics, SortOrder, SplitOrientation, SplitState, Style, TableColumn,
        TableState, TextEdit, Theme, TreeNode, TreeState, VirtualList, accordion, accordion_auto,
        badge, button, button_auto, button_styled, card, checkbox, checkbox_auto, col, collapsible,
        collapsible_auto, color_picker, color_picker_auto, combobox, combobox_auto,
        combobox_styled, context_menu, context_menu_auto, context_menu_auto_in_viewport,
        context_menu_in_viewport, dialog, divider, divider_vertical, drawer, email_basic, field,
        field_with, first_error, grid, image, max_len, menu, menu_auto, min_len, number_input,
        number_input_auto, number_input_styled, popover, popover_in_viewport, progress, radio,
        radio_auto, range_slider, range_slider_auto, required, row, scroll_view,
        scroll_view_stateful, scrollbar, scrollbar_interactive, scrollbar_interactive_auto, select,
        select_auto, select_menu, select_menu_auto, slider, slider_auto, split_pane,
        split_pane_auto, switch, switch_auto, table, table_auto, tabs, tabs_auto, text, text_input,
        textarea, toast, toast_auto, toast_styled, toggle, toggle_auto, tooltip,
        tooltip_in_viewport, tree, tree_auto,
    };
    pub use zelo_paint::{
        DirtyRegions, PaintArena, PaintCommand, PaintList, Renderer, TextRunSpec, emit_arena,
        snap_rect_to_physical,
    };
    pub use zelo_platform::{
        CursorIcon, MenuBarSpec, MenuItemSpec, MenuSpec, PlatformError, PlatformEvent,
        PlatformWindow, PointerButton, Presenter, SoftbufferPresenter, WakeCallback, WindowOptions,
    };
}
