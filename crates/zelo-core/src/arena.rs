//! Generational UI node arena, 3-bit dirty propagation, and strict phase-locked transitions.

use slotmap::{Key as _, SlotMap, new_key_type};
use smallvec::SmallVec;

use crate::action::ActionId;
use crate::geometry::{BoxShadow, Color, Edges, Point, Rect, Size};
use crate::image::{ImageFit, ImageId};
use crate::key::NodeKey;
use crate::layout::LayoutStyle;
use crate::text::{FontFamily, FontStyle, FontWeight, TextAlign};

pub use crate::geometry::IconKind;
pub use crate::semantic::{InteractionStyles, Live, NumericValue, SemanticRole};

mod detached;
mod dirty;
mod extras;
mod phase_error;
mod remove;
mod reuse;

pub use extras::{Anchored, NodeExtras};

new_key_type! {
    /// Generational handle to a UI node in [`Arena`].
    pub struct NodeId;

}

impl NodeId {
    /// Stable `u64` identity shared with AccessKit and the headless harness.
    #[must_use]
    pub fn raw(self) -> u64 {
        self.data().as_ffi()
    }

    /// Rebuilds an identity from [`NodeId::raw`]; the caller validates it against the arena.
    #[must_use]
    pub fn from_raw(raw: u64) -> Self {
        Self::from(slotmap::KeyData::from_ffi(raw))
    }
}

pub use crate::dirty::DirtyFlags;

/// Strict three-phase frame model preventing re-entrant borrows and layout-during-paint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramePhase {
    /// Event dispatch queues dirty flags only.
    InputMutation,
    /// Deferred dirty queue flushes pending dirt for incremental layout.
    LayoutFlush,
    /// Arena is read-only while emitting `PaintIR` and accessibility updates.
    PaintReadOnly,
}

/// Maximum tree depth for direct-arena construction: the recursive
/// walks (paint emission, hit-testing, reconciliation) assume the same
/// bound the `El` builder enforces via `MAX_EL_DEPTH`, so a hand-built
/// arena cannot overflow the stack through `append_child`.
pub(crate) const MAX_ARENA_DEPTH: usize = 512;

