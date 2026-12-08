//! Deferred, phase-safe reactive `Entity<T>` store and scoped subscriptions.
//!
//! Mutations never trigger synchronous observer callbacks; instead they push
//! invalidated `EntityId`s into a deferred flush queue, preventing re-entrant
//! borrow panics and coalescing rapid bursts (e.g. token streaming) into 1 frame.

use std::any::Any;
use std::marker::PhantomData;

use rustc_hash::{FxHashMap, FxHashSet};
use slotmap::SlotMap;

use crate::arena::{Arena, DirtyFlags, EntityId, NodeId, PhaseError, SubscriptionId};

/// Typed handle to an entity stored in [`EntityStore`].
#[derive(Debug)]
pub struct Entity<T: 'static> {
    id: EntityId,
    _marker: PhantomData<fn() -> T>,
}

impl<T: 'static> Clone for Entity<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for Entity<T> {}

impl<T: 'static> PartialEq for Entity<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<T: 'static> Eq for Entity<T> {}

impl<T: 'static> Entity<T> {
    #[must_use]
    pub const fn id(self) -> EntityId {
        self.id
    }
}

#[derive(Debug, Clone, Copy)]
struct ObserverLink {
    node: NodeId,
    flags: DirtyFlags,
}

/// Central store owning shared app state entities and deferred reactive invalidations.
#[derive(Debug, Default)]
pub struct EntityStore {
    entities: SlotMap<EntityId, Box<dyn Any>>,
    subscriptions: SlotMap<SubscriptionId, (EntityId, ObserverLink)>,
    entity_observers: FxHashMap<EntityId, Vec<SubscriptionId>>,
    pending_notifies: FxHashSet<EntityId>,
}

impl EntityStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts a new typed entity and returns its copyable handle.
    pub fn insert<T: 'static>(&mut self, value: T) -> Entity<T> {
        let id = self.entities.insert(Box::new(value));
        Entity {
            id,
            _marker: PhantomData,
        }
    }

    #[must_use]
    pub fn read<T: 'static>(&self, handle: Entity<T>) -> Option<&T> {
        self.entities
            .get(handle.id)
            .and_then(|boxed| boxed.downcast_ref::<T>())
    }

    /// Mutates an entity and queues a deferred notification (coalesced until `flush`).
    pub fn update<T: 'static, R>(
        &mut self,
        handle: Entity<T>,
        f: impl FnOnce(&mut T) -> R,
    ) -> Option<R> {
        let value = self
            .entities
            .get_mut(handle.id)
            .and_then(|boxed| boxed.downcast_mut::<T>())?;
        let result = f(value);
        self.pending_notifies.insert(handle.id);
        Some(result)
    }

    /// Subscribes `node` to entity changes, automatically scoped to `node`'s lifetime in `arena`.
    pub fn subscribe<T: 'static>(
        &mut self,
        arena: &mut Arena,
        node: NodeId,
        handle: Entity<T>,
        flags: DirtyFlags,
    ) -> Result<SubscriptionId, PhaseError> {
        let sub_id = self
            .subscriptions
            .insert((handle.id, ObserverLink { node, flags }));
        self.entity_observers
            .entry(handle.id)
            .or_default()
            .push(sub_id);
        arena.attach_subscription(node, sub_id)?;
        Ok(sub_id)
    }

    /// Flushes all pending entity notifications into `arena`, pruning any unmounted nodes.
    pub fn flush(&mut self, arena: &mut Arena) -> Result<usize, PhaseError> {
        let notified: Vec<EntityId> = self.pending_notifies.drain().collect();
        let mut dirtied_nodes = 0usize;

        for entity_id in notified {
            if let Some(sub_ids) = self.entity_observers.get_mut(&entity_id) {
                let mut i = 0;
                while i < sub_ids.len() {
                    let sub_id = sub_ids[i];
                    let maybe_link = self.subscriptions.get(sub_id).map(|(_, link)| *link);
                    if let Some(link) = maybe_link {
                        if arena.get(link.node).is_some() {
                            arena.mark_dirty(link.node, link.flags)?;
                            dirtied_nodes += 1;
                            i += 1;
                        } else {
                            // Node was unmounted; prune dead subscription in O(1) swap_remove.
                            let _ = self.subscriptions.remove(sub_id);
                            let _ = sub_ids.swap_remove(i);
                        }
                    } else {
                        let _ = sub_ids.swap_remove(i);
                    }
                }
            }
        }
        Ok(dirtied_nodes)
    }

    #[must_use]
    pub fn live_subscription_count(&self) -> usize {
        self.subscriptions.len()
    }
}
