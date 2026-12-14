//! Host-run tests for the pure wake decision ([`super::next_wake`]).
//!
//! Regression proof for the timer-spin defect: if `frame()` decided the
//! wake from `wants_frame()` (paint OR any pending timer), the 60 s
//! timer case below would pick `Raf` and fail — the falsifier. The fix
//! decides from `wants_paint_frame()` (timers excluded), so a timer
//! alone arms one timeout and never spins rAF.

use super::{Wake, next_wake};
use std::time::Duration;

#[test]
fn paint_need_picks_raf() {
    assert_eq!(next_wake(true, None, false), Wake::Raf);
    assert_eq!(
        next_wake(true, Some(Duration::from_secs(60)), false),
        Wake::Raf,
        "paint wins over a pending timer"
    );
}

#[test]
fn timer_only_picks_timeout_never_raf() {
    assert_eq!(
        next_wake(false, Some(Duration::from_secs(60)), false),
        Wake::Timeout(60_000),
        "a lone 60 s timer arms one 60 s timeout, not a 60 fps rAF spin"
    );
    assert_eq!(
        next_wake(false, Some(Duration::ZERO), false),
        Wake::Timeout(0),
        "an already-due timer arms an immediate timeout"
    );
}

#[test]
fn timeout_is_rounded_up_to_whole_milliseconds() {
    assert_eq!(
        next_wake(false, Some(Duration::new(0, 1_500_000)), false),
        Wake::Timeout(2),
        "1.5 ms rounds up to 2 ms so the timer never fires early"
    );
    assert_eq!(
        next_wake(false, Some(Duration::new(1, 0)), false),
        Wake::Timeout(1000),
        "exact milliseconds stay exact"
    );
    assert_eq!(
        next_wake(false, Some(Duration::new(0, 1)), false),
        Wake::Timeout(1),
        "a sub-millisecond remainder rounds up to 1 ms"
    );
}

#[test]
fn pending_raf_is_never_doubled() {
    assert_eq!(
        next_wake(true, None, true),
        Wake::None,
        "no second rAF while one is pending"
    );
    assert_eq!(
        next_wake(true, Some(Duration::from_secs(60)), true),
        Wake::None
    );
    assert_eq!(
        next_wake(false, Some(Duration::from_secs(60)), true),
        Wake::None,
        "the pending rAF frame re-decides when it fires"
    );
}

#[test]
fn very_long_timer_clamps_to_i32_max_timeout() {
    assert_eq!(
        next_wake(false, Some(Duration::from_secs(60 * 60 * 24 * 365)), false),
        Wake::Timeout(2_147_483_647),
        "a year-long timer clamps to i32::MAX ms so `ms as i32` cannot wrap \
         negative (browsers fire negative/over-i32 delays immediately, spinning \
         the loop) — falsifier: clamping to u32::MAX fails here"
    );
}

#[test]
fn nothing_pending_picks_no_wake() {
    assert_eq!(next_wake(false, None, false), Wake::None);
}
