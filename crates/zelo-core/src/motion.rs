//! Decoupled 120 Hz spring tracks that advance without re-invoking user UI code.

use rustc_hash::{FxHashMap, FxHashSet};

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
        // A non-finite target can never settle (every comparison is false),
        // which would keep the runtime animating forever. Rest on the
        // current value instead.
        self.target = if target.is_finite() {
            target
        } else if self.value.is_finite() {
            self.value
        } else {
            0.0
        };
    }

    #[must_use]
    pub fn is_settled(&self) -> bool {
        (self.target - self.value).abs() <= self.config.precision
            && self.velocity.abs() <= self.config.precision
    }

    /// Advances the spring by `dt_secs` (clamped for stability) and returns `true` if still active.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        // Repair a non-finite value/target (e.g. `SpringTrack::new(f32::NAN, ..)`
        // stays a const constructor): NaN never satisfies `is_settled`, so an
        // unrepaired track would animate forever and poison paint values.
        if !self.value.is_finite() || !self.target.is_finite() || !self.velocity.is_finite() {
            let rest = if self.target.is_finite() {
                self.target
            } else if self.value.is_finite() {
                self.value
            } else {
                0.0
            };
            self.value = rest;
            self.target = rest;
            self.velocity = 0.0;
            return false;
        }
        if !dt_secs.is_finite() {
            // A NaN step must never poison the track into never settling.
            return !self.is_settled();
        }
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

/// Cubic easing curves for timed (non-spring) animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Easing {
    /// Constant rate.
    #[default]
    Linear,
    /// Accelerates away from the start.
    EaseIn,
    /// Decelerates into the target.
    EaseOut,
    /// Accelerates then decelerates (smoothstep-shaped cubic).
    EaseInOut,
}

impl Easing {
    /// Eased progress for `t` clamped to `0.0..=1.0`; endpoints are exact.
    ///
    /// A non-finite `t` evaluates as `0.0` (start) instead of propagating
    /// NaN into paint values (`f32::clamp` passes NaN straight through).
    #[must_use]
    pub fn eval(self, t: f32) -> f32 {
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        match self {
            Self::Linear => t,
            Self::EaseIn => t * t * t,
            Self::EaseOut => {
                let u = 1.0 - t;
                1.0 - u * u * u
            }
            Self::EaseInOut => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    let u = -2.0 * t + 2.0;
                    1.0 - (u * u * u) * 0.5
                }
            }
        }
    }
}

/// Longest step one `TweenTrack::step` integrates, so a stalled frame cannot
/// teleport a tween (the same cap the runtime applies to springs).
pub const MAX_TWEEN_DT: f32 = 1.0 / 30.0;

/// A timed interpolation between two values, stepped by the caller like a
/// [`SpringTrack`] (typically from `App::on_tick`).
///
/// One-shot tweens settle at `to`; looping tweens ping-pong between the ends
/// forever, so a caller must stop the loop (or pause the harness) rather than
/// expecting `wait_until_quiescent` to settle it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TweenTrack {
    from: f32,
    to: f32,
    duration: f32,
    elapsed: f32,
    easing: Easing,
    looping: bool,
}

impl TweenTrack {
    /// One-shot tween from `from` to `to` over `duration` seconds.
    #[must_use]
    pub fn new(from: f32, to: f32, duration: f32, easing: Easing) -> Self {
        // Non-finite endpoints/durations sanitise to a resting start value
        // (duration follows `f32::max` semantics: NaN collapses to 0).
        let from = if from.is_finite() { from } else { 0.0 };
        let to = if to.is_finite() { to } else { from };
        Self {
            from,
            to,
            duration: duration.max(0.0),
            elapsed: 0.0,
            easing,
            looping: false,
        }
    }

    /// Ping-pong tween that repeats `from → to → from` until stopped.
    #[must_use]
    pub fn looping(from: f32, to: f32, duration: f32, easing: Easing) -> Self {
        Self {
            looping: true,
            ..Self::new(from, to, duration, easing)
        }
    }

    #[must_use]
    pub const fn duration(&self) -> f32 {
        self.duration
    }

    #[must_use]
    pub const fn easing(&self) -> Easing {
        self.easing
    }

    #[must_use]
    pub const fn is_looping(&self) -> bool {
        self.looping
    }

