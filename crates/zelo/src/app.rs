//! Ergonomic application runtime owning the whole Zelo stack and frame loop.

mod caret;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod caret_parity_tests;
mod cx;
pub mod errors;
mod interaction;
mod keyboard;
mod platform;
mod reconcile;
mod runtime;
mod tasks;
mod timers;
mod wakeup;

#[cfg(test)]
mod diagnostics_tests;
#[cfg(test)]
mod platform_present_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_transitions;
#[cfg(test)]
mod timer_clock_tests;

pub use cx::Cx;
pub use errors::ErrorCode;
pub use reconcile::ReconcileStats;
pub use runtime::{PresentScope, RESUME_DT, Runtime};
pub use tasks::{SpawnPanic, TaskSlot, TaskToken};
pub use timers::TimerId;
pub use wakeup::{WakeupSender, WorkerMessage};

use std::path::PathBuf;

use zelo_core::{ActionId, Color, KeyChord, NodeId, NodeKey, Point, Size};
use zelo_kit::El;
use zelo_platform::{PlatformError, PointerButton, WindowOptions, run_winit_app};

/// What the runtime should do after an event was handled.
///
/// `#[must_use]`: a handler that builds an `Update` and drops it silently
/// keeps the old frame, which is the most common "my button does nothing"
/// bug. Return it from the handler.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[must_use = "return this from the handler; a dropped Update keeps the current frame"]
pub enum Update {
    /// Nothing changed; keep the current frame.
    #[default]
    None,
    /// State changed; rebuild `App::view` before the next frame.
    Rebuild,
}

impl From<zelo_kit::EditOutcome> for Update {
    /// A changed edit rebuilds; an ignored or no-op event keeps the frame.
    ///
    /// This is what makes the field recipe one line:
    /// `return cx.edit_field(&mut self.draft, &event).into();`
    fn from(outcome: zelo_kit::EditOutcome) -> Self {
        if outcome.changed {
            Self::Rebuild
        } else {
            Self::None
        }
    }
}

/// Input and lifecycle events delivered to [`App::on_event`].
#[derive(Debug, Clone, PartialEq)]
pub enum AppEvent {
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
    /// The in-flight press was cancelled (a touch cancelled by the OS, a
    /// browser `pointercancel`, lost capture): the press and its capture
    /// clear without activating the control, and no activation is
    /// implied. Hover stays on the control under `position` (P0-02).
    PointerCancel {
        /// Where the pointer was when the gesture was cancelled.
        position: Point,
    },
    Scroll {
        delta_x: f32,
        delta_y: f32,
    },
    KeyDown {
        key: KeyChord,
    },
    KeyUp {
        key: KeyChord,
    },
    Text(String),
    ImePreedit {
        /// Composition text in progress (`None` clears it).
        text: Option<String>,
        cursor: Option<(usize, usize)>,
    },
    FocusChanged(bool),
    /// An assistive technology activated this node.
    #[deprecated(
        note = "never emitted; AccessKit clicks arrive as AppEvent::Activate (or on_action). Kept for source compatibility."
    )]
    AccessClick {
        node: NodeId,
    },
    /// The runtime activated a control: `Enter`/`Space` on the focused control,
    /// or an assistive technology click. Pointer presses stay
    /// [`AppEvent::PointerDown`], so an app keeps one activation reducer and
    /// calls it from both.
    Activate {
        node: NodeId,
        key: NodeKey,
        label: Option<String>,
    },
    /// The OS switched between light and dark appearance.
    ThemeChanged(bool),
    /// One file dropped onto the window (a multi-file drop arrives as one
    /// event per file, in drop order).
    FileDropped(PathBuf),
    /// A drag carrying a file hovered the window (Phase 7/J13): show a
    /// drop-target cue; [`AppEvent::HoveredFileCancelled`] clears it.
    HoveredFile(PathBuf),
    /// The file drag left without a drop (clear the hover cue).
    HoveredFileCancelled,
    /// OS accessibility display settings changed (Phase 7/J7), or the
    /// initial snapshot at startup: apply Reduce Motion / Increase
    /// Contrast / Reduce Transparency. Probe-free platforms never
    /// deliver this; `Cx::accessibility` then reads all-false.
    AccessibilityChanged(zelo_platform::DisplaySettings),
    /// A secondary pointer press on an interactive control, delivered after
    /// the matching `PointerDown`. Presses on empty space raise no event.
    ContextMenu {
        position: Point,
        key: NodeKey,
        node: NodeId,
    },
    /// An arrow/page/home/end key on the focused range or selection control
    /// (`Slider`/`Tab` roles), dispatched by the runtime instead of asking
    /// every app to re-derive it from raw key chords.
    ///
    /// `direction` is `+1`/`-1` for arrow keys (right/up increase,
    /// left/down decrease), `±10` for PageDown/PageUp, and
    /// `i32::MAX`/`i32::MIN` for End/Home (jump to the end/start). Apply it
    /// with the widget's own stepper (e.g. `RangeSliderState::step_by`).
    Step {
        node: NodeId,
        key: Option<NodeKey>,
        label: Option<String>,
        direction: i32,
    },
    /// Assistive technology set the text selection of a text input
    /// (AccessKit `SetTextSelection`, T24e). `anchor` and `focus` are
    /// byte indices into the node's text with direction preserved
    /// (anchor may follow focus); apply them with
    /// `TextEdit::select_range` in the reducer for the field's key.
    SetTextSelection {
        node: NodeId,
        key: Option<NodeKey>,
        label: Option<String>,
        anchor: usize,
        focus: usize,
    },
    /// The window was asked to close. The default is to close; call
    /// `cx.cancel_close()` during this event to veto (T22a).
    CloseRequested,
    /// The pointer left the window (hover and press state are cleared
    /// by the runtime before delivery).
    PointerLeft,
    /// A held key repeated. Delivered instead of `KeyDown` for repeats:
    /// activation never fires on repeats, but traversal, stepping, and
    /// text editing treat it like `KeyDown` (T22c). Editing code should
    /// handle `KeyDown | KeyRepeat` (see `Cx::edit_text`).
    KeyRepeat {
        key: KeyChord,
    },
    /// Escape inside the topmost dialog/menu/popover scope: dismiss the
    /// scope rooted at `node` (T28). Delivered instead of `KeyDown`.
    Dismiss {
        node: NodeId,
        key: Option<NodeKey>,
    },
    /// The runner is exiting (final event; flush state here).
    Shutdown,
}

