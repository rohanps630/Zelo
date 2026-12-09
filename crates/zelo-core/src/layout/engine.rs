//! Incremental `taffy` layout engine mirroring the arena node tree.

use rustc_hash::FxHashMap;
use taffy::LayoutInput;
use taffy::Style as TaffyStyle;
use taffy::TaffyTree;
use taffy::geometry::Size as TaffySize;
use taffy::{AvailableSpace, LayoutOutput, compute_leaf_layout};

use super::convert::{leaf_output, root_style, to_taffy_style};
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
        }
    }

    /// Number of backend nodes currently mirrored from the arena.
    #[must_use]
    pub fn backend_node_count(&self) -> usize {
        self.tree.total_node_count()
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
        if !structure_changed && !viewport_changed && self.layout_epoch == Some(layout_epoch) {
            return Ok(());
        }

        if structure_changed {
            self.rebuild(arena, root, viewport);
        } else {
            self.restyle_dirty(arena, root, viewport);
        }

        if let Some(&backend_root) = self.handles.get(&root) {
            if viewport_changed && let Some(node) = arena.get(root) {
                let _ = self
                    .tree
                    .set_style(backend_root, root_style(node, viewport));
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
                let max_width = if node.wrap { available_width } else { None };
                let size = measure.measure_text_family(
                    text,
                    node.font_size,
                    node.font_weight,
                    node.font_family,
                    max_width,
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
            let _ = self
                .tree
                .compute_layout_with_measure(backend_root, available, measure_fn);
            self.measured = measured;
        }

        self.write_back(arena, root)?;

        self.root = Some(root);
        self.structure_epoch = Some(structure_epoch);
        self.layout_epoch = Some(arena.layout_epoch());
        self.viewport = viewport;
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
                to_taffy_style(&node.layout, node.visible)
            };
            let children: Vec<taffy::NodeId> = node
                .children
                .iter()
                .filter_map(|child| self.handles.get(child).copied())
                .collect();
            let created = if !children.is_empty() {
                self.tree.new_with_children(style, &children)
            } else if node.text.is_some() {
                self.tree.new_leaf_with_context(style, id)
            } else {
                self.tree.new_leaf(style)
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
                to_taffy_style(&node.layout, node.visible)
            };
            let _ = self.tree.set_style(backend, style);
        }
    }

    /// Copies backend geometry back into the arena, tracking `prev_bounds` for dirty rects.
    fn write_back(&self, arena: &mut Arena, root: NodeId) -> Result<(), PhaseError> {
        let mut stack = vec![(root, 0.0_f32, 0.0_f32)];
        while let Some((id, parent_x, parent_y)) = stack.pop() {
            let Some(&backend) = self.handles.get(&id) else {
                continue;
            };
            let Ok(layout) = self.tree.layout(backend) else {
                continue;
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
            let children = node.children.clone();
            for &child in &children {
                stack.push((child, bounds.x, bounds.y));
            }
        }
        Ok(())
    }
}

/// Sanitizes a length to a finite, non-negative value (never `NaN` or infinite).
fn finite_length(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// Sanitizes a coordinate to a finite value, keeping legitimate negative insets.
fn finite_coordinate(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}
