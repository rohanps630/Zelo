//! Scripted, deterministic agent driver over a live Zelo application.

use std::path::Path;

use zelo_core::{Arena, Key, Modifiers, Point, Rect, Size, hit_test};
use zelo_cpu::SurfaceBuffer;

use crate::HarnessError;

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
    /// Scrolls by a logical delta.
    fn scroll(&mut self, delta_x: f32, delta_y: f32);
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
    /// Registers the bundled deterministic font before the first frame
    /// (provided no-op for targets without a font backend). `Agent::new`
    /// calls this by default; `Agent::with_system_fonts` opts out.
    fn register_bundled_font(&mut self) {}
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
}

impl<T: HarnessTarget> Agent<T> {
    /// Wraps `target`, registers the bundled deterministic font (so text
    /// renders identically on every machine/OS), and applies
    /// `scale_factor` before the first frame.
    #[must_use]
    pub fn new(target: T, scale_factor: f32) -> Self {
        Self::with_fonts(target, scale_factor, true)
    }

    /// Like [`Agent::new`] but keeps the host's system fonts — text metrics
    /// then depend on the machine, which is exactly what headless
    /// verification exists to avoid. Escape hatch for font-specific probes.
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
        }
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
        let mut rendered = 0u32;
        while rendered < max_frames {
            let dirty = self.frame();
            rendered = rendered.saturating_add(1);
            if !dirty && self.quiescent_frames >= 2 {
                return Ok(rendered);
            }
        }
        Err(HarnessError::QuiescenceTimeout {
            max_ms: u64::from(max_frames) * 8,
        })
    }

    /// Points at `position`, presses, releases, and settles the frames.
    pub fn click_at(&mut self, position: Point) -> Result<(), HarnessError> {
        self.target.pointer_move(position);
        self.target.pointer_down(position);
        self.target.pointer_up(position);
        self.wait_until_quiescent(8)?;
        Ok(())
    }

    /// Clicks the center of the first visible node carrying `label`.
    pub fn click_label(&mut self, label: &str) -> Result<Point, HarnessError> {
        let point = self.label_center(label).ok_or(HarnessError::MissingLabel {
            label: label.to_owned(),
        })?;
        self.click_at(point)?;
        Ok(point)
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

    /// Label of the node under `position`, if any.
    #[must_use]
    pub fn label_at(&self, position: Point) -> Option<String> {
        let arena = self.target.arena();
        let root = arena.root()?;
        let hit = hit_test(arena, root, position)?;
        arena.get(hit).and_then(|node| node.label.clone())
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

    /// Scrolls by a logical delta and settles the frames.
    pub fn scroll(&mut self, delta_x: f32, delta_y: f32) -> Result<(), HarnessError> {
        self.target.scroll(delta_x, delta_y);
        self.wait_until_quiescent(8)?;
        Ok(())
    }

    /// Resizes the viewport at a new device-pixel ratio.
    pub fn resize(&mut self, size: Size, scale_factor: f32) -> Result<(), HarnessError> {
        self.scale_factor = scale_factor.max(1.0);
        self.target.resize(size, self.scale_factor);
        self.wait_until_quiescent(8)?;
        Ok(())
    }

    /// Geometry and contrast invariant violations for the current frame.
    #[must_use]
    pub fn check_invariants(&self) -> Vec<crate::InvariantViolation> {
        let viewport = self.viewport_rect();
        crate::check_invariants(self.target.arena(), viewport)
    }

    /// Viewport rect implied by the current arena root.
    #[must_use]
    pub fn viewport_rect(&self) -> Rect {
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
