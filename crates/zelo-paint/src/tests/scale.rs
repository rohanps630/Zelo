//! Phase 6 scale tests for paint emission: gradient-stop resampling
//! (V6-27) and spatial-grid dirty coalescing. Extracted from
//! `tests/mod.rs` for the per-file size ratchet.

use zelo_core::{Color, Rect};

use super::*;
use crate::{DirtyRegions, PaintCommand};

/// More than MAX_GRADIENT_STOPS stops resample uniformly to the cap,
/// preserving both endpoints (V6-27): truncation used to drop the
/// final colour of a directly constructed stops vector.
#[test]
fn many_stops_resample_preserving_both_endpoints() {
    use zelo_core::{GradientStop, LinearGradient};

    let first = Color::rgb(200, 30, 30);
    let last_colour = Color::rgb(30, 30, 220);
    let mut stops = Vec::with_capacity(40);
    for index in 0..40_usize {
        let offset = index as f32 / 39.0;
        let colour = match index {
            0 => first,
            39 => last_colour,
            _ => Color::rgb((index * 5) as u8, 90, 120),
        };
        stops.push(GradientStop::new(offset, colour));
    }
    let gradient = LinearGradient {
        angle_degrees: 90.0,
        stops: stops.into_iter().collect(),
    };

    let mut paint = PaintArena::new();
    let mut list = paint.begin_frame(1.0);
    list.push_linear_gradient(Rect::new(0.0, 0.0, 100.0, 100.0), 0.0, &gradient);

    let emitted = list.commands().iter().find_map(|command| match command {
        PaintCommand::LinearGradient { stops, .. } => Some(*stops),
        _ => None,
    });
    assert!(
        emitted.is_some(),
        "the gradient command is emitted: {:?}",
        list.commands()
    );
    let emitted = emitted.unwrap_or_default();
    assert_eq!(
        emitted.len(),
        MAX_GRADIENT_STOPS,
        "resampled to the rasterizer cap"
    );
    assert_eq!(emitted.first().map(|stop| stop.color), Some(first));
    assert_eq!(emitted.first().map(|stop| stop.offset), Some(0.0));
    assert_eq!(
        emitted.last().map(|stop| stop.color),
        Some(last_colour),
        "the true end colour survives resampling"
    );
    assert_eq!(emitted.last().map(|stop| stop.offset), Some(1.0));
    assert!(
        emitted
            .windows(2)
            .all(|pair| pair[1].offset > pair[0].offset),
        "resampled offsets strictly increase: {emitted:?}"
    );
}

/// Reference insertion merge (the pre-grid algorithm), used to prove
/// the spatial-grid coalesce computes the same closure as a set.
fn reference_merge(rects: &[Rect]) -> Vec<Rect> {
    let mut merged: Vec<Rect> = Vec::new();
    for &rect in rects {
        let mut current = rect;
        let mut index = 0;
        while index < merged.len() {
            if let Some(other) = merged.get(index).copied()
                && other.intersects(current)
            {
                current = other.union(current);
                let _ = merged.swap_remove(index);
                index = 0;
                continue;
            }
            index += 1;
        }
        merged.push(current);
    }
    merged
}

fn sorted_keys(rects: &[Rect]) -> Vec<(u32, u32, u32, u32)> {
    let mut keys: Vec<(u32, u32, u32, u32)> = rects
        .iter()
        .map(|rect| {
            (
                rect.x.to_bits(),
                rect.y.to_bits(),
                rect.width.to_bits(),
                rect.height.to_bits(),
            )
        })
        .collect();
    keys.sort_unstable();
    keys
}

/// The grid coalesce (large sets) must produce exactly the insertion
/// scan's closure on bridging-prone random rects (Phase 6).
#[test]
fn grid_coalesce_matches_the_insertion_scan() {
    // Deterministic LCG; small integer rects maximise overlap bridging,
    // with occasional oversized rects for the always-scanned list.
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = move || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as u32
    };
    for _trial in 0..40_u32 {
        let mut rects = Vec::with_capacity(200);
        for _ in 0..200 {
            let x = (next() % 400) as f32;
            let y = (next() % 400) as f32;
            let (w, h) = if next() % 16 == 0 {
                (1500.0, 1500.0)
            } else {
                (1.0 + (next() % 180) as f32, 1.0 + (next() % 180) as f32)
            };
            rects.push(Rect::new(x, y, w, h));
        }
        let expected = reference_merge(&rects);

        let mut dirty = DirtyRegions::new();
        for &rect in &rects {
            dirty.push(rect);
        }
        dirty.coalesce();
        assert_eq!(
            sorted_keys(dirty.as_slice()),
            sorted_keys(&expected),
            "coalesce closure matches the insertion scan"
        );

        let mut out = Vec::new();
        let mut raw = DirtyRegions::new();
        for &rect in &rects {
            raw.push(rect);
        }
        raw.merged_into(&mut out);
        assert_eq!(
            sorted_keys(&out),
            sorted_keys(&expected),
            "merged_into closure matches the insertion scan"
        );
    }
}

