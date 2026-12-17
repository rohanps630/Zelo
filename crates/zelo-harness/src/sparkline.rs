//! Fixed-size frame-time ring for dev overlays and budget checks.
//!
//! [`FrameRing`] is a `[f32; 120]` ring with zero heap allocation: pushing
//! a frame time overwrites the oldest sample once full. Percentiles copy
//! the live samples into a stack array and sort that copy, so queries
//! never mutate the ring and never allocate.

/// Number of frame-time samples retained.
pub const FRAME_RING_CAPACITY: usize = 120;

/// Fixed ring of the most recent frame times (milliseconds).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameRing {
    samples: [f32; FRAME_RING_CAPACITY],
    /// Slot the next push writes to.
    next: usize,
    /// Samples stored so far, capped at capacity.
    len: usize,
}

impl Default for FrameRing {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameRing {
    /// Empty ring.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            samples: [0.0; FRAME_RING_CAPACITY],
            next: 0,
            len: 0,
        }
    }

    /// Retained capacity (always [`FRAME_RING_CAPACITY`]).
    #[must_use]
    pub const fn capacity(&self) -> usize {
        FRAME_RING_CAPACITY
    }

    /// Number of samples currently stored.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// True when nothing has been pushed (or after [`Self::clear`]).
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Drops every sample; the next push starts a fresh timeline.
    pub fn clear(&mut self) {
        self.samples = [0.0; FRAME_RING_CAPACITY];
        self.next = 0;
        self.len = 0;
    }

    /// Records one frame time in milliseconds. Negative and non-finite
    /// inputs are sanitized to `0.0` so a bad probe cannot poison stats.
    pub fn push(&mut self, frame_ms: f32) {
        let value = if frame_ms.is_finite() && frame_ms > 0.0 {
            frame_ms
        } else {
            0.0
        };
        self.samples[self.next] = value;
        self.next = (self.next + 1) % FRAME_RING_CAPACITY;
        if self.len < FRAME_RING_CAPACITY {
            self.len += 1;
        }
    }

    /// Most recently pushed sample, if any.
    #[must_use]
    pub fn latest(&self) -> Option<f32> {
        if self.len == 0 {
            None
        } else {
            Some(self.samples[(self.next + FRAME_RING_CAPACITY - 1) % FRAME_RING_CAPACITY])
        }
    }

    /// Copies live samples oldest-first into `out`, returning how many.
    /// `out` may be smaller than the ring; only the newest `out.len()`
    /// samples then land in it (still oldest-first).
    pub fn snapshot(&self, out: &mut [f32; FRAME_RING_CAPACITY]) -> usize {
        let count = self.len.min(FRAME_RING_CAPACITY);
        let start = (self.next + FRAME_RING_CAPACITY - count) % FRAME_RING_CAPACITY;
        for (index, slot) in out.iter_mut().enumerate().take(count) {
            *slot = self.samples[(start + index) % FRAME_RING_CAPACITY];
        }
        count
    }

    /// Largest retained sample, or `0.0` when empty.
    #[must_use]
    pub fn max(&self) -> f32 {
        let mut best = 0.0f32;
        for value in self.live() {
            if value > best {
                best = value;
            }
        }
        best
    }

    /// Mean retained sample, or `0.0` when empty.
    #[must_use]
    pub fn mean(&self) -> f32 {
        if self.len == 0 {
            return 0.0;
        }
        let mut total = 0.0f32;
        for value in self.live() {
            total += value;
        }
        total / self.len as f32
    }

    /// Nearest-rank percentile (`0.0..=100.0`, clamped): the smallest
    /// sample such that at least that share of samples is `<=` it.
    /// Returns `0.0` when empty.
    #[must_use]
    pub fn percentile(&self, pct: f32) -> f32 {
        if self.len == 0 {
            return 0.0;
        }
        let mut sorted = [0.0f32; FRAME_RING_CAPACITY];
        let count = self.snapshot(&mut sorted);
        sorted[..count].sort_by(f32::total_cmp);
        let share = if pct.is_finite() {
            pct.clamp(0.0, 100.0)
        } else {
            0.0
        };
        // Nearest rank in 1..=count (p0/p100 clamp to the extremes).
        let rank = ((share / 100.0) * count as f32).ceil() as usize;
        let index = rank.clamp(1, count) - 1;
        sorted[index]
    }

    /// Median retained frame time.
    #[must_use]
    pub fn p50(&self) -> f32 {
        self.percentile(50.0)
    }

    /// 95th-percentile retained frame time.
    #[must_use]
    pub fn p95(&self) -> f32 {
        self.percentile(95.0)
    }

    /// Normalized bar heights (`0.0..=1.0`) for a frame budget, written
    /// oldest-first into `out`; returns the sample count written.
    /// A non-positive or non-finite budget normalizes by the ring max
    /// (all-zero ring yields all-zero bars).
    pub fn bar_heights(&self, budget_ms: f32, out: &mut [f32; FRAME_RING_CAPACITY]) -> usize {
        let scale = if budget_ms.is_finite() && budget_ms > 0.0 {
            budget_ms
        } else {
            self.max()
        };
        let mut raw = [0.0f32; FRAME_RING_CAPACITY];
        let count = self.snapshot(&mut raw);
        for (index, slot) in out.iter_mut().enumerate().take(count) {
            *slot = 0.0;
            if scale > 0.0 {
                *slot = (raw[index] / scale).clamp(0.0, 1.0);
            }
        }
        count
    }

    /// One-line text sparkline of the newest `max_chars` samples
    /// (oldest-first), each bar normalized by `budget_ms` (see
    /// [`Self::bar_heights`]) and drawn with a block ramp. Empty ring
    /// yields an empty string; `max_chars == 0` draws nothing.
    #[must_use]
    pub fn sparkline(&self, budget_ms: f32, max_chars: usize) -> String {
        const RAMP: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
        if max_chars == 0 || self.len == 0 {
            return String::new();
        }
        let mut bars = [0.0f32; FRAME_RING_CAPACITY];
        let count = self.bar_heights(budget_ms, &mut bars);
        let skip = count.saturating_sub(max_chars);
        let mut out = String::with_capacity((count - skip) * RAMP[0].len_utf8());
        for value in &bars[skip..count] {
            let index = (value * (RAMP.len() - 1) as f32).round() as usize;
            out.push(RAMP[index.min(RAMP.len() - 1)]);
        }
        out
    }

    /// Iterates live sample slots in storage order (internal stats).
    fn live(&self) -> impl Iterator<Item = f32> + '_ {
        let start = (self.next + FRAME_RING_CAPACITY - self.len) % FRAME_RING_CAPACITY;
        (0..self.len).map(move |index| self.samples[(start + index) % FRAME_RING_CAPACITY])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring_of(values: &[f32]) -> FrameRing {
        let mut ring = FrameRing::new();
        for value in values {
            ring.push(*value);
        }
        ring
    }

    #[test]
    fn empty_ring_stats_are_zero() {
        let ring = FrameRing::new();
        assert!(ring.is_empty());
        assert_eq!(ring.len(), 0);
        assert_eq!(ring.latest(), None);
        assert_eq!(ring.max(), 0.0);
        assert_eq!(ring.mean(), 0.0);
        assert_eq!(ring.p50(), 0.0);
        assert_eq!(ring.p95(), 0.0);
        let mut out = [9.0f32; FRAME_RING_CAPACITY];
        assert_eq!(ring.bar_heights(16.0, &mut out), 0);
    }

    #[test]
    fn push_sanitizes_and_tracks_latest() {
        let mut ring = FrameRing::new();
        ring.push(16.0);
        ring.push(-3.0);
        ring.push(f32::NAN);
        ring.push(f32::INFINITY);
        assert_eq!(ring.len(), 4);
        assert_eq!(ring.latest(), Some(0.0));
        assert_eq!(ring.max(), 16.0);
    }

    #[test]
    fn wrap_around_keeps_newest_oldest_first() {
        let mut ring = FrameRing::new();
        for index in 0..(FRAME_RING_CAPACITY + 5) {
            ring.push(index as f32);
        }
        assert_eq!(ring.len(), FRAME_RING_CAPACITY);
        assert_eq!(ring.latest(), Some((FRAME_RING_CAPACITY + 4) as f32));
        let mut out = [0.0f32; FRAME_RING_CAPACITY];
        let count = ring.snapshot(&mut out);
        assert_eq!(count, FRAME_RING_CAPACITY);
        assert_eq!(out[0], 5.0);
        assert_eq!(
            out[FRAME_RING_CAPACITY - 1],
            (FRAME_RING_CAPACITY + 4) as f32
        );
    }

    #[test]
    fn percentile_math_nearest_rank() {
        // Sorted: 10,20,...,100 — p50 is the 5th rank, p95 the 10th.
        let ring = ring_of(&[100.0, 10.0, 60.0, 20.0, 90.0, 30.0, 80.0, 40.0, 70.0, 50.0]);
        assert_eq!(ring.p50(), 50.0);
        assert_eq!(ring.p95(), 100.0);
        assert_eq!(ring.percentile(0.0), 10.0);
        assert_eq!(ring.percentile(100.0), 100.0);
        assert_eq!(ring.percentile(250.0), 100.0);
        assert_eq!(ring.max(), 100.0);
        assert_eq!(ring.mean(), 55.0);
    }

    #[test]
    fn bar_heights_clamp_to_budget() {
        let ring = ring_of(&[8.0, 16.0, 32.0, 48.0]);
        let mut out = [0.0f32; FRAME_RING_CAPACITY];
        assert_eq!(ring.bar_heights(16.0, &mut out), 4);
        assert_eq!(out[..4], [0.5, 1.0, 1.0, 1.0]);
        // Zero budget normalizes by ring max instead of dividing by zero.
        assert_eq!(ring.bar_heights(0.0, &mut out), 4);
        assert_eq!(out[..4], [8.0 / 48.0, 16.0 / 48.0, 32.0 / 48.0, 1.0]);
    }

    #[test]
    fn sparkline_renders_ramp_and_clamps_width() {
        let ring = ring_of(&[0.0, 8.0, 16.0, 32.0]);
        assert_eq!(ring.sparkline(16.0, 60), "▁▅██");
        assert_eq!(ring.sparkline(16.0, 2), "██", "newest samples win");
        assert_eq!(ring.sparkline(16.0, 0), "");
        assert_eq!(FrameRing::new().sparkline(16.0, 60), "");
        // Zero budget normalizes by ring max, so the max bar is full height.
        assert!(ring.sparkline(0.0, 60).ends_with('█'));
    }

    #[test]
    fn clear_resets_ring() {
        let mut ring = ring_of(&[1.0, 2.0]);
        ring.clear();
        assert!(ring.is_empty());
        ring.push(3.0);
        assert_eq!(ring.latest(), Some(3.0));
        assert_eq!(ring.len(), 1);
    }
}
