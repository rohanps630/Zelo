//! Narrow OS windowing abstraction isolating `winit` and future native macOS/Win32 adapters.

use thiserror::Error;
use zelo_core::{Point, Rect, Size};

/// Errors produced by platform windowing, clipboard, or presentation backends.
#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("failed to present RGBA framebuffer: {0}")]
    PresentFailed(String),
    #[error("clipboard unavailable: {0}")]
    ClipboardUnavailable(String),
    #[error("unsupported platform operation: {0}")]
    Unsupported(&'static str),
}

/// Mouse/trackpad button identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerButton {
    Primary,
    Secondary,
    Middle,
}

/// Keyboard modifier state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

/// Platform-agnostic input and lifecycle events delivered to `zelo-core`.
#[derive(Debug, Clone, PartialEq)]
pub enum PlatformEvent {
    Resized {
        size: Size,
        scale_factor: f32,
    },
    LiveResizeChanged(bool),
    PointerMoved(Point),
    PointerDown {
        button: PointerButton,
        position: Point,
    },
    PointerUp {
        button: PointerButton,
        position: Point,
    },
    Scroll {
        delta_x: f32,
        delta_y: f32,
    },
    TextCommitted(String),
    FocusChanged(bool),
    CloseRequested,
}

/// Narrow windowing boundary (~12 methods) so `winit` never leaks into `zelo-core`.
pub trait PlatformWindow {
    fn logical_size(&self) -> Size;
    fn scale_factor(&self) -> f32;
    fn in_live_resize(&self) -> bool;
    fn request_redraw(&mut self);
    fn set_title(&mut self, title: &str);
    fn set_ime_cursor_area(&mut self, rect: Rect);
    fn clipboard_get(&self) -> Result<String, PlatformError>;
    fn clipboard_set(&mut self, text: &str) -> Result<(), PlatformError>;
    fn present_rgba(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), PlatformError>;
}
