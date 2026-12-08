//! Generational UI node arena, 3-bit dirty propagation, and strict phase-locked transitions.

use rustc_hash::FxHashSet;
use serde::{Deserialize, Serialize};
use slotmap::{SlotMap, new_key_type};
use smallvec::SmallVec;

use crate::geometry::{Color, Rect};
use crate::layout::LayoutStyle;

new_key_type! {
    /// Generational handle to a UI node in [`Arena`].
    pub struct NodeId;

    /// Generational handle to a shared application entity.
    pub struct EntityId;

    /// Generational handle to a scoped reactive subscription.
    pub struct SubscriptionId;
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
    pub focusable: bool,
    pub focused: bool,
    pub role: SemanticRole,
    pub label: Option<String>,
    pub text: Option<String>,
    pub bg_color: Option<Color>,
    pub fg_color: Option<Color>,
    pub border_width: f32,
    pub border_color: Color,
    pub radius: f32,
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
            focusable: false,
            focused: false,
            role: SemanticRole::Container,
            label: None,
            text: None,
            bg_color: None,
            fg_color: None,
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            radius: 0.0,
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
        }
    }

    #[must_use]
    pub fn phase(&self) -> FramePhase {
        self.phase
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
        Ok(())
    }

    pub fn mark_dirty(&mut self, id: NodeId, flags: DirtyFlags) -> Result<(), PhaseError> {
        if self.phase == FramePhase::PaintReadOnly {
            return Err(PhaseError::MutationDuringPaint);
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
        if let Some(parent_id) = self.nodes.get(root).and_then(|n| n.parent) {
            if let Some(parent) = self.nodes.get_mut(parent_id) {
                parent.children.retain(|c| *c != root);
                parent.dirty.insert(DirtyFlags::LAYOUT);
            }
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
}
