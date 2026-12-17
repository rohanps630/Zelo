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

#[test]
fn tick_visits_only_active_tracks() -> Result<(), PhaseError> {
    use crate::arena::Node;
    // T37h: 10,000 settled tracks must cost nothing per tick.
    let mut arena = Arena::new();
    let mut registry = MotionRegistry::new();
    let mut nodes = Vec::new();
    for _ in 0..10_000 {
        let node = arena.insert(Node::default())?;
        registry.set_target(node, 0, 5.0, 5.0, SpringConfig::SNAPPY);
        nodes.push(node);
    }
    let moving = arena.insert(Node::default())?;
    registry.set_target(moving, 0, 0.0, 100.0, SpringConfig::SNAPPY);
    assert!(registry.is_active(), "one moving track");
    assert!(registry.tick(&mut arena, 1.0 / 120.0)?, "still moving");
    assert_eq!(
        registry.tick_visits, 1,
        "tick visited only the active track, not 10,001 settled ones"
    );
    // Settled-only registry reports inactive and visits nothing.
    let mut idle = MotionRegistry::new();
    for node in &nodes[..100] {
        idle.set_target(*node, 0, 1.0, 1.0, SpringConfig::SNAPPY);
    }
    assert!(!idle.is_active());
    assert!(!idle.tick(&mut arena, 1.0 / 120.0)?);
    assert_eq!(idle.tick_visits, 0);
    Ok(())
}

#[test]
fn prune_dead_drops_settled_tracks_of_unmounted_nodes() -> Result<(), PhaseError> {
    use crate::arena::Node;

    let mut arena = Arena::new();
    let mut registry = MotionRegistry::new();
    for cycle in 0..8 {
        let node = arena.insert(Node::default())?;
        // Settle on mount (initial == target), then unmount: `tick` only
        // visits active tracks, so without `prune_dead` this leaks forever.
        registry.set_target(node, 0, 4.0, 4.0, SpringConfig::SNAPPY);
        assert_eq!(registry.len(), 1, "cycle {cycle}: mounted track retained");
        assert_eq!(registry.value(node, 0), Some(4.0));
        arena.remove_subtree(node)?;
        assert_eq!(
            registry.value(node, 0),
            Some(4.0),
            "a settled track lingers until swept"
        );
        registry.prune_dead(&arena);
        assert_eq!(
            registry.len(),
            0,
            "cycle {cycle}: settled track of a removed node is swept"
        );
        assert_eq!(registry.value(node, 0), None);
        assert!(!registry.is_active());
    }
    Ok(())
}
