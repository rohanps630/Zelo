//! Scripted, deterministic agent driver over a live Zelo application.

mod pointer;

use std::path::Path;

use zelo_core::{Arena, Diagnostic, Key, Modifiers, Point, PointerButton, Rect, Size};
use zelo_cpu::SurfaceBuffer;

use crate::HarnessError;
use crate::diagnostic_log::DiagnosticLog;

/// AccessKit-style actions an [`Agent`] can request by label (T31a).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessActionKind {
    Click,
    Focus,
    Increment,
    Decrement,
    Expand,
    Collapse,
    /// Sets the text selection by character indices (`anchor`, `focus`)
    /// into the target node's text (T24e).
    SetTextSelection {
        anchor: usize,
        focus: usize,
    },
}

/// The narrow surface a headless app exposes so an [`Agent`] can script it.
///
/// `zelo::Runtime` implements this, so scripts run the *real* app runtime, not
/// a test-only imitation of it.
pub trait HarnessTarget {
    /// Moves the pointer to `position` (logical pixels).
    fn pointer_move(&mut self, position: Point);
    /// Presses the primary pointer at `position`.
    fn pointer_down(&mut self, position: Point);
    /// Releases the primary pointer at `position`.
    fn pointer_up(&mut self, position: Point);
    /// Cancels the pointer gesture at `position`: the press releases
    /// without activating anything (P0-02). Provided: targets that cannot
    /// cancel route to [`Self::pointer_up`]; the runtime overrides it.
    fn pointer_cancel(&mut self, position: Point) {
        self.pointer_up(position);
    }
    /// Presses `button` at `position`. Provided: routes to [`Self::pointer_down`]
    /// (primary semantics) unless overridden, so existing targets keep compiling.
    fn pointer_down_button(&mut self, _button: PointerButton, position: Point) {
        self.pointer_down(position);
    }
    /// Releases `button` at `position`. Provided, like [`Self::pointer_down_button`].
    fn pointer_up_button(&mut self, _button: PointerButton, position: Point) {
        self.pointer_up(position);
    }
    /// Scrolls by a logical delta.
    fn scroll(&mut self, delta_x: f32, delta_y: f32);
    /// Key press only (no release).
    fn key_down(&mut self, key: Key, modifiers: Modifiers) {
        let _ = (key, modifiers);
    }
    /// Key release only.
    fn key_up(&mut self, key: Key, modifiers: Modifiers) {
        let _ = (key, modifiers);
    }
    /// Held-key repeat.
    fn key_repeat(&mut self, key: Key, modifiers: Modifiers) {
        let _ = (key, modifiers);
    }
    /// IME preedit update (`None` text clears the composition).
    fn ime_preedit(&mut self, _text: Option<String>, _cursor: Option<(usize, usize)>) {}
    /// Window focus gained/lost.
    fn window_focus(&mut self, _focused: bool) {}
    /// OS appearance switched (`true` = dark).
    fn theme_change(&mut self, _dark: bool) {}
    /// Window close requested; returns `true` when the close is allowed.
    fn close_request(&mut self) -> bool {
        true
    }
    /// AccessKit action on the node labelled `label`.
    fn access_action(&mut self, _label: &str, _action: AccessActionKind) -> bool {
        false
    }
    /// Presses `key` with `modifiers`.
    fn key(&mut self, key: Key, modifiers: Modifiers);
    /// Commits typed text.
    fn text(&mut self, text: &str);
    /// Resizes the viewport.
    fn resize(&mut self, size: Size, scale_factor: f32);
    /// Applies `scale_factor` so the surface matches the requested DPR.
    ///
    /// Without it a scripted `2.0x` run still rendered at `1.0x`, so the
    /// `1.0 / 1.5 / 2.0` catalog sweep only ever checked one scale.
    fn set_scale_factor(&mut self, scale_factor: f32);
    /// Renders one frame and reports whether anything was repainted.
    fn frame(&mut self) -> bool;
    /// The live post-layout arena.
    fn arena(&self) -> &Arena;
    /// The presented pixel surface.
    fn surface(&self) -> &SurfaceBuffer;
    /// Clears every dirty flag and commits the painted frame baseline.
    fn settle(&mut self);
    /// First pipeline error of the last settled frame(s), when tracked.
    fn last_error(&self) -> Option<&str> {
        None
    }
    /// Every diagnostic recorded for the current frame, when tracked.
    fn diagnostics(&self) -> &[zelo_core::Diagnostic] {
        &[]
    }
    /// Rects repainted by the last settled frame, when the target tracks
    /// them (the runtime does; fakes may not).
    fn last_dirty(&self) -> &[Rect] {
        &[]
    }
    /// AccessKit summary when the target exposes an access tree.
    fn access_summary(&self) -> Option<zelo_paint::access::AccessSummary> {
        None
    }
    /// Registers bundled primaries before the first frame (no-op for
    /// font-less targets). `Agent::new` calls this; it does not disable
    /// system fallback behind the primaries (P2 default policy).
    fn register_bundled_font(&mut self) {}