/// Retained node stored inside [`Arena`].
#[derive(Debug, Clone)]
pub struct Node {
    pub parent: Option<NodeId>,
    /// Stable identity across rebuilds, assigned from `El::key(..)` or position.
    pub key: Option<NodeKey>,
    pub children: SmallVec<[NodeId; 4]>,
    pub dirty: DirtyFlags,
    pub layout: LayoutStyle,
    pub bounds: Rect,
    pub prev_bounds: Rect,
    /// Paint-only translation applied on top of `bounds` (zero layout cost).
    pub offset: Point,
    /// `offset` as of the last painted frame, for dirty-region coverage.
    pub prev_offset: Point,
    /// Paint-only opacity multiplier in `0.0..=1.0` (zero layout cost).
    pub opacity: f32,
    pub visible: bool,
    /// When `false`, hit-testing passes through this node's own box (children still test).
    pub pointer_events: bool,
    pub focusable: bool,
    pub focused: bool,
    /// Paint the outer focus ring at emission even when this node is not
    /// the arena's focused node — the styled-widget specimen path, where
    /// an `InteractionState::focus()` snapshot is baked into the plan
    /// (several focused specimens can coexist on one page, and only one
    /// node can hold arena focus). Live focus never needs this flag.
    pub paint_focus_ring: bool,
    /// When `true`, the control refuses pointer, keyboard, and assistive input.
    pub disabled: bool,
    pub role: SemanticRole,
    /// Checked state of a checkbox, switch, radio option, or tab.
    pub checked: Option<bool>,
    /// Value and bounds of a range control such as a slider.
    pub numeric: Option<NumericValue>,
    /// Expanded state of a disclosure or menu trigger.
    pub expanded: Option<bool>,
    /// Hierarchical level within a structure (tree rows announce their
    /// zero-based depth, T28e); `None` = not in a leveled structure.
    pub level: Option<u32>,
    /// Form invalid state (WCAG 3.3.1): the control's value fails validation.
    pub invalid: bool,
    /// The field must be filled before submit.
    pub required: bool,
    /// Accessible description linked to the control (e.g. its error text).
    pub description: Option<String>,
    /// Live-region politeness for status content (`None` = not a live region).
    pub live: Option<Live>,
    /// Declarative hover/active/focus paint overrides, resolved at emission
    /// (boxed so plain nodes pay only a pointer).
    pub interaction_styles: Option<Box<InteractionStyles>>,
    /// Declarative action dispatched to `App::on_action` when this node activates.
    pub action: Option<ActionId>,
    /// Rarely-set extras (element message, field instance, source location),
    /// boxed so plain nodes stay lean; `None` until a builder stamps one.
    /// Replaced on every rebuild, never part of change detection, and never
    /// serialized into semantic JSON. Read via `message()` / `field_id()` /
    /// `source()`.
    pub extras: Option<Box<NodeExtras>>,
    pub label: Option<String>,
    pub text: Option<String>,
    pub font_size: f32,
    /// Weight of [`Node::text`], resolved by the shaping engine at measure and paint.
    pub font_weight: FontWeight,
    pub font_family: FontFamily,
    /// Font style of [`Node::text`] (T33d); measured and painted alike.
    pub font_style: FontStyle,
    /// Horizontal alignment of [`Node::text`] inside the content box.
    pub text_align: TextAlign,
    /// Centers [`Node::text`] vertically inside the content box.
    pub center_vertical: bool,
    /// Wraps [`Node::text`] at the content-box width instead of overflowing.
    pub wrap: bool,
    /// Line-height multiple for [`Node::text`]; `None` = engine default (T33a).
    pub line_height: Option<f32>,
    /// Extra letter-spacing in logical pixels; `None` = engine default (T33b).
    pub letter_spacing: Option<f32>,
    /// Enables OpenType tabular figures (`tnum`) so numeric columns align.
    pub tabular_nums: bool,
    /// Overflow behaviour for unwrapped text wider than the box (T33c).
    pub text_overflow: Option<crate::text::TextOverflow>,
    /// Measured text extent filled by layout and reused by paint for alignment.
    pub text_size: Size,
    /// Selected byte range of [`Node::text`], highlighted behind the glyphs.
    pub selection: Option<(usize, usize)>,
    /// Direction of [`Node::selection`] (P2-10): `true` when the active
    /// caret is the range's *start* (a backward selection). The paint
    /// range stays normalized; accessibility and IME anchoring read the
    /// active end from this.
    pub selection_backward: bool,
    /// Selection highlight override; `None` = backend default (T34b).
    pub selection_color: Option<Color>,
    /// Caret colour override; `None` = backend default (T34b).
    pub caret_color: Option<Color>,
    pub icon: Option<IconKind>,
    pub gradient: Option<crate::geometry::LinearGradient>,
    pub path: Option<crate::path::PathId>,
    pub text_spans: SmallVec<[crate::text::TextSpan; 4]>,
    /// Optional RGBA8 texture handle painted inside this node's bounds.
    pub image: Option<ImageId>,
    /// Fit mode for [`Node::image`].
    pub image_fit: ImageFit,
    pub bg_color: Option<Color>,
    pub fg_color: Option<Color>,
    pub border_width: f32,
    pub border_color: Color,
    pub radius: f32,
    /// Soft elevation painted behind the node's surface, if any.
    pub shadow: Option<BoxShadow>,
    /// Second shadow layer. With `inset == true` it paints inside the
    /// node's rounded clip (the top highlight); otherwise it is another
    /// outer layer under `shadow`.
    pub shadow_secondary: Option<BoxShadow>,
    /// Per-side border widths. When set, thin filled edge rects replace the
    /// uniform `border_width`/`border_color` stroke identically on every backend.
    pub border_sides: Option<Edges>,
    /// The outer shadow layers the last successful frame painted (P1-02),
    /// committed by `commit_paint`: a removed, shrunk, or re-offset
    /// shadow repaints its old pixels from these.
    pub prev_shadow: Option<BoxShadow>,
    /// Previously painted `shadow_secondary` (P1-02), committed alike.
    pub prev_shadow_secondary: Option<BoxShadow>,
}

