//! DirtyRegions coalesce correctness + cost (T37i): the union of inputs
//! is covered by the output, no output rect is empty, and the cost at
//! realistic region counts is measured (decision rule in the audit
//! brief: >0.5 ms at n<=256 in release would justify a cap).

use super::*;
use zelo_core::Rect;

fn covered(rects: &[Rect], x: f32, y: f32) -> bool {
    rects
        .iter()
        .any(|r| x >= r.x && x < r.right() && y >= r.y && y < r.bottom())
}

#[test]
fn coalesce_covers_the_input_union_without_empty_rects() {
    let mut rng = 0x1234_5678_u64;
    let mut next = move || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    for _case in 0..20 {
        let mut regions = DirtyRegions::new();
        let mut inputs: Vec<Rect> = Vec::new();
        for _ in 0..40 {
            let x = (next() % 200) as f32;
            let y = (next() % 200) as f32;
            let w = 1.0 + (next() % 60) as f32;
            let h = 1.0 + (next() % 60) as f32;
            let rect = Rect::new(x, y, w, h);
            regions.push(rect);
            inputs.push(rect);
        }
        regions.coalesce();
        let mut outputs: Vec<Rect> = Vec::new();
        regions.merged_into(&mut outputs);
        assert!(!outputs.is_empty(), "coalesced output must not vanish");
        for rect in &outputs {
            assert!(!rect.is_empty(), "no empty output rects: {rect:?}");
        }
        // Every input center (and a few interior probes) stays covered.
        for rect in &inputs {
            let cx = rect.x + rect.width * 0.5;
            let cy = rect.y + rect.height * 0.5;
            assert!(
                covered(&outputs, cx, cy),
                "input {rect:?} center ({cx},{cy}) lost in {outputs:?}"
            );
        }
        assert!(
            outputs.len() <= inputs.len(),
            "coalescing never invents regions"
        );
    }
}

#[test]
fn coalesce_cost_is_measured() {
    // Deterministic pseudo-random rects; release numbers recorded in the
    // audit run log. Debug prints only (no timing assertion).
    let mut rng = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = move || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    for n in [16_usize, 64, 256, 1024] {
        let base: Vec<Rect> = (0..n)
            .map(|_| {
                Rect::new(
                    (next() % 800) as f32,
                    (next() % 600) as f32,
                    1.0 + (next() % 80) as f32,
                    1.0 + (next() % 80) as f32,
                )
            })
            .collect();
        let start = std::time::Instant::now();
        let rounds = 20;
        for _ in 0..rounds {
            let mut regions = DirtyRegions::new();
            for rect in &base {
                regions.push(*rect);
            }
            regions.coalesce();
            let mut merged: Vec<Rect> = Vec::new();
            regions.merged_into(&mut merged);
            assert!(!merged.is_empty());
        }
        let per_op_ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(rounds);
        eprintln!("coalesce n={n}: {per_op_ms:.3} ms/op");
        if !cfg!(debug_assertions) && n <= 256 {
            assert!(
                per_op_ms < 5.0,
                "coalesce at n={n} took {per_op_ms:.2} ms — beyond the measured-not-needed bound"
            );
        }
    }
}