    /// True while pending render recovery still demands another frame
    /// (F06): the agent must not settle mid-recovery.
    fn recovery_pending(&self) -> bool {
        false
    }

    /// Terminal failure after recovery exhaustion (V02): settlement must
    /// return an error instead of reporting a clean idle app.
    fn terminal_frame_error(&self) -> Option<String> {
        None
    }
}

/// Deterministic scripted driver that clicks, types, scrolls, and renders.
#[derive(Debug)]
pub struct Agent<T: HarnessTarget> {
    target: T,
    scale_factor: f32,
    frames: u64,
    last_dirty: bool,
    quiescent_frames: u32,
    paused: bool,
    window_size: Option<Size>,
    /// Diagnostics kept across every frame since
    /// [`Agent::begin_diagnostic_capture`] (P1-12).
    diagnostics: DiagnosticLog,
    /// First raw pipeline error seen since the last clear (A03), including
    /// frames driven inside `resize`'s settle loop.
    pub(crate) first_error: Option<String>,
}

impl<T: HarnessTarget> Agent<T> {
    /// Wraps `target`, registers bundled primaries (Latin renders
    /// identically on every machine/OS under the default policy), and
    /// applies `scale_factor` before the first frame.
    #[must_use]
    pub fn new(target: T, scale_factor: f32) -> Self {
        Self::with_fonts(target, scale_factor, true)
    }

    /// Validated constructor: rejects non-finite or non-positive scale
    /// factors (T31d). Values below 1.0 are clamped to 1.0 — the
    /// renderer requires a scale of at least 1.0 (V6-29).
    pub fn try_new(target: T, scale_factor: f32) -> Result<Self, HarnessError> {
        if !scale_factor.is_finite() || scale_factor <= 0.0 {
            return Err(HarnessError::InvalidScale {
                scale: scale_factor,
            });
        }
        Ok(Self::with_fonts(target, scale_factor, true))
    }

    /// Like [`Agent::new`] but skips bundled registration — the target's
    /// engine policy then decides (a `SystemOnly` target keeps pure host
    /// fonts). Escape hatch for font-specific probes; the default
    /// `Agent::new` path is the tested bundled+fallback stack (P2).
    #[must_use]
    pub fn with_system_fonts(target: T, scale_factor: f32) -> Self {
        Self::with_fonts(target, scale_factor, false)
    }

    fn with_fonts(mut target: T, scale_factor: f32, bundled: bool) -> Self {
        let scale_factor = scale_factor.max(1.0);
        if bundled {
            target.register_bundled_font();
        }
        target.set_scale_factor(scale_factor);
        Self {
            target,
            scale_factor,
            frames: 0,
            last_dirty: true,
            quiescent_frames: 0,
            paused: false,
            window_size: None,
            diagnostics: DiagnosticLog::default(),
            first_error: None,
        }
    }

