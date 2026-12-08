//! Zelo: lean, CPU-first reactive native Rust UI framework.

pub use zelo_core as core;
pub use zelo_cpu as cpu;
#[cfg(feature = "harness")]
pub use zelo_harness as harness;
pub use zelo_kit as kit;
pub use zelo_paint as paint;
pub use zelo_platform as platform;

pub mod app;
#[cfg(feature = "gallery")]
pub mod gallery;
#[cfg(feature = "harness")]
pub mod harness_runtime;

pub use app::{App, AppEvent, Cx, Runtime, Update, run};
#[cfg(feature = "gallery")]
pub use gallery::Gallery;

pub mod prelude {
    pub use crate::app::{App, AppEvent, Cx, Runtime, Update, run};
    pub use zelo_core::{
        ActionId, AlignItems, AlignSelf, ApproxTextMeasure, Arena, Color, DirtyFlags, Display,
        Edges, Entity, EntityId, EntityStore, FlexDirection, FlexWrap, FramePhase, GridPlacement,
        GridTemplate, GridTrack, Inset, JustifyContent, Key, KeyChord, Keymap, LayoutEngine,
        LayoutStyle, Modifiers, MotionRegistry, Node, NodeId, NodeKey, NumericValue, Overflow,
        Point, Position, Rect, SemanticRole, Size, SpringConfig, SpringTrack, TextAlign,
        TextMeasure, compute_layout, compute_layout_with_measure, focus_next, focus_prev, hit_test,
        next_focusable, set_focus,
    };
    pub use zelo_kit::{El, Style, Theme, button, col, grid, row, text};
    pub use zelo_kit::{OverlayHost, OverlayKind, TextEdit, VirtualList, text_input, textarea};
    pub use zelo_paint::{
        DirtyRegions, PaintArena, PaintCommand, PaintList, Renderer, TextRunSpec, emit_arena,
        snap_rect_to_physical,
    };
    pub use zelo_platform::{
        CursorIcon, PlatformError, PlatformEvent, PlatformWindow, PointerButton, WindowOptions,
    };
}
