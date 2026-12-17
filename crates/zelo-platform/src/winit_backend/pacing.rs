//! Pure power-aware animation pacing decision (kept out of the runner for
//! the per-file LOC ratchet and for direct unit testing).

use std::time::{Duration, Instant};

/// Next frame deadline and whether this tick should request a redraw.
///
/// While animating, one redraw is requested per interval — battery and
/// low-power intervals relax the cadence, but a burst of `about_to_wait`
/// callbacks never produces more redraws than elapsed intervals.
pub(super) fn animation_pacing(
    next: Option<Instant>,
    now: Instant,
    interval: Duration,
) -> (Instant, bool) {
    match next {
        Some(due) if now < due => (due, false),
        _ => (now + interval, true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::{PowerSnapshot, recommended_frame_interval};

    #[test]
    fn paces_ac_battery_and_low_power_intervals() {
        for snapshot in [
            PowerSnapshot::default(),
            PowerSnapshot {
                on_battery: true,
                ..PowerSnapshot::default()
            },
            PowerSnapshot {
                low_power_mode: true,
                ..PowerSnapshot::default()
            },
        ] {
            let interval = recommended_frame_interval(snapshot).max(Duration::from_millis(8));
            let now = Instant::now();
            let (due, redraw) = animation_pacing(None, now, interval);
            assert!(redraw, "the first animating tick requests a frame");
            assert_eq!(due.duration_since(now), interval);

            let (same, redraw) = animation_pacing(Some(due), now, interval);
            assert!(!redraw, "callbacks before the deadline do not redraw");
            assert_eq!(same, due);

            let (next, redraw) = animation_pacing(Some(due), due, interval);
            assert!(redraw, "reaching the deadline requests the next frame");
            assert_eq!(next.duration_since(due), interval);
        }
    }
}