    /// Starts keeping every diagnostic the target raises on any frame this
    /// agent runs, until the next call (P1-12).
    ///
    /// Diagnostics clear every frame, so a report raised inside
    /// `resize`'s settle frames or a Tab-travel press is gone by the time
    /// that helper returns; the log survives all of them.
    pub fn begin_diagnostic_capture(&mut self) {
        self.diagnostics.begin();
        self.diagnostics
            .record(self.target.diagnostics(), self.target.last_error());
    }

    /// Diagnostics kept since [`Agent::begin_diagnostic_capture`], oldest
    /// first and deduplicated across frames.
    #[must_use]
    pub fn captured_diagnostics(&self) -> &[Diagnostic] {
        self.diagnostics.entries()
    }

    #[must_use]
    pub fn target(&self) -> &T {
        &self.target
    }

    #[must_use]
    pub fn target_mut(&mut self) -> &mut T {
        &mut self.target
    }

    #[must_use]
    pub fn arena(&self) -> &Arena {
        self.target.arena()
    }

    #[must_use]
    pub fn scale_factor(&self) -> f32 {
        self.scale_factor
    }

    /// Number of frames rendered so far.
    #[must_use]
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// True when the last frame repainted nothing.
    #[must_use]
    pub fn is_quiescent(&self) -> bool {
        !self.last_dirty
    }

    /// Freezes animation time: `frame()` becomes a no-op that reports clean.
    ///
    /// A looping tween never settles on its own, so without this hook
    /// `wait_until_quiescent` could only time out; pausing lets a script assert
    /// the frozen frame deterministically instead of hanging.
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    #[must_use]
    pub const fn is_paused(&self) -> bool {
        self.paused
    }

    /// Renders exactly one frame. While paused this is a frozen no-op: it
    /// renders nothing, counts no frame, and reports clean only in the sense
    /// that nothing was painted — `wait_until_quiescent` refuses to lie.
    pub fn frame(&mut self) -> bool {
        if self.paused {
            return false;
        }
        self.last_dirty = self.target.frame();
        self.diagnostics
            .record(self.target.diagnostics(), self.target.last_error());
        if self.first_error.is_none()
            && let Some(error) = self.target.last_error()
        {
            self.first_error = Some(error.to_owned());
        }
        self.frames = self.frames.saturating_add(1);
        if self.last_dirty {
            self.quiescent_frames = 0;
        } else {
            self.quiescent_frames = self.quiescent_frames.saturating_add(1);
        }
        self.last_dirty
    }

    /// Renders frames until two consecutive frames repaint nothing.
    /// While paused this fails with [`HarnessError::Paused`] instead of
    /// reporting a frozen target as quiescent.
    pub fn wait_until_quiescent(&mut self, max_frames: u32) -> Result<u32, HarnessError> {
        if self.paused {
            return Err(HarnessError::Paused);
        }
        // Paint-only interaction transitions last 90ms (~11 frames at the
        // harness's 120Hz step), so a caller's 8-frame budget would time out
        // on a perfectly healthy settle. Always allow enough frames.
        let budget = max_frames.max(16);
        let mut rendered = 0u32;
        while rendered < budget {
            let dirty = self.frame();
            rendered = rendered.saturating_add(1);
            if let Some(error) = self.target.terminal_frame_error() {
                return Err(HarnessError::RuntimeFailure(error));
            }
            if !dirty && self.quiescent_frames >= 2 {
                return Ok(rendered);
            }
        }
        Err(HarnessError::QuiescenceTimeout {
            frames: rendered,
            // Nominal virtual time at the harness's fixed 120 Hz step.
            virtual_ms: u64::from(rendered) * 25 / 3,
        })
    }

