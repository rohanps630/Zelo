//! Narrow OS windowing abstraction isolating `winit`, clipboard, dialogs, and AccessKit.

pub mod access;
pub mod clipboard;
pub mod dialogs;
pub mod input_map;
pub mod menu_bar;
pub mod power;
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
pub use power::{
    PowerMonitor, PowerSnapshot, PowerState, power_snapshot, recommended_frame_interval,
    start_power_monitor,
};
pub use presenter::{PresentOutcome, Presenter, SoftbufferPresenter};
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

/// Titlebar treatment requested at window creation.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum WindowChrome {
    /// Standard OS titlebar (the default, unchanged for existing apps).
    #[default]
    Standard,
    /// Native macOS unified titlebar/toolbar with a transparent titlebar
    /// and a full-size content view. Only applied on macOS.
    UnifiedTitlebar { height: f32 },
}

/// Titlebar colour scheme. `System` follows the OS appearance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WindowTheme {
    #[default]
    System,
    Dark,
    Light,
}

/// Initial native window configuration.
#[derive(Debug, Clone)]
pub struct WindowOptions {
    pub title: String,
    pub size: Size,
    /// Human display name for the application menu and About/Quit items
    /// (Phase 7/J3/J14). `None` falls back to `title`. For a `.app`
    /// bundle, `CFBundleDisplayName`/`CFBundleName` in Info.plist is what
    /// AppKit shows as the menu-bar/Dock name; keep the two in sync.
    pub app_name: Option<String>,
    /// Minimum inner size enforced by the OS window (Phase 7/J9):
    /// `Some(Size::new(480.0, 360.0))` by default, so a 200×150 resize is
    /// rejected by the window manager instead of clipping content.
    /// `None` imposes no minimum.
    pub min_size: Option<Size>,
    /// Native menu bar to install, replacing the default App/Edit/Window
    /// menu. Events from an attached menu route to `App::on_menu_action`.
    /// On Windows/Linux and wasm the menu cannot attach yet — see
    /// `menu_bar::init_platform` — and keyboard accelerators still apply
    /// through the text-edit path.
    pub menu_bar: Option<MenuBarSpec>,
    /// Titlebar treatment; defaults to [`WindowChrome::Standard`].
    pub chrome: WindowChrome,
    /// Titlebar appearance; defaults to [`WindowTheme::System`].
    pub theme: WindowTheme,
}

impl WindowOptions {
    /// Window options with `title` and every other field at its default:
    /// 800×600, a 480×360 minimum, no app name and no custom menu bar.
    ///
    /// `zelo::run(WindowOptions::new("Notes"), app)` is the whole `main`
    /// body when no other option is needed.
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    /// Sets the initial inner size in logical pixels.
    #[must_use]
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.size = Size::new(width, height);
        self
    }

    /// Sets the minimum inner size in logical pixels, enforced by the OS
    /// window so content is never clipped by a smaller resize.
    #[must_use]
    pub fn min_size(mut self, width: f32, height: f32) -> Self {
        self.min_size = Some(Size::new(width, height));
        self
    }

    /// Requests a titlebar treatment (applied on macOS only).
    #[must_use]
    pub fn chrome(mut self, chrome: WindowChrome) -> Self {
        self.chrome = chrome;
        self
    }

    /// Requests a titlebar colour scheme; `System` follows the OS.
    #[must_use]
    pub fn theme(mut self, theme: WindowTheme) -> Self {
        self.theme = theme;
        self
    }
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            title: "Zelo".to_owned(),
            size: Size::new(800.0, 600.0),
            app_name: None,
            min_size: Some(Size::new(480.0, 360.0)),
            menu_bar: None,
            chrome: WindowChrome::Standard,
            theme: WindowTheme::System,
        }
    }
}

/// OS accessibility display settings (Phase 7/J7), read at startup and
/// re-delivered when they change. All-false on platforms without a probe
/// (Windows/Linux wasm desktop sources; web reduced-motion arrives via
/// the web frontend's own `Runtime::set_reduced_motion`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DisplaySettings {
    /// `NSWorkspace.accessibilityDisplayShouldReduceMotion` on macOS.
    pub reduce_motion: bool,
    /// `NSWorkspace.accessibilityDisplayShouldIncreaseContrast` on macOS.
    pub increase_contrast: bool,
    /// `NSWorkspace.accessibilityDisplayShouldReduceTransparency` on macOS.
    pub reduce_transparency: bool,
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
    NotAllowed,
    Grab,
    Grabbing,
    Move,
}

/// Platform-agnostic input and lifecycle events delivered to `zelo-core`.
#[derive(Debug, Clone, PartialEq)]
pub enum PlatformEvent {
    Resized {
        size: Size,
        scale_factor: f32,
    },
    PointerMoved(Point),
    PointerDown {
        button: PointerButton,
        position: Point,
    },
    PointerUp {
        button: PointerButton,
        position: Point,
    },
    /// The in-flight gesture was cancelled by the OS or browser (a touch
    /// cancelled, capture lost): the press releases without activating
    /// anything under the pointer (P0-02). Never delivered as
    /// `PointerUp`.
    PointerCancel {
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
    /// A drag carrying a file entered/hovered the window (Phase 7/J13);
    /// pair with a visible drop-target cue in the app.
    HoveredFile(PathBuf),
    /// The file drag left the window without a drop (Phase 7/J13).
    HoveredFileCancelled,
    /// OS accessibility display settings changed (Phase 7/J7); carries
    /// the full new snapshot, delivered once at startup too.
    AccessibilityChanged(DisplaySettings),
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

    /// Renders and reports whether the resulting pixels should be presented.
    /// Existing implementations inherit the historical always-present behavior.
    /// Runtime adapters can suppress failed frames while allowing clean replays.
    fn render_with_status(
        &mut self,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
    ) -> (bool, &[u8]) {
        (
            true,
            self.render(physical_width, physical_height, scale_factor),
        )
    }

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

    /// Terminal startup failure (F04): when the app can never present a
    /// first frame (e.g. initial layout exhausted its retries while the
    /// window is still hidden), the runner exits with this message.
    fn startup_failure(&self) -> Option<String> {
        None
    }

    /// True when the last frame transaction committed (F07): accessibility
    /// and IME state may only publish from committed frames.
    fn frame_committed(&self) -> bool {
        true
    }

    /// Confirms that the last committed frame was physically presented
    /// (V05): accessibility and IME publication wait for this signal.
    fn frame_presented(&mut self) {}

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
    fn request_redraw(&mut self);
    fn set_title(&mut self, title: &str);
    fn set_cursor(&mut self, icon: CursorIcon);
    fn set_ime_cursor_area(&mut self, rect: Rect);
    fn clipboard_get(&mut self) -> Result<String, PlatformError>;
    fn clipboard_set(&mut self, text: &str) -> Result<(), PlatformError>;
    fn present_rgba(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), PlatformError>;
}