mod node_default;

/// Error returned when violating phase-locked arena invariants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhaseError {
    MutationDuringPaint,
    InvalidPhaseTransition {
        from: FramePhase,
        to: FramePhase,
    },
    /// `append_child` refused: the attach would form a cycle or exceed
    /// the arena depth cap (reported, never a silent no-op — T10b).
    CycleOrDepthLimit,
}

/// Generational UI node arena with phase enforcement.
#[derive(Debug)]
pub struct Arena {
    nodes: SlotMap<NodeId, Node>,
    dirty_queue: Vec<NodeId>,
    /// IDs dirtied since the last clear, retained even when `drain_dirty`
    /// hands the runtime's work queue away.
    dirty_commit_queue: Vec<NodeId>,
    detached_dirty: Vec<Rect>,
    phase: FramePhase,
    structure_epoch: u64,
    layout_epoch: u64,
    /// Nodes carrying at least one dirty flag, maintained incrementally
    /// so an idle frame never scans the arena (P2-01).
    dirty_nodes: usize,
    /// Public `get_mut` exposes `Node::dirty` and geometry fields directly.
    /// Once borrowed, their changes cannot be observed, so the next commit
    /// must reconcile the arena once.
    unknown_dirty: bool,
}

impl Default for Arena {
    fn default() -> Self {
        Self::new()
    }
}

impl Arena {
    #[must_use]
    pub fn new() -> Self {
        Self {
            nodes: SlotMap::with_key(),
            dirty_queue: Vec::new(),
            dirty_commit_queue: Vec::new(),
            detached_dirty: Vec::new(),
            phase: FramePhase::InputMutation,
            structure_epoch: 0,
            layout_epoch: 0,
            dirty_nodes: 0,
            unknown_dirty: false,
        }
    }

    #[must_use]
    pub fn phase(&self) -> FramePhase {
        self.phase
    }

    /// Monotonic counter bumped by every structural change (mount, unmount, re-parent).
    #[must_use]
    pub fn structure_epoch(&self) -> u64 {
        self.structure_epoch
    }

    /// Monotonic counter bumped by every `LAYOUT` dirty mark.
    #[must_use]
    pub fn layout_epoch(&self) -> u64 {
        self.layout_epoch
    }

    pub fn transition_phase(&mut self, next: FramePhase) -> Result<(), PhaseError> {
        let valid = matches!(
            (self.phase, next),
            (FramePhase::InputMutation, FramePhase::LayoutFlush)
                | (FramePhase::LayoutFlush, FramePhase::PaintReadOnly)
                | (FramePhase::PaintReadOnly, FramePhase::InputMutation)
        );
        if !valid {
            return Err(PhaseError::InvalidPhaseTransition {
                from: self.phase,
                to: next,
            });
        }
        self.phase = next;
        Ok(())
    }

    pub fn insert(&mut self, node: Node) -> Result<NodeId, PhaseError> {
        if self.phase == FramePhase::PaintReadOnly {
            return Err(PhaseError::MutationDuringPaint);
        }
        let dirty = !node.dirty.is_empty();
        let id = self.nodes.insert(node);
        if dirty {
            self.dirty_nodes = self.dirty_nodes.saturating_add(1);
            self.dirty_commit_queue.push(id);
        }
        self.dirty_queue.push(id);
        self.structure_epoch = self.structure_epoch.wrapping_add(1);
        Ok(id)
    }

