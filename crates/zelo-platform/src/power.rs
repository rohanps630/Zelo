//! 1 Hz atomic power / low-power / sleep-gap observer (clean-room).
//!
//! The UI thread only ever reads [`PowerSnapshot`]s out of atomics — zero
//! syscalls, zero locks. All polling (`pmset` on macOS) happens on an
//! opt-in background thread started by [`start_power_monitor`]; nothing
//! here spawns a thread implicitly, so headless/harness runs stay
//! thread-free unless the host app asks for power awareness.
//!
//! Sleep is detected without any OS suspend notification: the sampler
//! thread sleeps for one poll interval and measures how long it actually
//! slept. A wall of missing time (`> SLEEP_GAP_THRESHOLD`) means the
//! machine was suspended (or the thread was frozen) in between.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

/// How often the background sampler re-probes platform power state.
pub const POLL_INTERVAL: Duration = Duration::from_secs(1);
/// A measured pause longer than this counts as one sleep/suspend gap.
pub const SLEEP_GAP_THRESHOLD: Duration = Duration::from_secs(5);
/// Animation pacing on AC power: the historical ~120 Hz spring tick.
pub const FRAME_INTERVAL_NORMAL: Duration = Duration::from_millis(8);
/// Animation pacing on battery: ~60 Hz is plenty for springs.
pub const FRAME_INTERVAL_BATTERY: Duration = Duration::from_millis(16);
/// Animation pacing in low-power mode: ~30 Hz, springs still read smoothly.
pub const FRAME_INTERVAL_LOW_POWER: Duration = Duration::from_millis(33);

/// Point-in-time power state, copied out of atomics by [`PowerState::snapshot`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PowerSnapshot {
    /// Running on battery (not AC power).
    pub on_battery: bool,
    /// OS low-power mode is engaged.
    pub low_power_mode: bool,
    /// Number of detected suspend gaps (`> SLEEP_GAP_THRESHOLD` pauses).
    pub sleep_count: u64,
}

/// Relaxed-atomic power state shared between the sampler thread and the UI
/// thread. Loads/stores only — the UI thread never blocks and never syscalls.
#[derive(Debug, Default)]
pub struct PowerState {
    on_battery: AtomicBool,
    low_power_mode: AtomicBool,
    sleep_count: AtomicU64,
}

impl PowerState {
    /// All-false/zero state: AC power, full performance, no sleeps seen.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            on_battery: AtomicBool::new(false),
            low_power_mode: AtomicBool::new(false),
            sleep_count: AtomicU64::new(0),
        }
    }

    /// Current snapshot. Three relaxed loads; safe from any thread.
    #[must_use]
    pub fn snapshot(&self) -> PowerSnapshot {
        PowerSnapshot {
            on_battery: self.on_battery.load(Ordering::Relaxed),
            low_power_mode: self.low_power_mode.load(Ordering::Relaxed),
            sleep_count: self.sleep_count.load(Ordering::Relaxed),
        }
    }

    /// Publishes probed battery/low-power flags (called by the sampler).
    pub fn publish(&self, on_battery: bool, low_power_mode: bool) {
        self.on_battery.store(on_battery, Ordering::Relaxed);
        self.low_power_mode.store(low_power_mode, Ordering::Relaxed);
    }

    /// Records one sampling interval of `elapsed`. Returns `true` (and
    /// bumps `sleep_count`) when the gap means the machine slept through
    /// at least one expected wake: strictly longer than the threshold.
    pub fn record_elapsed(&self, elapsed: Duration) -> bool {
        if is_sleep_gap(elapsed) {
            self.sleep_count.fetch_add(1, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    /// One sampler step: record the elapsed gap, then publish probe flags.
    /// Split out so tests drive it without a thread or a real clock.
    pub fn step(&self, elapsed: Duration, on_battery: bool, low_power_mode: bool) -> bool {
        let slept = self.record_elapsed(elapsed);
        self.publish(on_battery, low_power_mode);
        slept
    }
}

/// Pure sleep-gap predicate behind [`PowerState::record_elapsed`].
#[must_use]
pub fn is_sleep_gap(elapsed: Duration) -> bool {
    elapsed > SLEEP_GAP_THRESHOLD
}

/// Animation frame interval for `snapshot`: low-power relaxes most, then
/// battery, otherwise the normal paced tick. Pure — call it per frame.
#[must_use]
pub const fn recommended_frame_interval(snapshot: PowerSnapshot) -> Duration {
    if snapshot.low_power_mode {
        FRAME_INTERVAL_LOW_POWER
    } else if snapshot.on_battery {
        FRAME_INTERVAL_BATTERY
    } else {
        FRAME_INTERVAL_NORMAL
    }
}

/// Process-global state written by [`start_power_monitor`].
static GLOBAL: PowerState = PowerState::new();
/// Claimed by the first global monitor; later starts are inert handles.
static GLOBAL_RUNNING: AtomicBool = AtomicBool::new(false);

/// Atomically claim (or decline) the single global sampler slot.
fn claim_slot(flag: &AtomicBool) -> bool {
    flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}

/// Releases a previously claimed sampler slot.
fn release_slot(flag: &AtomicBool) {
    flag.store(false, Ordering::Release);
}

/// Longest of the monotonic and wall-clock gaps. A suspended machine
/// freezes both, but some platforms pause the monotonic clock too, so the
/// wall clock is the authoritative fallback for sleep detection.
fn sampling_elapsed(
    last_mono: Instant,
    now_mono: Instant,
    last_wall: SystemTime,
    now_wall: SystemTime,
) -> Duration {
    now_mono
        .duration_since(last_mono)
        .max(now_wall.duration_since(last_wall).unwrap_or(Duration::ZERO))
}

/// Snapshot of the global state (defaults until a monitor is started).
#[must_use]
pub fn power_snapshot() -> PowerSnapshot {
    GLOBAL.snapshot()
}

/// Handle to the background sampler thread. Dropping it (or calling
/// [`PowerMonitor::stop`]) signals the thread and joins it.
#[derive(Debug)]
pub struct PowerMonitor {
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
    /// True only for the handle that owns the process-global sampler slot.
    owns_global: bool,
}

impl PowerMonitor {
    /// Signals the sampler to exit and joins it. Idempotent.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            // The sleeper wakes at least every 100 ms to re-check `stop`.
            let _ = handle.join();
        }
        if self.owns_global {
            self.owns_global = false;
            release_slot(&GLOBAL_RUNNING);
        }
    }
}

