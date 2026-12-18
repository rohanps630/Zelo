//! Incremental `taffy` layout engine mirroring the arena node tree.

use rustc_hash::FxHashMap;
use taffy::LayoutInput;
use taffy::Style as TaffyStyle;
use taffy::TaffyTree;
use taffy::geometry::Size as TaffySize;
use taffy::{AvailableSpace, LayoutOutput, compute_leaf_layout};

use super::convert::{leaf_output, resolve_direction, root_style, to_taffy_style};
use crate::arena::{Arena, DirtyFlags, NodeId, PhaseError};
use crate::geometry::{Rect, Size};
use crate::text::{ApproxTextMeasure, TextMeasure};

/// Incremental `taffy` layout engine holding one stable handle per arena node.
///
/// Structural changes (mount, unmount, re-parent) rebuild the backend tree; pure
/// style changes only restyle dirty nodes, and a frame with no layout work
/// returns immediately without touching the backend at all.
#[derive(Debug)]
pub struct LayoutEngine {
    tree: TaffyTree<NodeId>,
    handles: FxHashMap<NodeId, taffy::NodeId>,
    root: Option<NodeId>,
    structure_epoch: Option<u64>,
    layout_epoch: Option<u64>,
    viewport: Size,
    measured: FxHashMap<NodeId, Size>,
    /// Device-pixel ratio the measure function shapes at; a change must
    /// re-measure even when epochs and viewport are unchanged (T5d).
    measure_scale: f32,
    computed_scale: Option<f32>,
    /// First backend (taffy) error of the last pass, if any (T25a).
    first_error: Option<String>,
    /// Errors recorded so far, so a pass can tell whether it failed
    /// (P1-11): the cache state is published only after a clean pass.
    error_count: u64,
    inject_failure: bool,
    /// Test seam (P1-11): record a backend error right after the
    /// backend computation, as a taffy compute failure would.
    inject_backend_failure: bool,
    /// Test seam (P1-11): record a backend error during write-back,
    /// after the geometry was computed.
    inject_writeback_failure: bool,
    /// Full layout passes run (diagnostics/tests; B8 anchor counting).
    passes: u64,
}

impl Default for LayoutEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl LayoutEngine {
    #[must_use]
    pub fn new() -> Self {
        let mut tree = TaffyTree::new();
        tree.disable_rounding();
        Self {
            tree,
            handles: FxHashMap::default(),
            root: None,
            structure_epoch: None,
            layout_epoch: None,
            viewport: Size::ZERO,
            measured: FxHashMap::default(),
            measure_scale: 1.0,
            computed_scale: None,
            first_error: None,
            error_count: 0,
            inject_failure: false,
            inject_backend_failure: false,
            inject_writeback_failure: false,
            passes: 0,
        }
    }

    /// Sets the device-pixel ratio the measure function shapes at. A
    /// changed scale invalidates the early return, so text re-measures.
    pub fn set_measure_scale(&mut self, scale: f32) {
        if scale.is_finite() && scale > 0.0 {
            self.measure_scale = scale;
        }
    }

    /// Invalidates every cached text measurement and the mirrored
    /// backend tree (P1-05): a font registration changes how text
    /// shapes, so the next compute pass rebuilds and re-measures the
    /// whole tree even when the tree, viewport and epochs are
    /// unchanged. An unchanged tree alone never triggered a re-layout.
    pub fn invalidate_text_layout(&mut self) {
        self.measured.clear();
        // Dropping the cache identity forces the rebuild branch: every
        // leaf carries a measure context, so text re-measures.
        self.root = None;
        self.structure_epoch = None;
    }

    /// Takes the first backend error recorded by the last compute pass.
    pub fn take_layout_error(&mut self) -> Option<String> {
        self.first_error.take()
    }

    fn record_error(&mut self, error: String) {
        self.error_count = self.error_count.saturating_add(1);
        if self.first_error.is_none() {
            self.first_error = Some(error);
        }
    }

    /// Drops every cached layout identity after a failed pass (F03), so the
    /// next compute rebuilds the backend tree from the arena instead of
    /// trusting geometry that a failed write-back may have mutated.
    fn invalidate_after_failure(&mut self) {
        self.root = None;
        self.structure_epoch = None;
        self.layout_epoch = None;
        self.computed_scale = None;
    }