/// Oversized rects live in the always-scanned list; a small rect
/// inside (or crossing) one must still merge into it (Phase 6).
#[test]
fn oversized_rects_merge_via_the_large_list() {
    let mut dirty = DirtyRegions::new();
    dirty.push(Rect::new(0.0, 0.0, 2000.0, 2000.0));
    dirty.push(Rect::new(100.0, 100.0, 50.0, 50.0));
    dirty.push(Rect::new(1990.0, 100.0, 50.0, 50.0));
    dirty.push(Rect::new(5000.0, 5000.0, 10.0, 10.0));
    // Pad past the grid threshold with disjoint rects.
    for index in 0..70_usize {
        dirty.push(Rect::new(10_000.0 + (index * 20) as f32, 0.0, 10.0, 10.0));
    }
    dirty.coalesce();
    let regions = dirty.as_slice();
    assert_eq!(regions.len(), 72, "backdrop union + far rect + padding");
    assert!(
        regions.contains(&Rect::new(0.0, 0.0, 2040.0, 2000.0)),
        "the crossing rect grows the backdrop: {regions:?}"
    );
    assert!(
        regions.contains(&Rect::new(5000.0, 5000.0, 10.0, 10.0)),
        "the far rect stays separate: {regions:?}"
    );
}

/// Regression (review of Phase 6): a bucketed survivor grows past the
/// cell cap by absorbing a large slot, moves to the large list, and
/// must still absorb a bucketed rect that only intersects the grown
/// bounding box (sitting in the notch, intersecting neither operand).
/// The pre-fix grid returned no strips after the large transition, so
/// the notch rect was never queried and survived as its own region.
#[test]
fn large_survivor_absorbs_bucketed_rect_in_grown_area() {
    let notch = Rect::new(1500.0, 0.0, 100.0, 100.0);
    let big = Rect::new(300.0, 300.0, 1660.0, 860.0);
    let seed = Rect::new(0.0, 0.0, 600.0, 600.0);
    let union = Rect::new(0.0, 0.0, 1960.0, 1160.0);
    assert!(!notch.intersects(seed) && !notch.intersects(big));
    assert!(notch.intersects(union));

    let build = |dirty: &mut DirtyRegions| {
        // Pad past the grid threshold with disjoint rects.
        for index in 0..70_usize {
            dirty.push(Rect::new(10_000.0 + (index * 20) as f32, 0.0, 10.0, 10.0));
        }
        // Order matters: the notch rect is bucketed first, the large
        // slot second, and the seed survivor last (absorbing the large
        // slot grows it past the cell cap in one step).
        dirty.push(notch);
        dirty.push(big);
        dirty.push(seed);
    };

    let mut dirty = DirtyRegions::new();
    build(&mut dirty);
    dirty.coalesce();
    let regions = dirty.as_slice();
    assert_eq!(
        regions.len(),
        71,
        "grown union + padding, notch absorbed: {regions:?}"
    );
    assert!(
        regions.contains(&union),
        "the grown union is one region: {regions:?}"
    );
    assert!(
        !regions.contains(&notch),
        "the notch rect must not survive on its own: {regions:?}"
    );

    let mut raw = DirtyRegions::new();
    build(&mut raw);
    let mut out = Vec::new();
    raw.merged_into(&mut out);
    assert_eq!(out.len(), 71, "merged_into absorbs the notch too");
    assert!(out.contains(&union), "merged_into union: {out:?}");
    assert!(!out.contains(&notch), "merged_into notch absorbed: {out:?}");
}

/// Deterministic fuzz against the insertion scan (generator and seed
/// from the Phase 6 review repro): 300 rects per trial in a 600px
/// field, 1 in 20 oversized. Caught the large-survivor strip bug.
#[test]
fn grid_fuzz_matches_the_insertion_scan() {
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = move || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as u32
    };
    for _trial in 0..500_u32 {
        let mut rects = Vec::with_capacity(300);
        for _ in 0..300 {
            let x = (next() % 600) as f32;
            let y = (next() % 600) as f32;
            let (w, h) = if next() % 20 == 0 {
                (1500.0, 1500.0)
            } else {
                (1.0 + (next() % 200) as f32, 1.0 + (next() % 200) as f32)
            };
            rects.push(Rect::new(x, y, w, h));
        }
        let expected = reference_merge(&rects);

        let mut dirty = DirtyRegions::new();
        for &rect in &rects {
            dirty.push(rect);
        }
        dirty.coalesce();
        assert_eq!(
            sorted_keys(dirty.as_slice()),
            sorted_keys(&expected),
            "coalesce closure matches the insertion scan (fuzz)"
        );

        let mut out = Vec::new();
        let mut raw = DirtyRegions::new();
        for &rect in &rects {
            raw.push(rect);
        }
        raw.merged_into(&mut out);
        assert_eq!(
            sorted_keys(&out),
            sorted_keys(&expected),
            "merged_into closure matches the insertion scan (fuzz)"
        );
    }
}
