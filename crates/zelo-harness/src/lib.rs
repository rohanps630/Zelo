//! Deterministic virtual-clock headless engine, JSON geometry-invariant checks, and PNG export.

pub mod audit;
pub mod bench;
pub mod contrast;
mod diagnostic_log;
pub mod driver;
pub mod geometry;
pub mod inspect;
pub mod located;
pub mod snapshot;
pub mod sparkline;
pub mod sweep;
pub mod verify;

use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use zelo_core::{Arena, Color, Live, NodeId, Rect, SemanticRole, Size};
use zelo_cpu::CpuRenderer;
use zelo_paint::{DirtyRegions, PaintArena, PaintList, Renderer, emit_arena};

/// Errors produced by the headless verification harness.
#[derive(Debug, Error)]
pub enum HarnessError {
    #[error("failed to encode PNG: {0}")]
    PngEncode(#[from] png::EncodingError),
    #[error("failed to write PNG file: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to serialize semantic tree: {0}")]
    Json(#[from] serde_json::Error),
    #[error("session did not reach quiescence within {frames} frames ({virtual_ms}ms nominal)")]
    QuiescenceTimeout { frames: u32, virtual_ms: u64 },
    #[error("label {label:?} matches {count} visible nodes; use click_label_nth")]
    AmbiguousLabel { label: String, count: usize },
    #[error("invalid scale factor {scale}: must be finite and positive")]
    InvalidScale { scale: f32 },
    #[error("no visible node is labelled {label:?}")]
    MissingLabel { label: String },
    #[error("agent is paused; unpause before waiting for quiescence")]
    Paused,
    #[error("runtime frame failure: {0}")]
    RuntimeFailure(String),
}

/// Machine-checkable layout and accessibility invariant violations for CI and coding agents.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum InvariantViolation {
    ZeroSizedVisible {
        label: Option<String>,
        role: SemanticRole,
    },
    OffscreenFocus {
        label: Option<String>,
        bounds: Rect,
    },
    OverlappingInteractiveTargets {
        first_label: Option<String>,
        second_label: Option<String>,
    },
    ClippedByParent {
        child_label: Option<String>,
        parent_label: Option<String>,
        overflow_px: f32,
    },
    LowContrast {
        label: Option<String>,
        ratio: f32,
        min_required: f32,
    },
    /// Measured text extent exceeds the node's own bounds.
    TextOverflow {
        label: Option<String>,
        overflow_w: f32,
        overflow_h: f32,
    },
}

/// Compact semantic node for agent inspection (mirrors AccessKit metadata).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SemanticNode {
    pub role: SemanticRole,
    pub label: Option<String>,
    pub bounds: Rect,
    pub visible: bool,
    pub focusable: bool,
    pub focused: bool,
    /// Checked or selected state, when the role carries one.
    pub checked: Option<bool>,
    /// Numeric value, when the role is a range or progress meter.
    pub numeric_value: Option<f64>,
    /// Lower numeric bound, when the role carries one.
    pub numeric_min: Option<f64>,
    /// Upper numeric bound, when the role carries one.
    pub numeric_max: Option<f64>,
    /// Expanded state, when the role can open or close.
    pub expanded: Option<bool>,
    /// Whether the control refuses input.
    pub disabled: bool,
    /// Whether the value currently fails validation.
    pub invalid: bool,
    /// Whether the field must be filled before submit.
    pub required: bool,
    /// Accessible description linked to the control.
    pub description: Option<String>,
    /// Live-region politeness, when the node announces changes.
    pub live: Option<Live>,
    /// Hierarchical level, when in a leveled structure.
    pub level: Option<u32>,
    /// String value of input-like roles (text inputs, sliders).
    pub value: Option<String>,
    /// Advertised AccessKit action names for this node.
    pub actions: Vec<String>,
}

