//! Paint-only, zero-rebuild color transitions for interaction state.
//!
//! The runtime owns one cache. Emission *samples* it (read-only over the
//! arena); the runtime *ticks* it during `InputMutation`, where marking a
//! node `PAINT` is legal. A settled cache is empty, so a quiescent app keeps
//! ticking nothing and consumes no idle CPU. Reduced motion samples the
//! target colour directly and never starts a transition.

use rustc_hash::FxHashMap;
use zelo_core::{Arena, Color, DirtyFlags, Easing, NodeId};

/// Duration of one interaction transition (90ms, ease-out).
pub const TRANSITION_SECS: f32 = 0.09;

/// Which paint channel a sampled colour drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Channel {
    /// The surface fill.
    Bg,
    /// The foreground text/glyph ink.
    Fg,
    /// The border stroke.
    Border,
}

#[derive(Debug, Clone, Copy)]
struct Active {
    from: Color,
    to: Color,
    elapsed: f32,
}

type Key = (NodeId, Channel);

/// Paint-only colour transition state owned by the runtime. An empty
/// cache means the app has returned to zero idle animation work.
#[derive(Debug, Default)]
pub struct TransitionCache {
    active: FxHashMap<Key, Active>,
    settled: FxHashMap<Key, Color>,
}

impl TransitionCache {
    /// Sampling key: `(node, channel)`.
    #[must_use]
    pub fn is_active(&self) -> bool {
        !self.active.is_empty()
    }

    /// Returns the colour to paint now for `channel`, retargeting a running
    /// transition when the resolved target changes. No arena mutation here.
    #[must_use]
    pub fn sample(&mut self, id: NodeId, channel: Channel, target: Color, reduced: bool) -> Color {
        let key = (id, channel);
        if reduced {
            let _ = self.active.remove(&key);
            self.settled.insert(key, target);
            return target;
        }
        if let Some(active) = self.active.get_mut(&key) {
            if active.to != target {
                // Retarget from the current interpolated colour; no jump.
                active.from = active.current();
                active.to = target;
                active.elapsed = 0.0;
            }
            return active.current();
        }
        // Unchanged targets are free: no entry, no ticks, no idle work.
        if self.settled.get(&key) == Some(&target) {
            return target;
        }
        let from = self.settled.get(&key).copied().unwrap_or(target);
        self.settled.insert(key, target);
        if from != target {
            self.active.insert(
                key,
                Active {
                    from,
                    to: target,
                    elapsed: 0.0,
                },
            );
            // First sample of a change still paints the old colour; the
            // runtime advances the transition before the next emission.
            from
        } else {
            target
        }
    }

    /// Advances every active transition by `dt`, marking its node `PAINT`
    /// while it runs. Returns true while any transition is still active.
    pub fn tick(&mut self, dt: f32, arena: &mut Arena) -> bool {
        let step = if dt.is_finite() {
            dt.clamp(0.0, 1.0 / 30.0)
        } else {
            0.0
        };
        let settled = &mut self.settled;
        self.active.retain(|(id, channel), active| {
            active.elapsed = (active.elapsed + step).min(TRANSITION_SECS);
            // P2-01: mark through the arena so the incremental dirty
            // count and queue stay exact (PAINT never bubbles).
            let _ = arena.mark_dirty(*id, DirtyFlags::PAINT);
            if active.elapsed >= TRANSITION_SECS {
                let _ = settled.insert((*id, *channel), active.to);
                return false;
            }
            true
        });
        !self.active.is_empty()
    }

    /// Drops entries whose nodes have been unmounted.
    pub fn prune_dead(&mut self, arena: &Arena) {
        self.active.retain(|(id, _), _| arena.get(*id).is_some());
        self.settled.retain(|(id, _), _| arena.get(*id).is_some());
    }

    /// Resets all state (used when the runtime rebuilds from scratch).
    pub fn clear(&mut self) {
        self.active.clear();
        self.settled.clear();
    }
}

