//! Zelo: lean, CPU-first reactive native Rust UI framework.

pub use zelo_core as core;
pub use zelo_cpu as cpu;
#[cfg(feature = "harness")]
pub use zelo_harness as harness;
pub use zelo_kit as kit;
pub use zelo_paint as paint;
pub use zelo_platform as platform;

pub mod prelude {
    pub use zelo_core::{
        AlignItems, Arena, Color, DirtyFlags, Edges, Entity, EntityId, EntityStore, FlexDirection,
        FramePhase, LayoutStyle, MotionRegistry, Node, NodeId, Point, Rect, SemanticRole, Size,
        SpringConfig, SpringTrack, compute_layout, hit_test, next_focusable,
    };
    pub use zelo_kit::{El, Style, Theme, button, col, row, text};
    pub use zelo_paint::{
        DirtyRegions, PaintArena, PaintCommand, PaintList, Renderer, emit_arena,
        snap_rect_to_physical,
    };
    pub use zelo_platform::{PlatformError, PlatformEvent, PlatformWindow};
}