    /// Clicks the center of the first visible node carrying `label` with
    /// an explicit pointer `button`.
    pub fn click_label_with(
        &mut self,
        button: PointerButton,
        label: &str,
    ) -> Result<Point, HarnessError> {
        let point = self.label_center(label).ok_or(HarnessError::MissingLabel {
            label: label.to_owned(),
        })?;
        self.click_at_with(button, point)?;
        Ok(point)
    }

    /// Clicks the center of the `n`-th (0-based) visible node carrying
    /// `label`, in arena order.
    pub fn click_label_nth(&mut self, label: &str, nth: usize) -> Result<Point, HarnessError> {
        let arena = self.target.arena();
        let centers: Vec<Point> = arena
            .iter()
            .filter(|(_, node)| node.visible && node.label.as_deref() == Some(label))
            .filter_map(|(id, _)| {
                let bounds = zelo_core::effective_bounds(arena, id)?;
                Some(Point::new(
                    bounds.x + bounds.width * 0.5,
                    bounds.y + bounds.height * 0.5,
                ))
            })
            .collect();
        let point = centers
            .get(nth)
            .copied()
            .ok_or(HarnessError::MissingLabel {
                label: label.to_owned(),
            })?;
        self.click_at(point)?;
        Ok(point)
    }

    /// Clicks the center of the visible node carrying `label`.
    /// Ambiguous labels (more than one visible match) are an error —
    /// use [`Agent::click_label_nth`] to pick one explicitly (T31d).
    pub fn click_label(&mut self, label: &str) -> Result<Point, HarnessError> {
        let count = self
            .target
            .arena()
            .iter()
            .filter(|(_, node)| node.visible && node.label.as_deref() == Some(label))
            .count();
        match count {
            0 => Err(HarnessError::MissingLabel {
                label: label.to_owned(),
            }),
            1 => self.click_label_nth(label, 0),
            _ => Err(HarnessError::AmbiguousLabel {
                label: label.to_owned(),
                count,
            }),
        }
    }