impl Active {
    fn current(&self) -> Color {
        let t = Easing::EaseOut.eval(self.elapsed / TRANSITION_SECS);
        let mix = |a: u8, b: u8| {
            (f32::from(a) + (f32::from(b) - f32::from(a)) * t)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        Color::rgba(
            mix(self.from.r, self.to.r),
            mix(self.from.g, self.to.g),
            mix(self.from.b, self.to.b),
            mix(self.from.a, self.to.a),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zelo_core::FramePhase;

    fn arena_with() -> Result<(Arena, NodeId), zelo_core::PhaseError> {
        let mut arena = Arena::new();
        let id = arena.insert(zelo_core::Node::default())?;
        Ok((arena, id))
    }

    #[test]
    fn color_interpolates_then_settles_exactly() -> Result<(), zelo_core::PhaseError> {
        let (mut arena, id) = arena_with()?;
        let mut cache = TransitionCache::default();
        let from = Color::rgb(0, 0, 0);
        let to = Color::rgb(100, 200, 50);
        assert_eq!(cache.sample(id, Channel::Bg, from, false), from);
        assert_eq!(
            cache.sample(id, Channel::Bg, to, false),
            from,
            "starts at from"
        );
        assert!(cache.tick(TRANSITION_SECS * 0.5, &mut arena));
        let mid = cache.sample(id, Channel::Bg, to, false);
        assert!(mid.r > from.r && mid.r < to.r, "mid transition: {mid:?}");
        // Tick steps are capped at 1/30s to avoid teleporting on a stall.
        for _ in 0..4 {
            if !cache.tick(TRANSITION_SECS * 0.5, &mut arena) {
                break;
            }
        }
        assert!(!cache.is_active(), "settled entries are removed");
        assert_eq!(cache.sample(id, Channel::Bg, to, false), to);
        Ok(())
    }

    #[test]
    fn reduced_motion_snaps_without_activating() -> Result<(), zelo_core::PhaseError> {
        let (mut arena, id) = arena_with()?;
        let mut cache = TransitionCache::default();
        let target = Color::rgb(20, 40, 60);
        assert_eq!(cache.sample(id, Channel::Fg, target, true), target);
        assert!(!cache.is_active());
        assert!(!cache.tick(1.0, &mut arena));
        Ok(())
    }

    #[test]
    fn prune_dead_drops_unmounted_nodes() -> Result<(), zelo_core::PhaseError> {
        let (mut arena, id) = arena_with()?;
        let mut cache = TransitionCache::default();
        let _ = cache.sample(id, Channel::Border, Color::BLACK, false);
        let _ = cache.sample(id, Channel::Border, Color::WHITE, false);
        assert!(cache.is_active());
        let _ = arena.remove_subtree(id)?;
        cache.prune_dead(&arena);
        assert!(!cache.is_active(), "unmounted nodes are dropped");
        Ok(())
    }

    #[test]
    fn tick_marks_paint_in_the_mutation_phase() -> Result<(), zelo_core::PhaseError> {
        let (mut arena, id) = arena_with()?;
        let _ = arena.transition_phase(FramePhase::LayoutFlush);
        let _ = arena.transition_phase(FramePhase::PaintReadOnly);
        let mut cache = TransitionCache::default();
        let _ = cache.sample(id, Channel::Bg, Color::WHITE, false);
        // The runtime ticks in InputMutation; use a fresh arena in that phase.
        let mut mutable = Arena::new();
        let live = mutable.insert(zelo_core::Node::default())?;
        let mut live_cache = TransitionCache::default();
        let _ = live_cache.sample(live, Channel::Bg, Color::BLACK, false);
        let _ = live_cache.sample(live, Channel::Bg, Color::WHITE, false);
        let _ = live_cache.tick(0.01, &mut mutable);
        assert!(
            mutable
                .get(live)
                .is_some_and(|n| n.dirty.contains(DirtyFlags::PAINT))
        );
        Ok(())
    }
}
