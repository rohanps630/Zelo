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
    reduced_motion: bool,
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
        !self.reduced_motion && self.tracks.values().any(|track| !track.is_settled())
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
            if self.reduced_motion {
                // Snap once, mark the transform a single time, then rest.
                if !track.is_settled() {
                    track.value = track.target;
                    track.velocity = 0.0;
                    arena.mark_dirty(node, DirtyFlags::TRANSFORM)?;
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn easing_curves_hit_their_endpoints_and_stay_monotonic() {
        for easing in [
            Easing::Linear,
            Easing::EaseIn,
            Easing::EaseOut,
            Easing::EaseInOut,
        ] {
            assert!(near(easing.eval(0.0), 0.0), "{easing:?} starts at 0");
            assert!(near(easing.eval(1.0), 1.0), "{easing:?} ends at 1");
            assert!(near(easing.eval(-1.0), 0.0), "{easing:?} clamps below");
            assert!(near(easing.eval(2.0), 1.0), "{easing:?} clamps above");
            let mut previous = 0.0;
            for step in 1..=10 {
                let value = easing.eval(step as f32 / 10.0);
                assert!(value >= previous, "{easing:?} is monotonic");
                previous = value;
            }
        }
        // Exact cubic values pin the curve shapes (a quadratic would fail).
        assert!(near(Easing::EaseIn.eval(0.5), 0.125));
        assert!(near(Easing::EaseOut.eval(0.5), 0.875));
        assert!(near(Easing::EaseInOut.eval(0.25), 0.0625));
        assert!(near(Easing::EaseInOut.eval(0.75), 0.9375));
        assert!(near(Easing::EaseInOut.eval(0.5), 0.5));
        assert!(near(Easing::Linear.eval(0.37), 0.37));
    }

    #[test]
    fn tween_edge_cases_zero_duration_finish_and_nan() {
        // Zero duration: immediately at the target, never active.
        let instant = TweenTrack::new(5.0, 9.0, 0.0, Easing::Linear);
        assert!(!instant.is_active());
        assert!(near(instant.value(), 9.0));

        // Reverse tweens interpolate downwards.
        let mut reverse = TweenTrack::new(100.0, 0.0, 1.0, Easing::Linear);
        assert!(reverse.step(1.0 / 30.0));
        assert!(reverse.value() < 100.0 && reverse.value() > 0.0);

        // NaN/negative steps are no-ops, never poison the track.
        let before = reverse.value();
        assert!(reverse.step(f32::NAN));
        assert!(reverse.step(-3.0));
        assert_eq!(reverse.value(), before);

        // finish() settles a one-shot; it is a no-op for looping tweens.
        reverse.finish();
        assert!(!reverse.is_active());
        assert!(near(reverse.value(), 0.0));
        let mut looping = TweenTrack::looping(0.0, 10.0, 1.0, Easing::Linear);
        assert!(looping.step(1.0 / 30.0));
        looping.finish();
        assert!(looping.is_active(), "finish does not stop a loop");
    }

    #[test]
    fn spring_step_rejects_nan_dt() {
        let mut spring = SpringTrack::new(0.0, SpringConfig::SNAPPY);
        spring.set_target(10.0);
        assert!(spring.step(f32::NAN), "still travelling, but unmoved");
        assert!(near(spring.value, 0.0));
        assert!(!spring.is_settled());
    }

    #[test]
    fn non_finite_motion_values_sanitise_instead_of_never_settling() {
        assert_eq!(Easing::EaseInOut.eval(f32::NAN), 0.0);
        assert_eq!(Easing::Linear.eval(f32::INFINITY), 0.0);

        // A NaN spring rests at 0 on the first step instead of animating forever.
        let mut nan_spring = SpringTrack::new(f32::NAN, SpringConfig::SNAPPY);
        assert!(
            !nan_spring.step(1.0 / 120.0),
            "repaired spring settles at once"
        );
        assert!(nan_spring.is_settled());
        assert!(near(nan_spring.value, 0.0));

        // A NaN target rests on the current value.
        let mut spring = SpringTrack::new(3.0, SpringConfig::SNAPPY);
        spring.set_target(f32::NAN);
        for _ in 0..600 {
            spring.step(1.0 / 120.0);
        }
        assert!(spring.is_settled());
        assert!(near(spring.value, 3.0));

        // NaN tween endpoints collapse to a resting start.
        let tween = TweenTrack::new(f32::NAN, f32::INFINITY, 1.0, Easing::Linear);
        assert!(tween.value().is_finite());
        assert!(near(tween.value(), 0.0));
    }

    #[test]
    fn one_shot_tween_settles_at_its_target_and_caps_each_step() {
        let mut tween = TweenTrack::new(0.0, 100.0, 1.0, Easing::Linear);
        assert!(near(tween.value(), 0.0));
        // A huge dt integrates only MAX_TWEEN_DT, never teleporting the value.
        assert!(tween.step(10.0));
        assert!(near(tween.value(), 100.0 * MAX_TWEEN_DT));
        for _ in 0..40 {
            tween.step(1.0 / 30.0);
        }
        assert!(!tween.is_active());
        assert!(near(tween.value(), 100.0));
        assert!(!tween.step(1.0 / 30.0), "a settled tween stays settled");
    }

    #[test]
    fn looping_tween_ping_pongs_between_its_ends() {
        let mut tween = TweenTrack::looping(0.0, 10.0, 1.0, Easing::Linear);
        for _ in 0..30 {
            assert!(tween.step(1.0 / 30.0));
        }
        assert!(
            (tween.progress() - 1.0).abs() < 1e-4,
            "half period reaches the end"
        );
        assert!((tween.value() - 10.0).abs() < 1e-4);
        for _ in 0..30 {
            assert!(tween.step(1.0 / 30.0));
        }
        assert!(
            tween.progress().abs() < 1e-4,
            "a full period returns to start"
        );
        assert!(tween.value().abs() < 1e-4);
        assert!(tween.is_active(), "loops never settle on their own");
    }

    #[test]
    fn reduced_motion_snaps_tracks_without_travelling() -> Result<(), PhaseError> {
        let mut arena = Arena::new();
        let node = arena.insert(crate::arena::Node::default())?;
        let mut registry = MotionRegistry::new();
        registry.set_reduced_motion(true);
        registry.set_target(node, 0, 0.0, 42.0, SpringConfig::SNAPPY);
        assert_eq!(registry.value(node, 0), Some(42.0));
        assert!(!registry.is_active(), "reduced motion is never active");
        assert!(!registry.tick(&mut arena, 1.0 / 120.0)?);
        assert_eq!(registry.value(node, 0), Some(42.0));
        Ok(())
    }

    #[test]
    fn reduced_motion_enabled_mid_flight_snaps_once_and_rests() -> Result<(), PhaseError> {
        use crate::arena::DirtyFlags;

        let mut arena = Arena::new();
        let node = arena.insert(crate::arena::Node::default())?;
        arena.clear_all_dirty()?;
        let mut registry = MotionRegistry::new();
        registry.set_target(node, 0, 0.0, 42.0, SpringConfig::SNAPPY);
        // Travel a few steps so the track is genuinely mid-flight.
        assert!(registry.tick(&mut arena, 1.0 / 120.0)?);
        let mid = registry.value(node, 0).unwrap_or(f32::NAN);
        assert!(mid > 0.0 && mid < 42.0, "mid-flight value: {mid}");
        arena.clear_all_dirty()?;

        registry.set_reduced_motion(true);
        assert!(
            !registry.tick(&mut arena, 1.0 / 120.0)?,
            "snap tick settles"
        );
        assert_eq!(registry.value(node, 0), Some(42.0));
        assert!(
            arena
                .get(node)
                .is_some_and(|n| n.dirty == DirtyFlags::TRANSFORM),
            "snap marks TRANSFORM only"
        );

        arena.clear_all_dirty()?;
        assert!(!registry.tick(&mut arena, 1.0 / 120.0)?);
        assert!(
            arena.get(node).is_some_and(|n| n.dirty.is_empty()),
            "a settled reduced track stays clean"
        );
        Ok(())
    }
}