/// A Zelo application: a retained view builder plus an event/action reducer.
///
/// Implementing `view` is enough: every handler has a default that keeps the
/// frame unchanged.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a Zelo app",
    label = "missing `impl App for {Self}`",
    note = "implement `fn view(&mut self, cx: &mut Cx<'_>) -> El`; every other method has a default"
)]
pub trait App: Sized + 'static {
    /// Builds (or rebuilds) the retained view tree for the current state.
    fn view(&mut self, cx: &mut Cx<'_>) -> El;

    /// Runs once after the first view is mounted, before the first frame.
    ///
    /// Apps register keybindings and other startup work here once
    /// instead of on every rebuild.
    fn init(&mut self, cx: &mut Cx<'_>) {
        let _ = cx;
    }

    /// Handles an input event.
    ///
    /// The default keeps the current frame, so an app that only reacts to
    /// actions or messages does not have to write an empty body.
    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        let _ = (event, cx);
        Update::None
    }

    /// Handles an action resolved from the keymap or an assistive technology.
    fn on_action(&mut self, action: ActionId, cx: &mut Cx<'_>) -> Update {
        let _ = (action, cx);
        Update::None
    }

    /// Handles a typed message sent from a background worker via
    /// [`WakeupSender::send`], or from an element via
    /// [`El::on_press`](zelo_kit::El::on_press).
    ///
    /// Element messages rebuild automatically — a control's payload is almost
    /// always a state change — so the handler may return [`Update::None`] and
    /// the new state still appears on the next frame. Worker and timer messages
    /// keep their explicit semantics: return [`Update::Rebuild`] when the view
    /// depends on data the handler changed.
    ///
    /// ```
    /// use zelo::prelude::*;
    ///
    /// #[derive(Clone)]
    /// enum Msg {
    ///     Add(u32),
    /// }
    ///
    /// #[derive(Default)]
    /// struct Counter {
    ///     total: u32,
    /// }
    ///
    /// impl App for Counter {
    ///     fn view(&mut self, _cx: &mut Cx<'_>) -> El {
    ///         col().p(8.0).gap(8.0).children([
    ///             text(format!("Total: {}", self.total)),
    ///             button("Add 2").on_press(Msg::Add(2)),
    ///         ])
    ///     }
    ///
    ///     fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
    ///         if let Some(Msg::Add(n)) = message.downcast_ref::<Msg>() {
    ///             self.total += n;
    ///         }
    ///         // An element message rebuilds whatever this returns.
    ///         Update::None
    ///     }
    /// }
    ///
    /// let mut rt = Runtime::new(Counter::default(), Size::new(200.0, 120.0));
    /// rt.frame(200, 120);
    /// # let _ = rt;
    /// ```
    fn on_message(&mut self, message: WorkerMessage, cx: &mut Cx<'_>) -> Update {
        let _ = (message, cx);
        Update::None
    }

    /// Receives every new framework diagnostic, once, after the frame that
    /// produced it.
    ///
    /// The runtime never calls this during `view` or paint, so logging,
    /// counting, or surfacing a toast here cannot disturb the frame. The
    /// default does nothing; a shipped app can `eprintln!` it, and the
    /// harness's `verify_app` reads the same list directly.
    fn on_diagnostic(&mut self, diagnostic: &zelo_core::Diagnostic, cx: &mut Cx<'_>) {
        let _ = (diagnostic, cx);
    }

    /// Advances app-owned animation by `dt_secs` before layout runs.
    ///
    /// Returning [`Update::Rebuild`] while a spring is still travelling keeps the
    /// frame loop alive; returning [`Update::None`] once it has settled lets the
    /// runtime fall back to a fully idle frame.
    fn on_tick(&mut self, dt_secs: f32, cx: &mut Cx<'_>) -> Update {
        let _ = (dt_secs, cx);
        Update::None
    }

    /// The app's ambient theme, copied into every [`Cx`] the runtime builds
    /// (view and every handler) and read back as [`Cx::theme`].
    ///
    /// Override it to switch the whole app between light and dark once per
    /// rebuild instead of rebuilding a theme per widget. Widgets still take an
    /// explicit `&Theme`, so pass `cx.theme()` to them.
    fn theme(&self) -> zelo_kit::Theme {
        zelo_kit::Theme::dark()
    }

    /// Cleared colour for the framebuffer. Defaults to the app's theme
    /// background, so a themed app never clears to the wrong canvas.
    fn background(&self) -> Color {
        self.theme().bg
    }

    /// Window title shown by the platform adapter when it changes.
    fn title(&self) -> Option<String> {
        None
    }
}

