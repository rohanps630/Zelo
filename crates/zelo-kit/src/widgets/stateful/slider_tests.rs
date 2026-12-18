//! P2-09 slider stepping tests: pointer snapping, keyboard stepping and
//! accessibility stepping share one `min`-anchored step lattice.

use super::RangeSliderState;
use zelo_core::{Point, Rect};

fn track() -> Rect {
    Rect::new(10.0, 0.0, 200.0, 20.0)
}

#[test]
fn slider_nonzero_min_pointer_matches_keyboard() {
    let t = track();
    let mut pointer = RangeSliderState::new(2.5, 2.5, 12.5, 2.0);
    let mut keyboard = RangeSliderState::new(2.5, 2.5, 12.5, 2.0);
    // 35% of the track: raw 6.0 snaps up to the lattice value 6.5.
    pointer.set_from_pointer(t, Point::new(t.x + t.width * 0.35, 5.0));
    keyboard.step_by(1);
    keyboard.step_by(1);
    assert_eq!(pointer.value(), 6.5);
    assert_eq!(pointer.value(), keyboard.value());
    // Accessibility steps run the same stepper.
    keyboard.step_by(-1);
    assert_eq!(keyboard.value(), 4.5);
    pointer.set_from_pointer(t, Point::new(t.x + t.width * 0.2, 5.0));
    // raw = 2.5 + 2.0 = 4.5 exactly.
    assert_eq!(pointer.value(), keyboard.value());
}

#[test]
fn slider_negative_min_and_fractional_step() {
    let t = Rect::new(0.0, 0.0, 100.0, 10.0);
    let mut state = RangeSliderState::new(-1.0, -1.0, 0.0, 0.25);
    state.set_from_pointer(t, Point::new(50.0, 5.0));
    // raw = -0.5, already on the lattice.
    assert_eq!(state.value(), -0.5);
    state.step_by(1);
    assert_eq!(state.value(), -0.25);
    state.step_by(-1);
    state.step_by(-1);
    assert_eq!(state.value(), -0.75);
}

#[test]
fn slider_endpoint_clamping_is_consistent() {
    let t = Rect::new(0.0, 0.0, 100.0, 10.0);
    let mut state = RangeSliderState::new(0.0, 0.0, 10.0, 3.0);
    state.set_from_pointer(t, Point::new(1000.0, 5.0));
    assert_eq!(state.value(), 10.0, "the pointer at the end reaches max");
    state.set_from_pointer(t, Point::new(-50.0, 5.0));
    assert_eq!(
        state.value(),
        0.0,
        "the pointer before the start reaches min"
    );
    // Non-divisible span: the interior stays on the lattice and never
    // leaves the range.
    state.set_from_pointer(t, Point::new(80.0, 5.0));
    assert_eq!(state.value(), 9.0);
    state.step_by(1);
    assert_eq!(state.value(), 10.0, "keyboard clamps at the same max");
    state.step_by(-1);
    assert_eq!(state.value(), 9.0);
    for _ in 0..20 {
        state.step_by(-1);
    }
    assert_eq!(state.value(), 0.0, "keyboard clamps at the same min");
}

#[test]
fn fractional_slider_steps_progress_in_both_directions() {
    let mut state = RangeSliderState::new(1.0, 1.0, 2.0, 0.1);
    let mut seen = Vec::new();
    for _ in 0..10 {
        assert!(state.step_by(1));
        seen.push(state.value());
    }
    assert!(
        seen.windows(2).all(|pair| pair[1] > pair[0]),
        "every upward step progresses: {seen:?}"
    );
    assert!(
        (state.value() - 2.0).abs() < 1e-4,
        "reaches max: {}",
        state.value()
    );
    let mut down = Vec::new();
    for _ in 0..10 {
        assert!(state.step_by(-1));
        down.push(state.value());
    }
    assert!(
        down.windows(2).all(|pair| pair[1] < pair[0]),
        "every downward step progresses: {down:?}"
    );
    assert!(
        (state.value() - 1.0).abs() < 1e-4,
        "reaches min: {}",
        state.value()
    );
}

#[test]
fn slider_pointer_keyboard_accessibility_agree() {
    let t = Rect::new(0.0, 0.0, 120.0, 12.0);
    let mut state = RangeSliderState::new(1.0, 1.0, 11.0, 0.5);
    for step in 0..=20_i32 {
        state.step_by(1);
        let keyboard = state.value();
        let fraction = (keyboard - 1.0) / 10.0;
        let mut pointer = state;
        pointer.set_from_pointer(t, Point::new(fraction * t.width, 5.0));
        assert!(
            (pointer.value() - keyboard).abs() < 1e-5,
            "pointer and keyboard agree at step {step}: {} vs {keyboard}",
            pointer.value()
        );
    }
}