    /// Test seam (hidden, P1-11): records a backend error right after
    /// the backend computation begins, so the "publish only after a
    /// clean pass" policy is testable without a real taffy failure.
    #[doc(hidden)]
    pub fn inject_backend_failure_for_test(&mut self, on: bool) {
        self.inject_backend_failure = on;
    }

    /// Test seam (hidden, P1-11): records a backend error during the
    /// write-back that follows a successful computation.
    #[doc(hidden)]
    pub fn inject_writeback_failure_for_test(&mut self, on: bool) {
        self.inject_writeback_failure = on;
    }

    /// Test seam (hidden): makes every compute pass fail without touching
    /// epochs, so callers must not record the layout as done (T25a).
    #[doc(hidden)]
    pub fn inject_layout_failure_for_test(&mut self, on: bool) {
        self.inject_failure = on;
    }

    /// Number of backend nodes currently mirrored from the arena.
    #[must_use]
    pub fn backend_node_count(&self) -> usize {
        self.tree.total_node_count()
    }

    /// Full layout passes run so far (diagnostics; anchor tests count these).
    #[must_use]
    pub fn pass_count(&self) -> u64 {
        self.passes
    }

    /// Lays out `root` using deterministic approximation metrics.
    pub fn compute(
        &mut self,
        arena: &mut Arena,
        root: NodeId,
        viewport: Size,
    ) -> Result<(), PhaseError> {
        self.compute_with_measure(arena, root, viewport, &mut ApproxTextMeasure)
    }

    /// Lays out `root`, measuring text leaves through `measure`.
    pub fn compute_with_measure(
        &mut self,
        arena: &mut Arena,
        root: NodeId,
        viewport: Size,
        measure: &mut dyn TextMeasure,
    ) -> Result<(), PhaseError> {
        self.passes = self.passes.saturating_add(1);
        // A NaN or infinite viewport must never poison the layout: clamp it to a
        // finite, non-negative size so bounds stay real and dirty rects stay sane.
        let viewport = Size::new(
            finite_length(viewport.width),
            finite_length(viewport.height),
        );
        let structure_epoch = arena.structure_epoch();
        let layout_epoch = arena.layout_epoch();
        let structure_changed =
            self.root != Some(root) || self.structure_epoch != Some(structure_epoch);
        let viewport_changed = self.viewport != viewport;
        if !structure_changed
            && !viewport_changed
            && self.layout_epoch == Some(layout_epoch)
            && self.computed_scale == Some(self.measure_scale)
        {
            return Ok(());
        }
        if self.inject_failure {
            self.record_error("injected layout failure".to_owned());
            self.invalidate_after_failure();
            return Ok(());
        }
        let errors_before = self.error_count;

        // Deep trees: taffy's recursive compute would overflow small
        // debug stacks, so the whole pass runs on a large-stack worker
        // over an owned snapshot (see `layout/deep.rs`, T10c).
        #[cfg(not(target_arch = "wasm32"))]
        if exceeds_depth(arena, root, 96) {
            return self.compute_deep(arena, root, viewport, measure, structure_epoch);
        }

        if structure_changed {
            self.rebuild(arena, root, viewport);
        } else {
            self.restyle_dirty(arena, root, viewport);
        }

        if let Some(&backend_root) = self.handles.get(&root) {
            if viewport_changed
                && let Some(node) = arena.get(root)
                && let Err(error) = self
                    .tree
                    .set_style(backend_root, root_style(node, viewport))
            {
                self.record_error(format!("taffy set_style: {error:?}"));
            }
            let available = TaffySize {
                width: AvailableSpace::Definite(viewport.width),
                height: AvailableSpace::Definite(viewport.height),
            };
            let mut measured = std::mem::take(&mut self.measured);
            let arena_ref: &Arena = arena;
            let measured_ref = &mut measured;
            let measure_fn = |input: LayoutInput,
                              _node: taffy::NodeId,
                              context: Option<&mut NodeId>,
                              style: &TaffyStyle|
             -> LayoutOutput {
                let Some(context) = context else {
                    return leaf_output(input, style);
                };
                let id = *context;
                let Some(node) = arena_ref.get(id) else {
                    return leaf_output(input, style);
                };
                let Some(text) = node.text.as_deref() else {
                    return leaf_output(input, style);
                };
                let available_width =
                    input
                        .known_dimensions
                        .width
                        .or(match input.available_space.width {
                            AvailableSpace::Definite(width) => Some(width),
                            AvailableSpace::MinContent | AvailableSpace::MaxContent => None,
                        });
                let max_width = if node.wrap || node.text_overflow.is_some() {
                    available_width
                } else {
                    None
                };
                let size = measure.measure_text_full(
                    text,
                    node.font_size,
                    max_width,
                    crate::text::MeasureSpec {
                        weight: node.font_weight,
                        family: node.font_family,
                        font_style: node.font_style,
                        tabular_nums: node.tabular_nums,
                        spans: &node.text_spans,
                        style: crate::text::TextStyle {
                            line_height: node.line_height,
                            letter_spacing: node.letter_spacing,
                            overflow: node.text_overflow,
                        },
                    },
                );
                measured_ref.insert(id, size);
                let content = TaffySize {
                    width: size.width.max(0.0),
                    height: size.height.max(0.0),
                };
                compute_leaf_layout(
                    input,
                    style,
                    |_calc, _basis| 0.0,
                    move |_known, _available| content,
                )
            };
            if let Err(error) =
                self.tree
                    .compute_layout_with_measure(backend_root, available, measure_fn)
            {
                self.record_error(format!("taffy compute_layout: {error:?}"));
            }
            self.measured = measured;
        }
        if self.inject_backend_failure {
            self.record_error("taffy compute_layout: injected backend error".to_owned());
        }

        if let Err(error) = self.write_back(arena, root) {
            self.invalidate_after_failure();
            return Err(error);
        }
        if self.inject_writeback_failure {
            self.record_error("taffy layout: injected write-back error".to_owned());
        }

        if self.error_count != errors_before {
            // A backend error was recorded this pass (P1-11, F03): every
            // cached identity is dropped so the next call rebuilds from
            // the arena instead of trusting a layout that failed.
            self.invalidate_after_failure();
            return Ok(());
        }
        self.root = Some(root);
        self.structure_epoch = Some(structure_epoch);
        self.layout_epoch = Some(arena.layout_epoch());
        self.viewport = viewport;
        self.computed_scale = Some(self.measure_scale);
        Ok(())
    }