pub use audit::{SnapshotReport, ViewportSpec};
pub use bench::{BenchOptions, BenchReport, HOVER_SPARKLINE_BUDGET_MS, bench_app};
pub use driver::{AccessActionKind, Agent, HarnessTarget};
pub(crate) use geometry::{clipped_by_ancestor, effective_background};
pub use inspect::{InspectTopic, inspect};
pub use located::{DEFAULT_REPORT_CAP, Located, check_invariants_located, kind_name, report_json};
pub use snapshot::{assert_snapshot, assert_snapshot_with, surface_checksum};
pub use sparkline::{FRAME_RING_CAPACITY, FrameRing};
pub use sweep::{SweepReport, SweepResult, sweep, sweep_items};
pub use verify::{VerifyCell, VerifyOptions, VerifyReport, default_cells, verify_app};

/// Runs automatic geometry and contrast invariant checks directly against the post-layout [`Arena`].
///
/// Projects [`check_invariants_located`] down to the bare violations, so
/// ordering and results are identical.
#[must_use]
pub fn check_invariants(arena: &Arena, viewport: Rect) -> Vec<InvariantViolation> {
    located::check_invariants_located(arena, viewport)
        .into_iter()
        .map(|located| located.violation)
        .collect()
}

/// Advertised AccessKit action names, mirroring `zelo-paint`'s rule table.
fn advertised_actions(node: &zelo_core::Node) -> Vec<String> {
    let mut actions = Vec::new();
    if node.focusable && !node.disabled {
        actions.push("Focus".to_owned());
    }
    if node.role.is_control() && node.role != SemanticRole::TextInput && !node.disabled {
        actions.push("Click".to_owned());
    }
    if node.role == SemanticRole::Slider && !node.disabled {
        actions.push("Increment".to_owned());
        actions.push("Decrement".to_owned());
    }
    if node.role == SemanticRole::TextInput && !node.disabled && node.text.is_some() {
        actions.push("SetTextSelection".to_owned());
    }
    if !node.disabled {
        match node.expanded {
            Some(true) => actions.push("Collapse".to_owned()),
            Some(false) => actions.push("Expand".to_owned()),
            None => {}
        }
    }
    actions
}

/// Serializes the arena's semantic nodes to pretty-printed JSON.
pub fn dump_semantic_json(arena: &Arena) -> Result<String, HarnessError> {
    let nodes: Vec<SemanticNode> = arena
        .iter()
        .map(|(_, n)| SemanticNode {
            role: n.role,
            label: n.label.clone(),
            bounds: n.bounds,
            visible: n.visible,
            focusable: n.focusable,
            focused: n.focused,
            checked: n.checked,
            numeric_value: n.numeric.map(|value| value.value),
            numeric_min: n.numeric.and_then(|value| value.min),
            numeric_max: n.numeric.and_then(|value| value.max),
            expanded: n.expanded,
            disabled: n.disabled,
            invalid: n.invalid,
            required: n.required,
            description: n.description.clone(),
            live: n.live,
            level: n.level,
            value: matches!(n.role, SemanticRole::TextInput | SemanticRole::Slider)
                .then(|| n.text.clone())
                .flatten(),
            actions: advertised_actions(n),
        })
        .collect();
    Ok(serde_json::to_string_pretty(&nodes)?)
}

/// Deterministic virtual-clock headless session sharing the production CPU pixel pipeline.
#[derive(Debug)]
pub struct HeadlessSession {
    viewport: Size,
    scale_factor: f32,
    clock_ms: u64,
    paint_arena: PaintArena,
    renderer: CpuRenderer,
}

impl HeadlessSession {
    /// Default-policy session (P2): bundled primaries + system fallback.
    #[must_use]
    pub fn new(logical_size: Size, scale_factor: f32) -> Self {
        Self::with_fonts(logical_size, scale_factor, zelo_cpu::FontPolicy::default())
    }

    /// System-fonts-only session (`FontPolicy::SystemOnly`).
    #[must_use]
    pub fn with_system_fonts(logical_size: Size, scale_factor: f32) -> Self {
        Self::with_fonts(logical_size, scale_factor, zelo_cpu::FontPolicy::SystemOnly)
    }