impl Drop for PowerMonitor {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Starts the opt-in 1 Hz sampler writing into the global state read by
/// [`power_snapshot`]. Headless tests and the harness never call this, so
/// they never spawn the thread. Each tick probes the platform, records
/// the measured sleep gap, and publishes the flags atomically.
#[must_use]
pub fn start_power_monitor() -> PowerMonitor {
    if !claim_slot(&GLOBAL_RUNNING) {
        // An inert handle: stopping it must not clear the owner's slot, and
        // it spawns no second `pmset` sampler.
        return PowerMonitor {
            stop: Arc::new(AtomicBool::new(false)),
            handle: None,
            owns_global: false,
        };
    }
    let mut monitor = start_monitor_on(&GLOBAL);
    monitor.owns_global = true;
    monitor
}

/// Starts a sampler thread feeding `state` instead of the global.
#[must_use]
pub fn start_monitor_on(state: &'static PowerState) -> PowerMonitor {
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = Arc::clone(&stop);
    let handle = std::thread::Builder::new()
        .name("zelo-power-monitor".to_owned())
        .spawn(move || {
            let mut last_mono = Instant::now();
            let mut last_wall = SystemTime::now();
            while !thread_stop.load(Ordering::Relaxed) {
                sleep_poll_once(&thread_stop);
                if thread_stop.load(Ordering::Relaxed) {
                    break;
                }
                let now_mono = Instant::now();
                let now_wall = SystemTime::now();
                let (on_battery, low_power_mode) = probe_platform_power();
                let elapsed = sampling_elapsed(last_mono, now_mono, last_wall, now_wall);
                state.step(elapsed, on_battery, low_power_mode);
                last_mono = now_mono;
                last_wall = now_wall;
            }
        })
        .ok();
    PowerMonitor {
        stop,
        handle,
        owns_global: false,
    }
}

/// Sleeps one poll interval in short slices so `stop` stays responsive.
fn sleep_poll_once(stop: &AtomicBool) {
    let slice = Duration::from_millis(100);
    let mut remaining = POLL_INTERVAL;
    while remaining > Duration::ZERO && !stop.load(Ordering::Relaxed) {
        let nap = remaining.min(slice);
        std::thread::sleep(nap);
        remaining -= nap;
    }
}

/// One platform probe: `(on_battery, low_power_mode)`. Sampler-thread
/// only — never call from the UI thread. Unsupported platforms report
/// AC/full-performance, which keeps pacing at the normal interval.
fn probe_platform_power() -> (bool, bool) {
    #[cfg(target_os = "macos")]
    {
        let batt = run_pmset(&["-g", "batt"]);
        let general = run_pmset(&["-g"]);
        (
            parse_pmset_batt(&batt).unwrap_or(false),
            parse_pmset_low_power(&general),
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        (false, false)
    }
}

#[cfg(target_os = "macos")]
fn run_pmset(args: &[&str]) -> String {
    std::process::Command::new("pmset")
        .args(args)
        .output()
        .map_or_else(
            |_| String::new(),
            |out| String::from_utf8_lossy(&out.stdout).into_owned(),
        )
}

/// Parses `pmset -g batt` output: `Some(true)` on battery, `Some(false)`
/// on AC, `None` when the output carries neither marker.
#[must_use]
pub fn parse_pmset_batt(output: &str) -> Option<bool> {
    if output.contains("Battery Power") {
        Some(true)
    } else if output.contains("AC Power") {
        Some(false)
    } else {
        None
    }
}

/// Parses low-power-mode markers (`lowpowermode ... 1`, `... : On`).
#[must_use]
pub fn parse_pmset_low_power(output: &str) -> bool {
    output.lines().any(|line| {
        let lower = line.to_ascii_lowercase();
        (lower.contains("lowpowermode") || lower.contains("low power mode"))
            && (lower.trim_end().ends_with('1')
                || lower.contains(": on")
                || lower.contains("enabled"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_ac_full_power() {
        let state = PowerState::new();
        assert_eq!(state.snapshot(), PowerSnapshot::default());
        assert_eq!(power_snapshot(), PowerSnapshot::default());
    }

    #[test]
    fn publish_and_snapshot_round_trip() {
        let state = PowerState::new();
        state.publish(true, true);
        let snap = state.snapshot();
        assert!(snap.on_battery && snap.low_power_mode);
        assert_eq!(snap.sleep_count, 0);
    }

    #[test]
    fn sleep_gap_math_threshold_is_strict() {
        assert!(!is_sleep_gap(Duration::from_secs(1)));
        assert!(!is_sleep_gap(SLEEP_GAP_THRESHOLD));
        assert!(is_sleep_gap(SLEEP_GAP_THRESHOLD + Duration::from_millis(1)));
        assert!(is_sleep_gap(Duration::from_secs(3600)));
    }

    #[test]
    fn record_elapsed_counts_only_gaps() {
        let state = PowerState::new();
        assert!(!state.record_elapsed(Duration::from_secs(1)));
        assert!(state.record_elapsed(Duration::from_secs(30)));
        assert!(state.record_elapsed(Duration::from_secs(6)));
        assert_eq!(state.snapshot().sleep_count, 2);
    }

    #[test]
    fn step_records_gap_and_publishes() {
        let state = PowerState::new();
        assert!(state.step(Duration::from_secs(60), true, false));
        let snap = state.snapshot();
        assert!(snap.on_battery && !snap.low_power_mode);
        assert_eq!(snap.sleep_count, 1);
    }

    #[test]
    fn frame_interval_selection() {
        let base = PowerSnapshot::default();
        assert_eq!(recommended_frame_interval(base), FRAME_INTERVAL_NORMAL);
        assert_eq!(
            recommended_frame_interval(PowerSnapshot {
                on_battery: true,
                ..base
            }),
            FRAME_INTERVAL_BATTERY
        );
        assert_eq!(
            recommended_frame_interval(PowerSnapshot {
                low_power_mode: true,
                ..base
            }),
            FRAME_INTERVAL_LOW_POWER
        );
        // Low power wins over battery when both apply.
        assert_eq!(
            recommended_frame_interval(PowerSnapshot {
                on_battery: true,
                low_power_mode: true,
                ..base
            }),
            FRAME_INTERVAL_LOW_POWER
        );
    }

    #[test]
    fn pmset_parsing() {
        assert_eq!(
            parse_pmset_batt("Now drawing from 'Battery Power'"),
            Some(true)
        );
        assert_eq!(parse_pmset_batt("Now drawing from 'AC Power'"), Some(false));
        assert_eq!(parse_pmset_batt(""), None);
        assert!(parse_pmset_low_power("lowpowermode 1"));
        assert!(parse_pmset_low_power("Low power mode: On"));
        assert!(!parse_pmset_low_power("lowpowermode 0"));
        assert!(!parse_pmset_low_power("battery 80%"));
    }

    #[test]
    fn sampling_elapsed_prefers_the_wall_clock_gap() {
        let mono = Instant::now();
        let later = mono + Duration::from_millis(10);
        let wall = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
        let wall_later = wall + Duration::from_secs(30);
        assert_eq!(
            sampling_elapsed(mono, later, wall, wall_later),
            Duration::from_secs(30),
            "a paused monotonic clock is covered by the wall clock"
        );
        assert_eq!(
            sampling_elapsed(mono, later, wall, wall),
            Duration::from_millis(10),
            "the monotonic gap still drives normal sampling"
        );
    }

    #[test]
    fn a_duplicate_start_cannot_reclaim_the_global_slot() {
        let flag = AtomicBool::new(false);
        assert!(claim_slot(&flag));
        assert!(!claim_slot(&flag), "a second start is inert");
        release_slot(&flag);
        assert!(claim_slot(&flag), "stopping the owner frees the slot");
        release_slot(&flag);
    }
}
