//! Zelo: lean, CPU-first reactive native Rust UI framework.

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
pub use app::{App, AppEvent, Cx, Runtime, Update, WakeupSender, WorkerMessage, run};
#[cfg(feature = "catalog")]
pub use catalog::Catalog;
#[cfg(feature = "catalog")]
#[deprecated(note = "renamed to Catalog in v0.3.0")]
pub use catalog::Catalog as Gallery;

pub mod prelude {
    pub use crate::app::{App, AppEvent, Cx, Runtime, Update, WakeupSender, WorkerMessage, run};
    pub use zelo_core::{
        ActionId, AlignItems, AlignSelf, ApproxTextMeasure, Arena, Color, DirtyFlags, Display,
        Easing, Edges, Entity, EntityId, EntityStore, FlexDirection, FlexWrap, FramePhase,
        GradientStop, GridPlacement, GridTemplate, GridTrack, IconKind, ImageData, ImageFit,
        ImageId, ImageStore, Inset, JustifyContent, Key, KeyChord, Keymap, LayoutEngine,
        LayoutStyle, LinearGradient, Modifiers, MotionRegistry, Node, NodeId, NodeKey,
        NumericValue, Overflow, PathData, PathId, PathSegment, PathStore, PathStyle, Point,
        Position, Rect, SemanticRole, Size, SpringConfig, SpringTrack, TextAlign, TextMeasure,
        TextSpan, TweenTrack, compute_layout, compute_layout_with_measure, focus_next, focus_prev,
        hit_test, next_focusable, set_focus,
    };
    pub use zelo_cpu::{RenderBackend, RenderResources};
    pub use zelo_kit::{
        AccordionState, CollapsibleState, ColorPickerState, ComboboxState, ContextMenuState,
        DrawerState, El, NumberInputState, OverlayHost, OverlayKind, PopoverState,
        RangeSliderState, ScrollState, ScrollThumbMetrics, SortOrder, SplitOrientation, SplitState,
        Style, TableColumn, TableState, TextEdit, Theme, TreeNode, TreeState, VirtualList,
        accordion, button, col, collapsible, color_picker, combobox, context_menu, drawer, grid,
        image, number_input, popover, range_slider, row, scrollbar_interactive, split_pane, table,
        text, text_input, textarea, tree,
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