/// Runs `app` in a native window, owning the whole Zelo stack.
pub fn run<A: App>(options: WindowOptions, app: A) -> Result<(), PlatformError> {
    let runtime: Runtime<A> = Runtime::new(app, options.size);
    run_winit_app(options, runtime)
}

/// Runs `app` on the `wgpu` backend when an adapter is present, falling back
/// to the CPU rasterizer otherwise. Requires the `gpu` feature.
///
/// On `wasm32` there is no GPU presenter (and no native window): this takes
/// the same CPU fallback as the no-adapter path — web apps should use
/// `zelo_web::mount` instead.
#[cfg(feature = "gpu")]
pub fn run_gpu<A: App>(options: WindowOptions, app: A) -> Result<(), PlatformError> {
    #[cfg(target_arch = "wasm32")]
    {
        run(options, app)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::Arc;

        use zelo_gpu::{GpuRenderer, SharedGpu, WgpuPresenter};

        let width = (options.size.width).round().clamp(1.0, 16_384.0) as u32;
        let height = (options.size.height).round().clamp(1.0, 16_384.0) as u32;
        // Cheap adapter-only probe (T19): no throwaway renderer/device.
        // The live device is then created surface-compatibly by the
        // presenter factory and shared with the renderer; if that fails
        // the runner falls back to the CPU presenter once, at startup.
        if GpuRenderer::probe_adapter() {
            let shared = Arc::new(SharedGpu::new());
            let renderer = GpuRenderer::with_shared(shared.clone(), width, height);
            let runtime = Runtime::with_backend(app, options.size, renderer);
            zelo_platform::run_winit_app_with_presenter(
                options,
                runtime,
                move |window, physical_width, physical_height| {
                    WgpuPresenter::new_with_shared(
                        shared.clone(),
                        window,
                        physical_width,
                        physical_height,
                    )
                },
            )
        } else {
            run(options, app)
        }
    }
}
