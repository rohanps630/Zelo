//! Deterministic virtual-clock headless engine, JSON geometry-invariant checks, and PNG export.

pub mod audit;
pub mod driver;

use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use zelo_core::{Arena, Color, FontWeight, NodeId, Rect, SemanticRole, Size};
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
    #[error("session did not reach quiescence within {max_ms}ms")]
    QuiescenceTimeout { max_ms: u64 },
    #[error("no visible node is labelled {label:?}")]
    MissingLabel { label: String },
    #[error("agent is paused; unpause before waiting for quiescence")]
    Paused,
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
    /// Measured text extent exceeds the node's own bounds (a label that
    /// wrapped or squeezed past its pill/box, painting outside it).
    TextOverflow {
        label: Option<String>,
        overflow_w: f32,
        overflow_h: f32,
    },
}

/// Compact semantic node exported for agent inspection (mirrors AccessKit metadata).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SemanticNode {
    pub role: SemanticRole,
    pub label: Option<String>,
    pub bounds: Rect,
    pub visible: bool,
    pub focusable: bool,
    pub focused: bool,
}

pub use audit::{SnapshotReport, ViewportSpec};
pub use driver::{Agent, HarnessTarget};

/// Runs automatic geometry and contrast invariant checks directly against the post-layout [`Arena`].
#[must_use]
pub fn check_invariants(arena: &Arena, viewport: Rect) -> Vec<InvariantViolation> {
    let mut violations = Vec::new();
    let mut interactive = Vec::new();

    for (id, node) in arena.iter() {
        if !node.visible {
            continue;
        }
        if node.bounds.is_empty() && (node.focusable || node.label.is_some()) {
            violations.push(InvariantViolation::ZeroSizedVisible {
                label: node.label.clone(),
                role: node.role,
            });
        }
        // Text wider/taller than its own box — unless an ancestor clips
        // it on purpose (code wells, search triggers with overflow
        // hidden), in visible-overflow contexts it paints outside.
        if node.text.is_some()
            && !node.bounds.is_empty()
            && !clipped_by_ancestor(arena, node.parent)
        {
            let overflow_w = (node.text_size.width - node.bounds.width).max(0.0);
            let overflow_h = (node.text_size.height - node.bounds.height).max(0.0);
            if overflow_w > 2.0 || overflow_h > 2.0 {
                violations.push(InvariantViolation::TextOverflow {
                    label: node.label.clone(),
                    overflow_w,
                    overflow_h,
                });
            }
        }
        if node.focused && !viewport.intersects(node.bounds) {
            violations.push(InvariantViolation::OffscreenFocus {
                label: node.label.clone(),
                bounds: node.bounds,
            });
        }
        // Contrast against the *effective* background: the node's own fill
        // composited over its ancestors' (the usual pattern — muted text in
        // a bare child of a card — used to escape this check entirely).
        // Large text (WCAG: >= 18px, or >= 14px bold) requires only 3:1.
        if let Some(fg) = node.fg_color
            && let Some(bg) = effective_background(arena, Some(id))
        {
            let large = node.font_size >= 18.0
                || (node.font_size >= 14.0 && node.font_weight == FontWeight::Bold);
            let min_required = if large { 3.0 } else { 4.5 };
            let ratio = fg.over(bg).contrast_ratio(bg);
            if ratio < min_required {
                violations.push(InvariantViolation::LowContrast {
                    label: node.label.clone(),
                    ratio,
                    min_required,
                });
            }
        }
        if let Some(parent_id) = node.parent
            && let Some(parent) = arena.get(parent_id)
            && !parent.bounds.is_empty()
            && !node.bounds.is_empty()
            && parent.layout.overflow == zelo_core::Overflow::Visible
        {
            let overflow_right = (node.bounds.right() - parent.bounds.right()).max(0.0);
            let overflow_bottom = (node.bounds.bottom() - parent.bounds.bottom()).max(0.0);
            let overflow = overflow_right.max(overflow_bottom);
            if overflow > 0.5 {
                violations.push(InvariantViolation::ClippedByParent {
                    child_label: node.label.clone(),
                    parent_label: parent.label.clone(),
                    overflow_px: overflow,
                });
            }
        }
        if node.focusable && !node.bounds.is_empty() {
            interactive.push((node.parent, node.label.clone(), node.bounds));
        }
    }

    for i in 0..interactive.len() {
        for j in (i + 1)..interactive.len() {
            if interactive[i].0 == interactive[j].0 && interactive[i].2.intersects(interactive[j].2)
            {
                violations.push(InvariantViolation::OverlappingInteractiveTargets {
                    first_label: interactive[i].1.clone(),
                    second_label: interactive[j].1.clone(),
                });
            }
        }
    }

    violations
}

