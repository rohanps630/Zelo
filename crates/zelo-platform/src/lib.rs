//! Narrow OS windowing abstraction isolating `winit`, clipboard, dialogs, and AccessKit.

pub mod access;
pub mod clipboard;
pub mod dialogs;
pub mod input_map;
pub mod menu_bar;
pub mod presenter;
pub mod winit_backend;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use thiserror::Error;
use zelo_core::{ActionId, Point, Rect, Size};

/// Thread-safe callback that wakes a sleeping platform event loop.
pub type WakeCallback = Arc<dyn Fn() + Send + Sync>;

pub use access::AccessBridge;
pub use clipboard::{Clipboard, primary_modifier, system_clipboard_available};
pub use dialogs::{open_file_dialog, save_file_dialog};
pub use menu_bar::{MenuBarSpec, MenuItemSpec, MenuSpec};
pub use presenter::{Presenter, SoftbufferPresenter};
#[cfg(not(target_arch = "wasm32"))]
pub use winit_backend::{run_winit_app, run_winit_app_with_presenter};

/// The concrete native window type, re-exported so presenter backends
/// (e.g. `zelo-gpu`'s `WgpuPresenter`) never depend on `winit` directly:
/// the windowing stack stays behind this crate's seam.
#[cfg(not(target_arch = "wasm32"))]
pub use winit::window::Window as NativeWindow;

/// Web stub: native windows do not exist on the web target.
#[cfg(target_arch = "wasm32")]
pub fn run_winit_app_with_presenter<A: PlatformApp>(
    _options: WindowOptions,
    _app: A,
    _factory: Box<dyn FnOnce()>,
) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported(
        "native windows are unavailable on web",
    ))
}

/// Web stub: native windows do not exist on the web target.
#[cfg(target_arch = "wasm32")]
pub fn run_winit_app<A: PlatformApp>(
    _options: WindowOptions,
    _app: A,
) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported(
        "native windows are unavailable on web",
    ))
}
pub use zelo_core::{Key, Modifiers};

/// Errors produced by platform windowing, clipboard, or presentation backends.
#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("failed to create native window: {0}")]
    WindowCreateFailed(String),
    #[error("failed to present RGBA framebuffer: {0}")]
    PresentFailed(String),
    #[error("clipboard unavailable: {0}")]
    ClipboardUnavailable(String),
    #[error("dialog unavailable: {0}")]
    DialogUnavailable(String),
    #[error("unsupported platform operation: {0}")]
    Unsupported(&'static str),
}

/// Initial native window configuration.
#[derive(Debug, Clone)]
pub struct WindowOptions {
    pub title: String,
    pub size: Size,
    /// Native menu bar to install.
    ///
    /// Requires the `menu-bar` feature on the facade/platform crate; without
    /// it (or on Windows/Linux and wasm, where the menu cannot attach yet —
    /// see `menu_bar::init_platform`) the spec is silently ignored. Events
    /// from an attached menu route to `App::on_menu_action`.
    pub menu_bar: Option<MenuBarSpec>,
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            title: "Zelo".to_owned(),
            size: Size::new(800.0, 600.0),
            menu_bar: None,
        }
    }
}

pub use zelo_core::PointerButton;

/// Cursor shape requested by the focused widget.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum CursorIcon {
    #[default]
    Default,
    Pointer,
    Text,
    ResizeHorizontal,
    ResizeVertical,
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
    KeyDown {
        key: Key,
        modifiers: Modifiers,
        repeat: bool,
    },
    KeyUp {
        key: Key,
        modifiers: Modifiers,
    },
    /// IME preedit text; [`None`] clears the composition.
    ImePreedit {
        text: Option<String>,
        cursor: Option<(usize, usize)>,
    },
    /// Committed text after an IME composition or a plain key press.
    TextCommitted(String),
    FocusChanged(bool),
    /// Dispatched when a background worker wakes the sleeping event loop.
    Wakeup,
    /// A scheduled timer reached its deadline; the app advances its timer queue.
    TimerFired,
    /// The OS switched between light (`false`) and dark (`true`) appearance.
    ThemeChanged(bool),
    /// A file was dropped onto the window.
    FileDropped(PathBuf),
    /// The pointer left the window surface.
    PointerLeft,
    /// The runner is exiting (final callback).
    Shutdown,
    /// Close requested by the OS/user. `on_event` returning `true`
    /// allows the close; `false` vetoes it (T22a).
    CloseRequested,
}

/// Application callback interface driven by a [`PlatformWindow`] backend.
pub trait PlatformApp {
    /// Installs a thread-safe callback that wakes the platform event loop.
    fn set_waker(&mut self, waker: WakeCallback) {
        let _ = waker;
    }

    /// Handles a platform event and returns `true` if a redraw is needed.
    fn on_event(&mut self, event: PlatformEvent) -> bool;

    /// Records a runner-detected runtime problem (e.g. the GPU presenter
    /// failed and the CPU presenter took over, decided once at startup)
    /// so it surfaces in the app's error state instead of vanishing.
    /// Returns `true` if a redraw is now needed.
    fn note_runtime_error(&mut self, _message: &str) -> bool {
        false
    }

    /// Renders the current frame and returns an RGBA8 buffer of `width * height * 4` bytes.
    fn render(&mut self, physical_width: u32, physical_height: u32, scale_factor: f32) -> &[u8];

    /// Optional updated window title to apply after handling an event.
    fn take_title_update(&mut self) -> Option<String> {
        None
    }

    /// Cursor shape for the pointer's current position.
    fn cursor_icon(&self) -> CursorIcon {
        CursorIcon::Default
    }

    /// Area the native IME should anchor its candidate window on, in logical pixels.
    ///
    /// The adapter re-applies it whenever focus or layout changes, so a CJK or
    /// emoji composition popup opens next to the text being edited.
    fn ime_cursor_area(&mut self) -> Option<Rect> {
        None
    }

    /// True while springs or transitions still need paced animation frames.
    fn wants_animation(&self) -> bool {
        false
    }

    /// Earliest timer deadline the loop should wake for, if any.
    ///
    /// Returning [`None`] lets the loop block on input with zero idle CPU.
    fn next_timer_deadline(&self) -> Option<Instant> {
        None
    }

    /// Full AccessKit tree, requested only once assistive technology activates.
    fn access_tree(&self, scale_factor: f32) -> Option<accesskit::TreeUpdate> {
        let _ = scale_factor;
        None
    }

    /// Handles a native menu-bar click and returns `true` if a redraw is needed.
    fn on_menu_action(&mut self, action: ActionId) -> bool {
        let _ = action;
        false
    }

    /// Handles an AccessKit action request and returns `true` if a redraw is needed.
    fn on_access_action(&mut self, request: accesskit::ActionRequest) -> bool {
        let _ = request;
        false
    }
}

/// Narrow windowing boundary so `winit`, `softbuffer`, `arboard`, and `rfd` stay isolated.
pub trait PlatformWindow {
    fn logical_size(&self) -> Size;
    fn scale_factor(&self) -> f32;
    fn in_live_resize(&self) -> bool;
    fn request_redraw(&mut self);
    fn set_title(&mut self, title: &str);
    fn set_cursor(&mut self, icon: CursorIcon);
    fn set_ime_cursor_area(&mut self, rect: Rect);
    fn clipboard_get(&mut self) -> Result<String, PlatformError>;
    fn clipboard_set(&mut self, text: &str) -> Result<(), PlatformError>;
    fn present_rgba(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), PlatformError>;
}
