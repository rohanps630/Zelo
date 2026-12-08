//! Decoupled 120 Hz spring tracks that advance without re-invoking user UI code.

use rustc_hash::FxHashMap;

use crate::arena::{Arena, DirtyFlags, NodeId, PhaseError};

/// Spring physics parameters for retained motion tracks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringConfig {
    pub stiffness: f32,
    pub damping: f32,
    pub precision: f32,
}

impl SpringConfig {
    pub const SNAPPY: Self = Self {
        stiffness: 420.0,
        damping: 32.0,
        precision: 0.001,
    };

    pub const GENTLE: Self = Self {
        stiffness: 220.0,
        damping: 26.0,
        precision: 0.001,
    };
}

/// Retained 1D spring track that advances independently of `view()` commits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringTrack {
    pub value: f32,
    pub target: f32,
    pub velocity: f32,
    pub config: SpringConfig,
}

impl SpringTrack {
    #[must_use]
    pub const fn new(initial: f32, config: SpringConfig) -> Self {
        Self {
            value: initial,
            target: initial,
            velocity: 0.0,
            config,
        }
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    #[must_use]
    pub fn is_settled(&self) -> bool {
        (self.target - self.value).abs() <= self.config.precision
            && self.velocity.abs() <= self.config.precision
    }

    /// Advances the spring by `dt_secs` (clamped for stability) and returns `true` if still active.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        let dt = dt_secs.clamp(0.0, 1.0 / 30.0);
        let force = (self.target - self.value) * self.config.stiffness;
        let damping = self.velocity * self.config.damping;
        let accel = force - damping;
        self.velocity += accel * dt;
        self.value += self.velocity * dt;

        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }
}

/// Keyed registry of active springs that marks only `DirtyFlags::TRANSFORM` on each tick.
#[derive(Debug, Default)]
pub struct MotionRegistry {
    tracks: FxHashMap<(NodeId, u32), SpringTrack>,
}

impl MotionRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_target(
        &mut self,
        node: NodeId,
        channel: u32,
        initial: f32,
        target: f32,
        config: SpringConfig,
    ) {
        let track = self
            .tracks
            .entry((node, channel))
            .or_insert_with(|| SpringTrack::new(initial, config));
        track.set_target(target);
    }

    #[must_use]
    pub fn value(&self, node: NodeId, channel: u32) -> Option<f32> {
        self.tracks.get(&(node, channel)).map(|t| t.value)
    }

    /// True while any retained track has not settled.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.tracks.values().any(|track| !track.is_settled())
    }

    /// Number of retained tracks (active and settled).
    #[must_use]
    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    /// Re-targets tracks onto their rebuilt node ids so a committed view keeps motion.
    pub fn remap(&mut self, mapping: &[(NodeId, NodeId)]) {
        let tracks = std::mem::take(&mut self.tracks);
        for ((node, channel), track) in tracks {
            let target = mapping
                .iter()
                .find(|(old, _)| *old == node)
                .map(|(_, new)| *new)
                .unwrap_or(node);
            self.tracks.insert((target, channel), track);
        }
    }

    /// Advances all active tracks, marking only `TRANSFORM` dirty. Returns `true` if any remain active.
    pub fn tick(&mut self, arena: &mut Arena, dt_secs: f32) -> Result<bool, PhaseError> {
        let mut any_active = false;
        let mut dead_keys = Vec::new();

        for (&(node, channel), track) in &mut self.tracks {
            if arena.get(node).is_none() {
                dead_keys.push((node, channel));
                continue;
            }
            if track.step(dt_secs) {
                any_active = true;
                arena.mark_dirty(node, DirtyFlags::TRANSFORM)?;
            }
        }

        for key in dead_keys {
            self.tracks.remove(&key);
        }
        Ok(any_active)
    }
}
