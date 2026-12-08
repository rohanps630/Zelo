//! Generational UI node arena, 3-bit dirty propagation, and strict phase-locked transitions.

use rustc_hash::FxHashSet;
use serde::{Deserialize, Serialize};
use slotmap::{Key as _, SlotMap, new_key_type};
use smallvec::SmallVec;

use crate::geometry::{BoxShadow, Color, Rect, Size};
use crate::layout::LayoutStyle;
use crate::text::{FontWeight, TextAlign};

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

/// Three-bit dirty mask separating cheap motion updates from paint and layout work.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct DirtyFlags(u8);

impl DirtyFlags {
    pub const NONE: Self = Self(0);
    pub const TRANSFORM: Self = Self(1 << 0);
    pub const PAINT: Self = Self(1 << 1);
    pub const LAYOUT: Self = Self(1 << 2);
    pub const ALL: Self = Self(0b111);

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    pub fn clear(&mut self) {
        self.0 = 0;
    }
}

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

/// Semantic role shared by hit-testing, AccessKit, and the headless agent harness.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SemanticRole {
    #[default]
    Container,
    Text,
    Button,
    TextInput,
    ScrollView,
    Dialog,
}

/// Built-in font-independent vector icon shapes rasterized cleanly at any DPR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum IconKind {
    Check,
    ChevronDown,
    Close,
}

/// Retained node stored inside [`Arena`].
#[derive(Debug, Clone)]
pub struct Node {
    pub parent: Option<NodeId>,
    pub children: SmallVec<[NodeId; 4]>,
    pub dirty: DirtyFlags,
    pub layout: LayoutStyle,
    pub bounds: Rect,
    pub prev_bounds: Rect,
    pub visible: bool,
    /// When `false`, hit-testing passes through this node's own box (children still test).
    pub pointer_events: bool,
    pub focusable: bool,
    pub focused: bool,
    pub role: SemanticRole,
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
            children: SmallVec::new(),
            dirty: DirtyFlags::ALL,
            layout: LayoutStyle::default(),
            bounds: Rect::ZERO,
            prev_bounds: Rect::ZERO,
            visible: true,
            pointer_events: true,
            focusable: false,
            focused: false,
            role: SemanticRole::Container,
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
            parent.dirty.insert(DirtyFlags::LAYOUT);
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