    /// Deep-tree layout pass on a large-stack worker over an owned
    /// snapshot (T10c). Writes bounds back exactly like `write_back`;
    /// the mirrored backend tree is left untouched while deep (the
    /// arena is the source of truth, and a later shallow tree rebuilds
    /// the backend tree from structure change).
    #[cfg(not(target_arch = "wasm32"))]
    fn compute_deep(
        &mut self,
        arena: &mut Arena,
        root: NodeId,
        viewport: Size,
        measure: &mut dyn TextMeasure,
        structure_epoch: u64,
    ) -> Result<(), PhaseError> {
        match super::deep::run_deep_layout(arena, root, viewport, measure) {
            Ok(results) => {
                for (id, bounds, measured) in results {
                    let Some(node) = arena.get_mut(id)? else {
                        continue;
                    };
                    if node.bounds != bounds {
                        node.prev_bounds = node.bounds;
                        node.bounds = bounds;
                    }
                    if let Some(size) = measured {
                        node.text_size = size;
                    }
                }
                self.root = Some(root);
                self.structure_epoch = Some(structure_epoch);
                self.layout_epoch = Some(arena.layout_epoch());
                self.viewport = viewport;
                self.computed_scale = Some(self.measure_scale);
            }
            Err(error) => {
                self.record_error(error);
                self.invalidate_after_failure();
            }
        }
        Ok(())
    }