    /// Center of the first visible node carrying `label`, in logical pixels.
    #[must_use]
    pub fn label_center(&self, label: &str) -> Option<Point> {
        let arena = self.target.arena();
        let (id, _) = arena
            .iter()
            .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))?;
        let bounds = zelo_core::effective_bounds(arena, id)?;
        Some(Point::new(
            bounds.x + bounds.width * 0.5,
            bounds.y + bounds.height * 0.5,
        ))
    }

    /// Types `text` as a committed input event.
    pub fn type_text(&mut self, text: &str) -> Result<(), HarnessError> {
        self.target.text(text);
        self.wait_until_quiescent(8)?;
        Ok(())
    }

    /// Presses and releases a key with no modifiers.
    pub fn press_key(&mut self, key: Key) -> Result<(), HarnessError> {
        self.press_key_with(key, Modifiers::NONE)
    }

    /// Presses and releases a key with `modifiers`.
    pub fn press_key_with(&mut self, key: Key, modifiers: Modifiers) -> Result<(), HarnessError> {
        self.target.key(key, modifiers);
        self.wait_until_quiescent(8)?;
        Ok(())
    }

    /// Key press only (no release); see [`Agent::key_up`].
    pub fn key_down(&mut self, key: Key, modifiers: Modifiers) -> Result<(), HarnessError> {
        self.target.key_down(key, modifiers);
        self.wait_until_quiescent(8)?;
        Ok(())
    }

    /// Key release only.
    pub fn key_up(&mut self, key: Key, modifiers: Modifiers) -> Result<(), HarnessError> {
        self.target.key_up(key, modifiers);
        self.wait_until_quiescent(8)?;
        Ok(())
    }

    /// Held-key repeat (one repeat event).
    pub fn key_repeat(&mut self, key: Key, modifiers: Modifiers) -> Result<(), HarnessError> {
        self.target.key_repeat(key, modifiers);
        self.wait_until_quiescent(8)?;
        Ok(())
    }

    /// IME preedit update (`None` clears the composition).
    pub fn ime_preedit(
        &mut self,
        text: Option<String>,
        cursor: Option<(usize, usize)>,
    ) -> Result<(), HarnessError> {
        self.target.ime_preedit(text, cursor);
        self.wait_until_quiescent(8)?;
        Ok(())
    }

    /// Window focus gained/lost.
    pub fn set_window_focus(&mut self, focused: bool) -> Result<(), HarnessError> {
        self.target.window_focus(focused);
        self.wait_until_quiescent(8)?;
        Ok(())
    }

    /// OS appearance switch (`true` = dark).
    pub fn theme_change(&mut self, dark: bool) -> Result<(), HarnessError> {
        self.target.theme_change(dark);
        self.wait_until_quiescent(8)?;
        Ok(())
    }

    /// Requests window close; returns `true` when the app allows it.
    pub fn close_request(&mut self) -> Result<bool, HarnessError> {
        let allowed = self.target.close_request();
        self.wait_until_quiescent(8)?;
        Ok(allowed)
    }

    /// Requests an AccessKit-style action on the node labelled `label`.
    pub fn access_action_on(
        &mut self,
        label: &str,
        action: AccessActionKind,
    ) -> Result<bool, HarnessError> {
        let handled = self.target.access_action(label, action);
        self.wait_until_quiescent(8)?;
        Ok(handled)
    }

    /// Scrolls by a logical delta and settles the frames.
    pub fn scroll(&mut self, delta_x: f32, delta_y: f32) -> Result<(), HarnessError> {
        self.target.scroll(delta_x, delta_y);
        self.wait_until_quiescent(8)?;
        Ok(())
    }

    /// Resizes the viewport at a new device-pixel ratio. Scale factors
    /// below 1.0 are clamped to 1.0 — the renderer requires a scale of
    /// at least 1.0 (V6-29); non-finite or non-positive scales error.
    pub fn resize(&mut self, size: Size, scale_factor: f32) -> Result<(), HarnessError> {
        if !scale_factor.is_finite() || scale_factor <= 0.0 {
            return Err(HarnessError::InvalidScale {
                scale: scale_factor,
            });
        }
        let scale_factor = scale_factor.max(1.0);
        self.scale_factor = scale_factor;
        self.window_size = Some(size);
        self.target.resize(size, scale_factor);
        self.wait_until_quiescent(8)?;
        Ok(())
    }

    /// Geometry and contrast invariant violations for the current frame.
    #[must_use]
    pub fn check_invariants(&self) -> Vec<crate::InvariantViolation> {
        let viewport = self.viewport_rect();
        crate::check_invariants(self.target.arena(), viewport)
    }

    /// Viewport rect: the window size the harness set via `resize`
    /// (falling back to the arena root's bounds before any resize).
    #[must_use]
    pub fn viewport_rect(&self) -> Rect {
        if let Some(size) = self.window_size {
            return Rect::new(0.0, 0.0, size.width, size.height);
        }
        let root = self.target.arena().root();
        root.and_then(|root| self.target.arena().get(root).map(|node| node.bounds))
            .unwrap_or(Rect::ZERO)
    }

    /// Encodes the presented surface as PNG bytes.
    pub fn encode_png(&self) -> Result<Vec<u8>, HarnessError> {
        let surface = self.target.surface();
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, surface.width(), surface.height());
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header()?;
            writer.write_image_data(surface.pixels())?;
        }
        Ok(out)
    }

    /// Writes the presented surface to a PNG file.
    pub fn write_png(&self, path: &Path) -> Result<(), HarnessError> {
        std::fs::write(path, self.encode_png()?)?;
        Ok(())
    }

    /// Clears dirty flags so the next frame is a true idle frame.
    pub fn settle(&mut self) {
        self.target.settle();
    }
}
