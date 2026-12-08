//! Generational UI node arena, 3-bit dirty propagation, and strict phase-locked transitions.

use rustc_hash::FxHashSet;
use slotmap::{Key as _, SlotMap, new_key_type};
use smallvec::SmallVec;

use crate::action::ActionId;
use crate::geometry::{BoxShadow, Color, Point, Rect, Size};
use crate::image::{ImageFit, ImageId};
use crate::key::NodeKey;
use crate::layout::LayoutStyle;
use crate::text::{FontWeight, TextAlign};

pub use crate::geometry::IconKind;
pub use crate::semantic::{NumericValue, SemanticRole};

new_key_type! {
    /// Generational handle to a UI node in [`Arena`].
    pub struct NodeId;

    /// Generational handle to a shared application entity.
    pub struct EntityId;

    /// Generational handle to a scoped reactive subscription.
    pub struct SubscriptionId;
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
    /// Event dispatch and reactive state mutations queue dirty flags only.
    InputMutation,
    /// Deferred dirty queue flushes reactive bindings and incremental layout.
    LayoutFlush,
    /// Arena is read-only while emitting `PaintIR` and accessibility updates.
    PaintReadOnly,
}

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
    /// When `true`, the control refuses pointer, keyboard, and assistive input.
    pub disabled: bool,
    pub role: SemanticRole,
    /// Checked state of a checkbox, switch, radio option, or tab.
    pub checked: Option<bool>,
    /// Value and bounds of a range control such as a slider.
    pub numeric: Option<NumericValue>,
    /// Expanded state of a disclosure or menu trigger.
    pub expanded: Option<bool>,
    /// Declarative action dispatched to `App::on_action` when this node activates.
    pub action: Option<ActionId>,
    pub label: Option<String>,
    pub text: Option<String>,
    pub font_size: f32,
    /// Weight of [`Node::text`], resolved by the shaping engine at measure and paint.
    pub font_weight: FontWeight,
    /// Horizontal alignment of [`Node::text`] inside the content box.
    pub text_align: TextAlign,
    /// Centers [`Node::text`] vertically inside the content box.
    pub center_vertical: bool,
    /// Wraps [`Node::text`] at the content-box width instead of overflowing.
    pub wrap: bool,
    /// Measured text extent filled by layout and reused by paint for alignment.
    pub text_size: Size,
    /// Selected byte range of [`Node::text`], highlighted behind the glyphs.
    pub selection: Option<(usize, usize)>,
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
    pub subscriptions: SmallVec<[SubscriptionId; 2]>,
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
            disabled: false,
            role: SemanticRole::Container,
            checked: None,
            numeric: None,
            expanded: None,
            action: None,
            label: None,
            text: None,
            font_size: 14.0,
            font_weight: FontWeight::Regular,
            text_align: TextAlign::Start,
            center_vertical: false,
            wrap: true,
            text_size: Size::ZERO,
            selection: None,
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
            subscriptions: SmallVec::new(),
        }
    }
}

impl Node {
    /// Folds a rebuilt node into this live one, returning the dirt to schedule.
    ///
    /// `bounds`, `prev_bounds`, the key, the children, and the scoped
    /// subscriptions are preserved, so only properties that actually changed are
    /// dirtied: a hover restyle marks `PAINT` alone and never reflows the frame,
    /// while a layout, text, or visibility change marks `LAYOUT | PAINT`.
    pub fn reuse(&mut self, next: Self) -> DirtyFlags {
        let layout_changed = self.layout_differs(&next);
        let paint_changed = self.paint_differs(&next);
        // Offset/opacity move pixels without touching geometry, so they dirty
        // `TRANSFORM` alone — never layout, never a full paint.
        let transform_changed =
            self.offset != next.offset || self.opacity != next.opacity.clamp(0.0, 1.0);
        // The live node keeps its place in the tree: `reconcile_children`
        // re-parents and reorders it, never the plan, which has no parent yet.
        let parent = self.parent;
        let (bounds, prev_bounds, prev_offset) = (self.bounds, self.prev_bounds, self.prev_offset);
        let text_size = self.text_size;
        let key = self.key;
        let focused = self.focused;
        // Pending dirt from this frame is kept: `mark_dirty` adds the new flags.
        let dirty = self.dirty;
        let children = std::mem::take(&mut self.children);
        let subscriptions = std::mem::take(&mut self.subscriptions);
        *self = next;
        self.parent = parent;
        (self.bounds, self.prev_bounds, self.prev_offset) = (bounds, prev_bounds, prev_offset);
        self.opacity = self.opacity.clamp(0.0, 1.0);
        self.text_size = text_size;
        self.key = key;
        // A control that just became disabled drops focus instead of keeping it.
        self.focused = focused && !self.disabled;
        self.dirty = dirty;
        self.children = children;
        self.subscriptions = subscriptions;
        let mut flags = DirtyFlags::NONE;
        if layout_changed {
            flags.insert(DirtyFlags::LAYOUT);
        }
        if paint_changed || layout_changed {
            flags.insert(DirtyFlags::PAINT);
        }
        if transform_changed {
            flags.insert(DirtyFlags::TRANSFORM);
        }
        flags
    }

