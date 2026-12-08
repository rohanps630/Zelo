//! Zelo: lean, CPU-first reactive native Rust UI framework.

pub use zelo_core as core;
pub use zelo_cpu as cpu;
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

pub use app::{App, AppEvent, Cx, Runtime, Update, WakeupSender, WorkerMessage, run};
#[cfg(feature = "catalog")]
pub use catalog::Catalog;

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
    pub use zelo_kit::{
        El, OverlayHost, OverlayKind, ScrollState, ScrollThumbMetrics, SortOrder, SplitOrientation,
        SplitState, Style, TableColumn, TableState, TextEdit, Theme, VirtualList, button, col,
        grid, image, row, scrollbar_interactive, split_pane, table, text, text_input, textarea,
    };
    pub use zelo_paint::{
        DirtyRegions, PaintArena, PaintCommand, PaintList, Renderer, TextRunSpec, emit_arena,
        snap_rect_to_physical,
    };
    pub use zelo_platform::{
        CursorIcon, PlatformError, PlatformEvent, PlatformWindow, PointerButton, WakeCallback,
        WindowOptions,
    };
}