/// True when any ancestor clips its subtree (`overflow` other than
/// `Visible`) — text past its box there is clipped by design.
fn clipped_by_ancestor(arena: &Arena, mut current: Option<NodeId>) -> bool {
    let mut depth = 0_usize;
    while let Some(id) = current {
        depth += 1;
        if depth > 64 {
            break;
        }
        let Some(node) = arena.get(id) else {
            break;
        };
        if node.layout.overflow != zelo_core::Overflow::Visible {
            return true;
        }
        current = node.parent;
    }
    false
}

/// The backdrop a node actually paints against: its own `bg_color`
/// composited source-over through ancestor fills until opaque. `None` when
/// no opaque ancestor exists (the backdrop is unknowable — contrast is then
/// not judged rather than guessed).
fn effective_background(arena: &Arena, mut current: Option<NodeId>) -> Option<Color> {
    let mut accumulated = Color::TRANSPARENT;
    let mut depth = 0_usize;
    while let Some(id) = current {
        depth += 1;
        if depth > 64 {
            break;
        }
        let node = arena.get(id)?;
        if let Some(bg) = node.bg_color {
            accumulated = accumulated.over(bg);
            if accumulated.is_opaque() {
                return Some(accumulated);
            }
        }
        current = node.parent;
    }
    None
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
    /// Creates a session with the bundled deterministic font registered
    /// before the first frame, so text renders identically everywhere.
    #[must_use]
    pub fn new(logical_size: Size, scale_factor: f32) -> Self {
        Self::with_fonts(logical_size, scale_factor, true)
    }

    /// Like [`HeadlessSession::new`] but keeps host system fonts (see
    /// `Agent::with_system_fonts` for when that is ever what you want).
    #[must_use]
    pub fn with_system_fonts(logical_size: Size, scale_factor: f32) -> Self {
        Self::with_fonts(logical_size, scale_factor, false)
    }

    fn with_fonts(logical_size: Size, scale_factor: f32, bundled: bool) -> Self {
        let dpr = scale_factor.max(1.0);
        let phys_w = (logical_size.width * dpr).round().clamp(1.0, 16_384.0) as u32;
        let phys_h = (logical_size.height * dpr).round().clamp(1.0, 16_384.0) as u32;
        let mut renderer = CpuRenderer::new(phys_w, phys_h);
        if bundled {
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
        Err(HarnessError::QuiescenceTimeout { max_ms })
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
mod tests {
    use super::*;
    use zelo_core::{Edges, FlexDirection, FramePhase, LayoutStyle, Node, compute_layout};

    #[test]
    fn full_three_phase_pipeline_passes_invariants_across_dprs()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut arena = Arena::new();
        let root = arena.insert(Node {
            layout: LayoutStyle {
                direction: FlexDirection::Column,
                padding: Edges::all(20.0),
                gap: 12.0,
                ..LayoutStyle::default()
            },
            bg_color: Some(Color::rgb(24, 26, 32)),
            radius: 12.0,
            ..Node::default()
        })?;
        let btn = arena.insert(Node {
            role: SemanticRole::Button,
            focusable: true,
            focused: true,
            label: Some("SAVE".to_owned()),
            text: Some("SAVE".to_owned()),
            bg_color: Some(Color::rgb(24, 72, 168)),
            fg_color: Some(Color::WHITE),
            radius: 8.0,
            layout: LayoutStyle {
                width: Some(120.0),
                height: Some(40.0),
                padding: Edges::xy(14.0, 12.0),
                ..LayoutStyle::default()
            },
            ..Node::default()
        })?;
        arena.append_child(root, btn)?;

        let viewport = Size::new(320.0, 200.0);
        arena.transition_phase(FramePhase::LayoutFlush)?;
        compute_layout(&mut arena, root, viewport)?;
        arena.transition_phase(FramePhase::PaintReadOnly)?;

        for dpr in [1.0_f32, 1.5, 2.0] {
            let mut session = HeadlessSession::new(viewport, dpr);
            let violations = check_invariants(&arena, session.viewport_rect());
            assert!(violations.is_empty());
            session.render_arena(&arena, root, Color::rgb(16, 17, 20));
            let png_bytes = session.encode_png()?;
            assert!(png_bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
        }

        arena.transition_phase(FramePhase::InputMutation)?;
        Ok(())
    }
}