    pub fn append_child(&mut self, parent: NodeId, child: NodeId) -> Result<(), PhaseError> {
        if self.phase == FramePhase::PaintReadOnly {
            return Err(PhaseError::MutationDuringPaint);
        }
        // A stale generational id is a true no-op: never set `child.parent`
        // without a live parent listing it (that orphans or dual-lists it).
        if self.nodes.get(parent).is_none() || self.nodes.get(child).is_none() {
            return Ok(());
        }
        // Reject cycles (including self-parenting) and over-deep trees: the
        // bounded walk keeps ancestor walks finite and recursive walks safe.
        {
            let mut cursor = Some(parent);
            let mut steps = 0usize;
            while let Some(id) = cursor {
                steps += 1;
                if steps > MAX_ARENA_DEPTH || id == child {
                    return Err(PhaseError::CycleOrDepthLimit);
                }
                cursor = self.nodes.get(id).and_then(|node| node.parent);
            }
        }
        // Reparenting detaches from the old parent first; without this the
        // child is listed twice (double preorder visits, duplicate tab stops).
        let old_parent = self.nodes.get(child).and_then(|node| node.parent);
        if let Some(old) = old_parent
            && old != parent
        {
            if let Some(old_node) = self.nodes.get_mut(old) {
                old_node.children.retain(|id| *id != child);
            }
            let _ = self.mark_dirty_local(old, DirtyFlags::LAYOUT);
        }
        if let Some(child_node) = self.nodes.get_mut(child) {
            child_node.parent = Some(parent);
        }
        let dup = self
            .nodes
            .get(parent)
            .is_some_and(|node| node.children.contains(&child));
        if !dup && let Some(parent_node) = self.nodes.get_mut(parent) {
            parent_node.children.push(child);
        }
        let _ = self.mark_dirty_local(parent, DirtyFlags::LAYOUT);
        self.structure_epoch = self.structure_epoch.wrapping_add(1);
        self.layout_epoch = self.layout_epoch.wrapping_add(1);
        Ok(())
    }

    /// Replaces a parent's child order in one step (keyed reconciliation).
    ///
    /// Reordering marks `LAYOUT` only when the order really changed, so a
    /// rebuild that keeps every child in place costs no layout work.
    ///
    /// A cycle-forming order (the parent itself or one of its ancestors
    /// listed as a child) or an order with duplicates is reported as
    /// [`PhaseError::CycleOrDepthLimit`] and changes nothing: both would
    /// corrupt the parent pointers every ancestor walk relies on.
    pub fn reorder_children(&mut self, parent: NodeId, order: &[NodeId]) -> Result<(), PhaseError> {
        if self.phase == FramePhase::PaintReadOnly {
            return Err(PhaseError::MutationDuringPaint);
        }
        // Duplicate detection is O(n) for wide orders: a linear `contains`
        // scan made every stable-shape rebuild of a wide parent quadratic
        // (measured ~15 ms at 10,000 children before the equality check
        // below, Phase 6). Small orders keep the allocation-free scan.
        let mut seen_set: Option<std::collections::HashSet<NodeId>> = None;
        if order.len() <= 16 {
            let mut seen: SmallVec<[NodeId; 8]> = SmallVec::new();
            for &child in order {
                if seen.contains(&child) {
                    return Err(PhaseError::CycleOrDepthLimit);
                }
                seen.push(child);
            }
        } else {
            let mut seen = std::collections::HashSet::with_capacity(order.len());
            for &child in order {
                if !seen.insert(child) {
                    return Err(PhaseError::CycleOrDepthLimit);
                }
            }
            seen_set = Some(seen);
        }
        {
            let mut cursor = Some(parent);
            let mut steps = 0usize;
            while let Some(id) = cursor {
                steps += 1;
                let in_order = seen_set.as_ref().is_some_and(|set| set.contains(&id))
                    || seen_set.is_none() && order.contains(&id);
                if steps > self.nodes.len() + 1 || in_order {
                    return Err(PhaseError::CycleOrDepthLimit);
                }
                cursor = self.nodes.get(id).and_then(|node| node.parent);
            }
        }
        let Some(parent_node) = self.nodes.get_mut(parent) else {
            return Ok(());
        };
        if parent_node.children.as_slice() == order {
            return Ok(());
        }
        parent_node.children.clear();
        parent_node.children.extend(order.iter().copied());
        for &child in order {
            if let Some(child_node) = self.nodes.get_mut(child) {
                child_node.parent = Some(parent);
            }
        }
        self.structure_epoch = self.structure_epoch.wrapping_add(1);
        self.mark_dirty(parent, DirtyFlags::LAYOUT)
    }

