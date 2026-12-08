//! Deterministic scroll fuzz: `NaN`, infinite, and negative deltas stay clamped.
//!
//! A seeded xorshift64\* PRNG drives `ScrollState` and `VirtualList` with the
//! deltas a real trackpad, momentum fling, and resize can produce. The offset
//! must always stay finite and inside `0..=max_scroll`, and the mounted range
//! must always stay ordered and inside the row count.

use zelo_kit::{ScrollState, VirtualList};

struct Rng(u64);

impl Rng {
    const fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }

    fn delta(&mut self) -> f32 {
        [
            0.0,
            1.0,
            -1.0,
            240.0,
            -240.0,
            1.0e9,
            -1.0e9,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ][self.below(10)]
    }
}

const SEEDS: [u64; 4] = [
    0x9E37_79B9_7F4A_7C15,
    0x0DDB_1A5E_D312_9A0B,
    0x1234_5678_9ABC_DEF1,
    0x2545_F491_4F6C_DD1D,
];

#[test]
fn scroll_state_never_escapes_its_range() {
    for seed in SEEDS {
        let mut rng = Rng::new(seed);
        let mut state = ScrollState::new(2_000.0).with_viewport(300.0);
        for _ in 0..400 {
            match rng.below(4) {
                0 => {
                    let _ = state.scroll_by(rng.delta());
                }
                1 => {
                    let _ = state.scroll_to(rng.delta());
                }
                2 => state.set_content_height(rng.delta()),
                _ => state.set_viewport_height(rng.delta()),
            }
            assert!(state.offset().is_finite(), "offset is finite");
            assert!(state.offset() >= 0.0, "offset is past the top");
            assert!(
                state.offset() <= state.max_scroll(),
                "offset is past the end: {} > {}",
                state.offset(),
                state.max_scroll()
            );
            assert!((0.0..=1.0).contains(&state.progress()), "progress is 0..=1");
        }
    }
}

#[test]
fn virtual_list_never_mounts_outside_the_row_count() {
    for seed in SEEDS {
        let mut rng = Rng::new(seed);
        let mut list = VirtualList::new(10_000, 24.0).with_overscan(rng.below(4));
        list.set_viewport_height(400.0);
        for _ in 0..400 {
            match rng.below(5) {
                0 => list.scroll_by(rng.delta()),
                1 => list.scroll_to_offset(rng.delta()),
                2 => list.scroll_to_index(rng.below(10_000)),
                3 => list.wheel(rng.delta()),
                _ => list.scroll_pages(rng.delta()),
            }
            let range = list.visible_range();
            assert!(range.start <= range.end, "range is ordered: {range:?}");
            assert!(range.end <= 10_000, "range is inside the rows: {range:?}");
            assert!(range.len() <= 64, "range stays viewport-sized: {range:?}");
            assert!(list.offset().is_finite() && list.offset() >= 0.0);
            assert!(list.offset() <= list.max_scroll());
            assert!(list.lead_offset().is_finite());
            assert!(list.trailing_height().is_finite() && list.trailing_height() >= 0.0);
        }
    }
}