    /// True when the rebuild would change geometry, text shaping, or visibility.
    fn layout_differs(&self, next: &Self) -> bool {
        self.layout != next.layout
            || self.text != next.text
            || self.visible != next.visible
            || self.font_size != next.font_size
            || self.font_weight != next.font_weight
            || self.wrap != next.wrap
    }

    /// True when the rebuild would change what this node paints or announces.
    fn paint_differs(&self, next: &Self) -> bool {
        self.bg_color != next.bg_color
            || self.fg_color != next.fg_color
            || self.border_width != next.border_width
            || self.border_color != next.border_color
            || self.radius != next.radius
            || self.shadow != next.shadow
            || self.icon != next.icon
            || self.gradient != next.gradient
            || self.path != next.path
            || self.text_spans != next.text_spans
            || self.image != next.image
            || self.image_fit != next.image_fit
            || self.selection != next.selection
            || self.label != next.label
            || self.role != next.role
            || self.focusable != next.focusable
            || self.disabled != next.disabled
            || self.checked != next.checked
            || self.numeric != next.numeric
            || self.expanded != next.expanded
            || self.pointer_events != next.pointer_events
            || self.text_align != next.text_align
            || self.center_vertical != next.center_vertical
    }
}

/// Error returned when violating phase-locked arena invariants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhaseError {
    MutationDuringPaint,
    InvalidPhaseTransition { from: FramePhase, to: FramePhase },
}

impl std::fmt::Display for PhaseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MutationDuringPaint => {
                f.write_str("cannot mutate UI arena during PaintReadOnly phase")
            }
            Self::InvalidPhaseTransition { from, to } => {
                write!(f, "invalid frame phase transition: {from:?} -> {to:?}")
            }
        }
    }
}

impl std::error::Error for PhaseError {}

/// Generational UI node arena with phase enforcement and scoped subscription cleanup.
#[derive(Debug)]
pub struct Arena {
    nodes: SlotMap<NodeId, Node>,
    active_subscriptions: FxHashSet<SubscriptionId>,
    dirty_queue: Vec<NodeId>,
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
            active_subscriptions: FxHashSet::default(),
            dirty_queue: Vec::new(),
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
    pub fn reorder_children(&mut self, parent: NodeId, order: &[NodeId]) -> Result<(), PhaseError> {
        if self.phase == FramePhase::PaintReadOnly {
            return Err(PhaseError::MutationDuringPaint);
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
        while let Some(node_id) = cursor {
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

    pub fn attach_subscription(
        &mut self,
        node_id: NodeId,
        sub_id: SubscriptionId,
    ) -> Result<(), PhaseError> {
        if self.phase == FramePhase::PaintReadOnly {
            return Err(PhaseError::MutationDuringPaint);
        }
        if let Some(node) = self.nodes.get_mut(node_id) {
            node.subscriptions.push(sub_id);
            self.active_subscriptions.insert(sub_id);
        }
        Ok(())
    }

    /// Removes a subtree and automatically unsubscribes all scoped subscriptions in O(k).
    pub fn remove_subtree(&mut self, root: NodeId) -> Result<usize, PhaseError> {
        if self.phase == FramePhase::PaintReadOnly {
            return Err(PhaseError::MutationDuringPaint);
        }
        if let Some(parent_id) = self.nodes.get(root).and_then(|n| n.parent)
            && let Some(parent) = self.nodes.get_mut(parent_id)
        {
            parent.children.retain(|c| *c != root);
            // The removed subtree's pixels must be painted over, so the parent
            // repaints as well as re-flowing.
            parent.dirty.insert(DirtyFlags::LAYOUT);
            parent.dirty.insert(DirtyFlags::PAINT);
        }

        let mut stack = vec![root];
        let mut removed = 0usize;
        while let Some(id) = stack.pop() {
            if let Some(node) = self.nodes.remove(id) {
                removed += 1;
                for sub in node.subscriptions {
                    self.active_subscriptions.remove(&sub);
                }
                stack.extend(node.children);
            }
        }
        self.structure_epoch = self.structure_epoch.wrapping_add(1);
        self.layout_epoch = self.layout_epoch.wrapping_add(1);
        Ok(removed)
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

    pub fn drain_dirty(&mut self) -> Vec<NodeId> {
        std::mem::take(&mut self.dirty_queue)
    }

    pub fn clear_all_dirty(&mut self) -> Result<(), PhaseError> {
        if self.phase == FramePhase::PaintReadOnly {
            return Err(PhaseError::MutationDuringPaint);
        }
        for (_, node) in self.nodes.iter_mut() {
            node.dirty.clear();
        }
        self.dirty_queue.clear();
        Ok(())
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

    #[must_use]
    pub fn active_subscription_count(&self) -> usize {
        self.active_subscriptions.len()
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