    pub fn mark_dirty(&mut self, id: NodeId, flags: DirtyFlags) -> Result<(), PhaseError> {
        if self.phase == FramePhase::PaintReadOnly {
            return Err(PhaseError::MutationDuringPaint);
        }
        if flags.is_empty() {
            return Ok(());
        }
        if flags.contains(DirtyFlags::LAYOUT) {
            self.layout_epoch = self.layout_epoch.wrapping_add(1);
        }
        let mut cursor = Some(id);
        let mut current_flags = flags;
        // Bounded even against a pre-existing parent cycle (raw arena
        // surgery): steps past the node count mean we are looping.
        let mut steps = 0usize;
        while let Some(node_id) = cursor {
            steps += 1;
            if steps > self.nodes.len() + 1 {
                break;
            }
            if let Some(node) = self.nodes.get_mut(node_id) {
                let was_clean = node.dirty.is_empty();
                node.dirty.insert(current_flags);
                if was_clean {
                    self.dirty_nodes = self.dirty_nodes.saturating_add(1);
                    self.dirty_queue.push(node_id);
                    self.dirty_commit_queue.push(node_id);
                }
                // Only LAYOUT bubbles up to ancestors; PAINT/TRANSFORM stay local.
                if current_flags.contains(DirtyFlags::LAYOUT) {
                    cursor = node.parent;
                    current_flags = DirtyFlags::LAYOUT;
                } else {
                    break;
                }
            } else {
                break;
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn get(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id)
    }

    pub fn get_mut(&mut self, id: NodeId) -> Result<Option<&mut Node>, PhaseError> {
        if self.phase == FramePhase::PaintReadOnly {
            return Err(PhaseError::MutationDuringPaint);
        }
        if self.nodes.contains_key(id) {
            self.unknown_dirty = true;
        }
        Ok(self.nodes.get_mut(id))
    }

    /// Records the painted bounds as the new baseline for the next frame's dirty rects.
    ///
    /// Called after a frame is presented, so an untouched node contributes nothing
    /// to the next frame's dirty regions.
    pub fn commit_paint(&mut self) -> Result<(), PhaseError> {
        if self.phase == FramePhase::PaintReadOnly {
            return Err(PhaseError::MutationDuringPaint);
        }
        if self.unknown_dirty {
            self.dirty_nodes = 0;
            self.dirty_commit_queue.clear();
            for (id, node) in self.nodes.iter_mut() {
                if !node.dirty.is_empty() {
                    self.dirty_commit_queue.push(id);
                    self.dirty_nodes = self.dirty_nodes.saturating_add(1);
                }
                node.prev_bounds = node.bounds;
                node.prev_offset = node.offset;
                node.prev_shadow = node.shadow;
                node.prev_shadow_secondary = node.shadow_secondary;
            }
            self.unknown_dirty = false;
        } else {
            for id in self.dirty_commit_queue.iter().copied() {
                if let Some(node) = self.nodes.get_mut(id) {
                    node.prev_bounds = node.bounds;
                    node.prev_offset = node.offset;
                    node.prev_shadow = node.shadow;
                    node.prev_shadow_secondary = node.shadow_secondary;
                }
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (NodeId, &Node)> {
        self.nodes.iter()
    }

    /// Returns the arena's root node (the only node without a parent).
    #[must_use]
    pub fn root(&self) -> Option<NodeId> {
        self.nodes
            .iter()
            .find(|(_, node)| node.parent.is_none())
            .map(|(id, _)| id)
    }

    /// Returns the node holding keyboard focus, if any.
    #[must_use]
    pub fn focused(&self) -> Option<NodeId> {
        self.nodes
            .iter()
            .find(|(_, node)| node.focused)
            .map(|(id, _)| id)
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod dirty_tracking_tests;