    /// Bundled-only session (`FontPolicy::BundledOnly`): no host scan.
    #[must_use]
    pub fn with_bundled_only(logical_size: Size, scale_factor: f32) -> Self {
        Self::with_fonts(
            logical_size,
            scale_factor,
            zelo_cpu::FontPolicy::BundledOnly,
        )
    }

    fn with_fonts(logical_size: Size, scale_factor: f32, policy: zelo_cpu::FontPolicy) -> Self {
        let dpr = scale_factor.max(1.0);
        let phys_w = (logical_size.width * dpr).round().clamp(1.0, 16_384.0) as u32;
        let phys_h = (logical_size.height * dpr).round().clamp(1.0, 16_384.0) as u32;
        let mut renderer = CpuRenderer::with_policy(phys_w, phys_h, policy);
        if policy.uses_bundled() {
            renderer.use_bundled_font();
        }
        Self {
            viewport: logical_size,
            scale_factor: dpr,
            clock_ms: 0,
            paint_arena: PaintArena::new(),
            renderer,
        }
    }

    #[must_use]
    pub const fn clock_ms(&self) -> u64 {
        self.clock_ms
    }

    #[must_use]
    pub fn renderer(&self) -> &CpuRenderer {
        &self.renderer
    }

    /// Mutable text engine, so layout can measure exactly what the CPU paints.
    pub fn text_engine_mut(&mut self) -> &mut zelo_cpu::TextEngine {
        self.renderer.text_engine_mut()
    }

    #[must_use]
    pub fn viewport_rect(&self) -> Rect {
        Rect::new(0.0, 0.0, self.viewport.width, self.viewport.height)
    }

    pub fn step_ms(&mut self, delta_ms: u64) {
        self.clock_ms = self.clock_ms.saturating_add(delta_ms);
    }

    /// Steps the virtual clock in fixed increments until `tick` reports quiescence (`false`).
    pub fn wait_until_quiescent<F>(
        &mut self,
        step_ms: u64,
        max_ms: u64,
        mut tick: F,
    ) -> Result<u64, HarnessError>
    where
        F: FnMut(f32) -> bool,
    {
        let step = step_ms.max(1);
        let mut elapsed = 0u64;
        while elapsed <= max_ms {
            let active = tick(step as f32 / 1000.0);
            if !active {
                return Ok(elapsed);
            }
            self.step_ms(step);
            elapsed = elapsed.saturating_add(step);
        }
        Err(HarnessError::QuiescenceTimeout {
            frames: u32::try_from(elapsed / step).unwrap_or(u32::MAX),
            virtual_ms: elapsed,
        })
    }

    /// Emits `PaintIR` from a post-layout read-only [`Arena`] and renders to the CPU buffer.
    pub fn render_arena(&mut self, arena: &Arena, root: NodeId, clear_color: Color) {
        let mut list = self.paint_arena.begin_frame(self.scale_factor);
        let mut dirty = DirtyRegions::new();
        emit_arena(arena, root, &mut list, &mut dirty);
        // `Infallible` today; the assert keeps a silent blank frame
        // impossible if the harness renderer ever becomes fallible.
        debug_assert!(self.renderer.render(&list, &dirty, clear_color).is_ok());
    }

    /// Builds a `PaintList` via `paint_fn` and renders it into the pooled CPU surface.
    pub fn render_frame<F>(&mut self, clear_color: Color, paint_fn: F)
    where
        F: FnOnce(&mut PaintList<'_>),
    {
        let mut list = self.paint_arena.begin_frame(self.scale_factor);
        paint_fn(&mut list);
        let dirty = DirtyRegions::new();
        debug_assert!(self.renderer.render(&list, &dirty, clear_color).is_ok());
    }

    /// Encodes the current framebuffer to PNG bytes in memory.
    pub fn encode_png(&self) -> Result<Vec<u8>, HarnessError> {
        let surface = self.renderer.surface();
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

    /// Writes the current framebuffer to a PNG file on disk.
    pub fn write_png(&self, path: &Path) -> Result<(), HarnessError> {
        let bytes = self.encode_png()?;
        std::fs::write(path, bytes)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
