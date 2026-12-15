//! Generational UI node arena, 3-bit dirty propagation, and strict phase-locked transitions.

use slotmap::{Key as _, SlotMap, new_key_type};
use smallvec::SmallVec;

use crate::action::ActionId;
use crate::geometry::{BoxShadow, Color, Point, Rect, Size};
use crate::image::{ImageFit, ImageId};
use crate::key::NodeKey;
use crate::layout::LayoutStyle;
use crate::text::{FontFamily, FontStyle, FontWeight, TextAlign};

pub use crate::geometry::IconKind;
pub use crate::semantic::{InteractionStyles, Live, NumericValue, SemanticRole};

mod detached;
mod phase_error;
mod remove;
mod reuse;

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
    /// Overflow behaviour for unwrapped text wider than the box (T33c).
    pub text_overflow: Option<crate::text::TextOverflow>,
    /// Measured text extent filled by layout and reused by paint for alignment.
    pub text_size: Size,
    /// Selected byte range of [`Node::text`], highlighted behind the glyphs.
    pub selection: Option<(usize, usize)>,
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
}

/// An anchored overlay's runtime declaration: place this node beside the
/// node carrying `key`, on `side` (resolved after layout, ADR 0010).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anchored {
    /// Full scoped key of the anchor node (`NodeKey::path(..)` at the call site).
    pub key: crate::NodeKey,
    /// Which side of the anchor the overlay sits on.
    pub side: crate::OverlaySide,
}

/// Rarely-set per-node extras, boxed behind `Node::extras` so the common
/// node stays small (Task 11 size gate). All three are replaced on every
/// rebuild by `Node::reuse` and earn no dirty flags of their own.
#[derive(Debug, Clone, Default)]
pub struct NodeExtras {
    /// Typed message delivered to `App::on_message` when this node activates
    /// (`El::on_press`).
    pub message: Option<crate::ElMessage>,
    /// Text-edit instance painted by this node (`TextEdit::id`).
    pub field_id: Option<crate::FieldId>,
    /// Anchored-overlay declaration resolved after layout (ADR 0010).
    pub anchor: Option<Anchored>,
    /// Construction site (`file:line:col`) of the planning element (D10),
    /// debug builds only.
    #[cfg(debug_assertions)]
    pub source_location: Option<&'static std::panic::Location<'static>>,
}

impl Default for Node {
    fn default() -> Self {
        Self {
            parent: None,
            key: None,
            children: SmallVec::new(),
            dirty: DirtyFlags::ALL,
            layout: LayoutStyle::default(),
            bounds: Rect::ZERO,
            prev_bounds: Rect::ZERO,
            offset: Point::ZERO,
            prev_offset: Point::ZERO,
            opacity: 1.0,
            visible: true,
            pointer_events: true,
            focusable: false,
            focused: false,
            paint_focus_ring: false,
            disabled: false,
            role: SemanticRole::Container,
            checked: None,
            numeric: None,
            expanded: None,
            level: None,
            invalid: false,
            required: false,
            description: None,
            live: None,
            interaction_styles: None,
            action: None,
            extras: None,
            label: None,
            text: None,
            font_size: 14.0,
            font_weight: FontWeight::Regular,
            font_family: FontFamily::Sans,
            font_style: FontStyle::Normal,
            text_align: TextAlign::Start,
            center_vertical: false,
            wrap: true,
            line_height: None,
            letter_spacing: None,
            text_overflow: None,
            text_size: Size::ZERO,
            selection: None,
            selection_color: None,
            caret_color: None,
            icon: None,
            gradient: None,
            path: None,
            text_spans: SmallVec::new(),
            image: None,
            image_fit: ImageFit::Contain,
            bg_color: None,
            fg_color: None,
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            radius: 0.0,
            shadow: None,
        }
    }
}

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
    detached_dirty: Vec<Rect>,
    phase: FramePhase,
    structure_epoch: u64,
    layout_epoch: u64,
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
            detached_dirty: Vec::new(),
            phase: FramePhase::InputMutation,
            structure_epoch: 0,
            layout_epoch: 0,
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
        let id = self.nodes.insert(node);
        self.dirty_queue.push(id);
        self.structure_epoch = self.structure_epoch.wrapping_add(1);
        Ok(id)
    }

    pub fn append_child(&mut self, parent: NodeId, child: NodeId) -> Result<(), PhaseError> {
        if self.phase == FramePhase::PaintReadOnly {
            return Err(PhaseError::MutationDuringPaint);
        }
        // Reject cycles and over-deep trees: attaching a node under itself
        // or under one of its own descendants would hang every ancestor
        // walk, and depth beyond the cap would overflow the stack in the
        // recursive walks (emit, hit-test, reconcile). No-op like missing
        // nodes (bounded walk, so a pre-existing cycle cannot hang this too).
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
        if let Some(child_node) = self.nodes.get_mut(child) {
            child_node.parent = Some(parent);
        }
        if let Some(parent_node) = self.nodes.get_mut(parent) {
            parent_node.children.push(child);
            parent_node.dirty.insert(DirtyFlags::LAYOUT);
            self.dirty_queue.push(parent);
        }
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
                node.dirty.insert(current_flags);
                self.dirty_queue.push(node_id);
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
        for (_, node) in self.nodes.iter_mut() {
            node.prev_bounds = node.bounds;
            node.prev_offset = node.offset;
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
mod drain_dirty_tests {
    use super::*;

    #[test]
    fn drain_dirty_hands_over_the_queue_without_allocating_a_replacement() -> Result<(), PhaseError>
    {
        let mut arena = Arena::new();
        let root = arena.insert(Node::default())?;
        let child = arena.insert(Node::default())?;
        arena.append_child(root, child)?;
        arena.clear_all_dirty()?;
        assert!(arena.drain_dirty().is_empty(), "queue clean after commit");
        arena.mark_dirty(child, DirtyFlags::PAINT)?;
        let drained = arena.drain_dirty();
        assert!(!drained.is_empty(), "re-dirtied node is queued");
        assert!(drained.contains(&child));
        assert!(arena.drain_dirty().is_empty(), "second drain is empty");
        Ok(())
    }
}