    /// True while the tween still has ground to cover (always when looping).
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.looping || self.elapsed < self.duration
    }

    /// Raw (uneased) progress in `0.0..=1.0` within the current leg.
    #[must_use]
    pub fn progress(&self) -> f32 {
        if self.duration <= 0.0 {
            return 1.0;
        }
        if self.looping {
            let period = self.duration * 2.0;
            let phase = self.elapsed % period;
            if phase <= self.duration {
                phase / self.duration
            } else {
                1.0 - (phase - self.duration) / self.duration
            }
        } else {
            (self.elapsed / self.duration).clamp(0.0, 1.0)
        }
    }

    /// Current eased value (`progress` already folds the return leg for loops).
    #[must_use]
    pub fn value(&self) -> f32 {
        self.from + (self.to - self.from) * self.easing.eval(self.progress())
    }

    /// Snaps a one-shot tween to its final value. Looping tweens ignore this
    /// (stop them by dropping the track); reduced-motion handling is the
    /// registry's job, not the tween's.
    pub fn finish(&mut self) {
        if !self.looping {
            self.elapsed = self.duration;
        }
    }

    /// Advances by `dt_secs` (clamped to [`MAX_TWEEN_DT`]) and returns `true`
    /// while the tween is still active afterwards.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        if !dt_secs.is_finite() {
            return self.is_active();
        }
        self.elapsed += dt_secs.clamp(0.0, MAX_TWEEN_DT);
        if !self.looping && self.elapsed >= self.duration {
            self.elapsed = self.duration;
        }
        self.is_active()
    }
}

/// Keyed registry of active springs that marks only `DirtyFlags::TRANSFORM` on each tick.
#[derive(Debug, Default)]
pub struct MotionRegistry {
    tracks: FxHashMap<(NodeId, u32), SpringTrack>,
    /// Keys of unsettled tracks only (T37h): `tick` visits just these,
    /// and `is_active` is O(1) regardless of settled-track count.
    active: FxHashSet<(NodeId, u32)>,
    reduced_motion: bool,
    #[cfg(test)]
    tick_visits: usize,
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
        if self.reduced_motion {
            // Reduced motion never travels: the value lands on the target now.
            track.value = track.target;
            track.velocity = 0.0;
            self.active.remove(&(node, channel));
        } else if track.is_settled() {
            self.active.remove(&(node, channel));
        } else {
            self.active.insert((node, channel));
        }
    }

    /// When `reduced` is set, every track snaps to its target on the next
    /// `tick` and stays settled, so motion-sensitive users see no travel.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
    }

    #[must_use]
    pub const fn is_reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    #[must_use]
    pub fn value(&self, node: NodeId, channel: u32) -> Option<f32> {
        self.tracks.get(&(node, channel)).map(|t| t.value)
    }

    /// True while any retained track has not settled (never under reduced motion).
    #[must_use]
    pub fn is_active(&self) -> bool {
        !self.reduced_motion && !self.active.is_empty()
    }

    /// Nodes with a track still in flight (one entry per node, however many
    /// channels it animates), so callers can spare animating rows — the
    /// runtime's debug positional-identity warning is one.
    #[must_use]
    pub fn active_nodes(&self) -> Vec<NodeId> {
        let mut nodes = Vec::new();
        self.active_nodes_into(&mut nodes);
        nodes
    }

    /// [`Self::active_nodes`] into a caller-owned buffer (cleared first),
    /// so steady-state callers reuse their allocation instead of
    /// allocating per call.
    pub fn active_nodes_into(&self, out: &mut Vec<NodeId>) {
        out.clear();
        for (node, _) in &self.active {
            if !out.contains(node) {
                out.push(*node);
            }
        }
    }

    /// Drops tracks keyed by nodes no longer in the arena. Settled tracks
    /// leave `active` but stay in `tracks` for paint reads, and `tick` only
    /// visits `active`, so removals must be swept here (arena removals clean
    /// up motion state — AGENTS.md invariant 3).
    pub fn prune_dead(&mut self, arena: &Arena) {
        self.tracks
            .retain(|(node, _), _| arena.get(*node).is_some());
        self.active.retain(|key| self.tracks.contains_key(key));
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

    /// Advances all active tracks, marking only `TRANSFORM` dirty. Returns `true` if any remain active.
    ///
    /// Visits only unsettled tracks (the active set); settled tracks keep
    /// their final value for paint reads but cost nothing per frame.
    pub fn tick(&mut self, arena: &mut Arena, dt_secs: f32) -> Result<bool, PhaseError> {
        let keys: Vec<(NodeId, u32)> = self.active.iter().copied().collect();
        let mut any_active = false;
        let mut done: Vec<(NodeId, u32)> = Vec::new();
        for (node, channel) in keys {
            #[cfg(test)]
            {
                self.tick_visits += 1;
            }
            if arena.get(node).is_none() {
                done.push((node, channel));
                self.tracks.remove(&(node, channel));
                continue;
            }
            let Some(track) = self.tracks.get_mut(&(node, channel)) else {
                done.push((node, channel));
                continue;
            };
            if self.reduced_motion {
                // Snap once, mark the transform a single time, then rest.
                if !track.is_settled() {
                    track.value = track.target;
                    track.velocity = 0.0;
                    arena.mark_dirty(node, DirtyFlags::TRANSFORM)?;
                }
                done.push((node, channel));
                continue;
            }
            if track.step(dt_secs) {
                any_active = true;
                arena.mark_dirty(node, DirtyFlags::TRANSFORM)?;
            } else {
                done.push((node, channel));
            }
        }
        for key in done {
            self.active.remove(&key);
        }
        Ok(any_active)
    }
}

#[cfg(test)]
#[path = "motion/tests.rs"]
mod tests;