    /// Rebuilds the backend tree in post-order so children exist before parents.
    fn rebuild(&mut self, arena: &Arena, root: NodeId, viewport: Size) {
        self.tree.clear();
        self.handles.clear();
        self.measured.clear();

        let mut stack = vec![(root, false)];
        while let Some((id, expanded)) = stack.pop() {
            if self.handles.contains_key(&id) {
                continue;
            }
            let Some(node) = arena.get(id) else {
                continue;
            };
            if !expanded {
                stack.push((id, true));
                for &child in node.children.iter().rev() {
                    if !self.handles.contains_key(&child) {
                        stack.push((child, false));
                    }
                }
                continue;
            }
            let is_root = id == root;
            let style = if is_root {
                root_style(node, viewport)
            } else {
                to_taffy_style(&node.layout, node.visible, resolve_direction(arena, id))
            };
            let children: Vec<taffy::NodeId> = node
                .children
                .iter()
                .filter_map(|child| self.handles.get(child).copied())
                .collect();
            let created = if !children.is_empty() {
                self.tree.new_with_children(style, &children)
            } else {
                // Every leaf carries a measure context: the closure
                // returns zero size for text-less nodes, and a node that
                // later gains text is then measured on the incremental
                // path instead of keeping a stale context-less leaf (T5b).
                self.tree.new_leaf_with_context(style, id)
            };
            if let Ok(backend) = created {
                self.handles.insert(id, backend);
            }
        }
    }

    /// Restyles only nodes marked `LAYOUT` dirty, leaving clean subtrees untouched.
    fn restyle_dirty(&mut self, arena: &Arena, root: NodeId, viewport: Size) {
        for (id, node) in arena.iter() {
            if !node.dirty.contains(DirtyFlags::LAYOUT) {
                continue;
            }
            let Some(&backend) = self.handles.get(&id) else {
                continue;
            };
            let style = if id == root {
                root_style(node, viewport)
            } else {
                to_taffy_style(&node.layout, node.visible, resolve_direction(arena, id))
            };
            if let Err(error) = self.tree.set_style(backend, style) {
                self.record_error(format!("taffy set_style: {error:?}"));
            }
        }
    }

    /// Copies backend geometry back into the arena, tracking `prev_bounds` for dirty rects.
    fn write_back(&mut self, arena: &mut Arena, root: NodeId) -> Result<(), PhaseError> {
        let mut stack = vec![(root, 0.0_f32, 0.0_f32)];
        while let Some((id, parent_x, parent_y)) = stack.pop() {
            let Some(&backend) = self.handles.get(&id) else {
                continue;
            };
            let layout = match self.tree.layout(backend) {
                Ok(layout) => layout,
                Err(error) => {
                    self.record_error(format!("taffy layout: {error:?}"));
                    continue;
                }
            };
            let bounds = Rect::new(
                finite_coordinate(parent_x + layout.location.x),
                finite_coordinate(parent_y + layout.location.y),
                finite_length(layout.size.width),
                finite_length(layout.size.height),
            );
            let measured = self.measured.get(&id).copied();
            let Some(node) = arena.get_mut(id)? else {
                continue;
            };
            if node.bounds != bounds {
                node.prev_bounds = node.bounds;
                node.bounds = bounds;
            }
            if let Some(size) = measured {
                node.text_size = size;
            }
            // P2-06: traverse the children borrowed — cloning the
            // `SmallVec` allocated once per node per write-back pass.
            stack.extend(
                node.children
                    .iter()
                    .map(|&child| (child, bounds.x, bounds.y)),
            );
        }
        Ok(())
    }
}

/// Sanitizes a length to a finite, non-negative value (never `NaN` or infinite).
pub(super) fn finite_length(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// Sanitizes a coordinate to a finite value, keeping legitimate negative insets.
pub(super) fn finite_coordinate(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

/// True when the tree under `root` exceeds `limit` depth (iterative DFS
/// with early exit; used to keep taffy's recursive compute off small
/// stacks — T10c). Only the non-wasm deep-layout dispatch calls this.
#[cfg(not(target_arch = "wasm32"))]
fn exceeds_depth(arena: &Arena, root: NodeId, limit: usize) -> bool {
    let mut stack = vec![(root, 0usize)];
    while let Some((id, depth)) = stack.pop() {
        if depth > limit {
            return true;
        }
        if let Some(node) = arena.get(id) {
            for &child in &node.children {
                stack.push((child, depth + 1));
            }
        }
    }
    false
}
