//! Dirty bounding regions tracked per frame to skip idle/unchanged pixels.

use rustc_hash::FxHashMap;

use serde::{Deserialize, Serialize};
use zelo_core::Rect;

/// Above this many rects, coalescing switches from the exact insertion
/// scan to the spatial-grid merge (Phase 6: the insertion scan is
/// O(n²) on disjoint sets — 38 ms at 10,000 disjoint rects measured —
/// while typical hover frames dirty one or two rects).
const GRID_THRESHOLD: usize = 64;
/// Grid cell size in logical pixels for the spatial merge.
const CELL: f32 = 64.0;
/// Rects covering more cells than this join the always-scanned list
/// instead of the buckets, so one backdrop-sized rect cannot make
/// every query visit hundreds of cells.
const MAX_CELLS: i64 = 256;
/// Above this many cells, a bucket query scans every live slot
/// instead of visiting mostly-empty cells.
const SCAN_ALL_CELLS: i64 = 4096;

/// Inclusive cell-index range overlapped by `rect`, plus its cell count
/// (saturating, so hostile coordinates classify as oversized, never
/// as a huge loop).
fn cell_range(rect: Rect) -> ((i64, i64), (i64, i64), i64) {
    let cx0 = (rect.x / CELL).floor() as i64;
    let cy0 = (rect.y / CELL).floor() as i64;
    let cx1 = (rect.right() / CELL).floor() as i64;
    let cy1 = (rect.bottom() / CELL).floor() as i64;
    let count = (cx1 - cx0)
        .saturating_add(1)
        .saturating_mul((cy1 - cy0).saturating_add(1));
    ((cx0, cy0), (cx1, cy1), count)
}

/// Reusable scratch for the spatial-grid merge. The merge computes the
/// least fixed point of repeatedly union-ing intersecting rects; that
/// closure is order-independent as a *set* of boxes (property-tested
/// against the insertion scan in `tests`), so candidates may be
/// absorbed in bucket order.
///
/// Each input rect becomes a survivor slot. Absorbing another slot
/// grows the survivor's box, and only the newly covered grid strips
/// are inserted and re-queried — a chain of overlapping rects growing
/// one union across the screen therefore costs O(1) bucket work per
/// rect instead of re-inserting the whole union every step. Any rect
/// intersecting the survivor shares a grid cell with its growth
/// strips (or sits in the always-scanned large list), so bucket
/// queries never miss a merge. Strips are returned and queried even
/// after the survivor moves to the large list: a bucketed rect that
/// only intersects the grown area (e.g. in the notch of the union
/// bounding box) is found through those strip cells, never missed.
#[derive(Debug, Clone, Default)]
struct GridScratch {
    slots: Vec<Option<Rect>>,
    slot_large: Vec<bool>,
    buckets: FxHashMap<(i64, i64), Vec<usize>>,
    seen: Vec<u32>,
    stamp: u32,
    large: Vec<usize>,
    candidates: Vec<usize>,
    bucketed_live: usize,
}

/// Inclusive cell range `(cx0, cy0, cx1, cy1)`; empty when cx0 > cx1.
type CellRange = (i64, i64, i64, i64);

impl GridScratch {
    fn merge(&mut self, rects: &[Rect], out: &mut Vec<Rect>) {
        self.slots.clear();
        self.slot_large.clear();
        self.buckets.clear();
        self.large.clear();
        self.bucketed_live = 0;
        for &rect in rects {
            let index = self.slots.len();
            self.slots.push(Some(rect));
            self.slot_large.push(false);
            let ((cx0, cy0), (cx1, cy1), count) = cell_range(rect);
            if count <= MAX_CELLS {
                self.insert_cells(index, (cx0, cy0, cx1, cy1));
                self.bucketed_live += 1;
            } else {
                self.slot_large[index] = true;
                self.large.push(index);
            }
            // Absorb loop: the first query covers the rect's own cells;
            // later queries only cover the strips the box just grew
            // into (plus the large list, which is always scanned).
            // Candidates accumulate under one generation: a slot noted
            // by the first query may only start intersecting after the
            // box grows into it, without sharing a strip cell.
            let generation = self.next_generation();
            self.candidates.clear();
            let mut strips: [CellRange; 4] = [(0, 0, -1, -1); 4];
            let mut first = true;
            while let Some(current) = self.slots.get(index).copied().flatten() {
                if first {
                    self.gather_box(current, generation);
                } else {
                    self.gather_ranges(&strips, generation);
                }
                first = false;
                let hit = self.candidates.iter().copied().find(|&hit| {
                    hit != index
                        && self
                            .slots
                            .get(hit)
                            .is_some_and(|slot| slot.is_some_and(|rect| rect.intersects(current)))
                });
                let Some(hit) = hit else { break };
                let Some(other) = self.slots.get_mut(hit).and_then(|slot| slot.take()) else {
                    break;
                };
                if !self.slot_large.get(hit).copied().unwrap_or(false) {
                    self.bucketed_live = self.bucketed_live.saturating_sub(1);
                }
                let grown = current.union(other);
                self.slots[index] = Some(grown);
                strips = self.insert_strips(index, current, grown);
            }
        }
        out.clear();
        out.extend(self.slots.iter().filter_map(|slot| *slot));
    }

    fn insert_cells(&mut self, index: usize, range: CellRange) {
        let (cx0, cy0, cx1, cy1) = range;
        for cx in cx0..=cx1 {
            for cy in cy0..=cy1 {
                self.buckets.entry((cx, cy)).or_default().push(index);
            }
        }
    }

    /// Computes the cells `grown` covers that `previous` did not (the
    /// survivor only ever grows, by union), inserts them into the
    /// buckets when the survivor is bucketed, and returns the strip
    /// ranges for re-querying.
    ///
    /// The strips are returned even when the survivor is (or becomes)
    /// large: bucketed rects intersecting only the grown area must
    /// still be found by querying them. A survivor crossing the cell
    /// cap moves to the large list (no bucket insertion), but its
    /// growth strips are still queried on the next absorb round.
    fn insert_strips(&mut self, index: usize, previous: Rect, grown: Rect) -> [CellRange; 4] {
        let ((px0, py0), (px1, py1), _) = cell_range(previous);
        let ((gx0, gy0), (gx1, gy1), count) = cell_range(grown);
        // Left/right strips span the full new height; top/bottom span
        // only the previous width, so strips never overlap.
        let strips: [CellRange; 4] = [
            (gx0, gy0, px0.saturating_sub(1), gy1),
            (px1.saturating_add(1), gy0, gx1, gy1),
            (px0, gy0, px1, py0.saturating_sub(1)),
            (px0, py1.saturating_add(1), px1, gy1),
        ];
        if self.slot_large.get(index).copied().unwrap_or(false) {
            return strips;
        }
        if count > MAX_CELLS {
            self.slot_large[index] = true;
            self.large.push(index);
            self.bucketed_live = self.bucketed_live.saturating_sub(1);
            return strips;
        }
        for &(cx0, cy0, cx1, cy1) in &strips {
            if cx0 <= cx1 && cy0 <= cy1 {
                self.insert_cells(index, (cx0, cy0, cx1, cy1));
            }
        }
        strips
    }

    fn next_generation(&mut self) -> u32 {
        self.stamp = self.stamp.wrapping_add(1);
        if self.stamp == 0 {
            self.seen.iter_mut().for_each(|seen| *seen = 0);
            self.stamp = 1;
        }
        if self.seen.len() < self.slots.len() {
            self.seen.resize(self.slots.len(), 0);
        }
        self.stamp
    }

    /// Notes every live slot sharing a cell with `current` (or all
    /// live slots for an absurdly oversized query), plus the large
    /// list. Absorbed slots leave stale bucket entries; visited
    /// buckets are compacted so stale visits stay amortized O(1) per
    /// entry ever inserted.
    fn gather_box(&mut self, current: Rect, generation: u32) {
        let ((cx0, cy0), (cx1, cy1), count) = cell_range(current);
        if count > SCAN_ALL_CELLS {
            for index in 0..self.slots.len() {
                note_candidate(
                    &self.slots,
                    &mut self.seen,
                    &mut self.candidates,
                    index,
                    generation,
                );
            }
            return;
        }
        if self.bucketed_live > 0 {
            self.gather_cells((cx0, cy0, cx1, cy1), generation);
        }
        self.gather_large(generation);
    }

    /// Re-query after growth: candidates can only newly appear in the
    /// strips just grown into (or the large list). This runs for every
    /// survivor, including ones that moved to the large list when
    /// they grew — their strips are still queried here, so bucketed
    /// rects intersecting only the grown area are never missed. A
    /// strip total over [`SCAN_ALL_CELLS`] scans every live slot
    /// instead of visiting mostly-empty cells.
    fn gather_ranges(&mut self, strips: &[CellRange; 4], generation: u32) {
        let mut total: i64 = 0;
        for &(cx0, cy0, cx1, cy1) in strips {
            if cx0 <= cx1 && cy0 <= cy1 {
                total = total.saturating_add(
                    (cx1 - cx0)
                        .saturating_add(1)
                        .saturating_mul((cy1 - cy0).saturating_add(1)),
                );
            }
        }
        if total > SCAN_ALL_CELLS {
            for index in 0..self.slots.len() {
                note_candidate(
                    &self.slots,
                    &mut self.seen,
                    &mut self.candidates,
                    index,
                    generation,
                );
            }
            return;
        }
        if self.bucketed_live > 0 {
            for &(cx0, cy0, cx1, cy1) in strips {
                if cx0 <= cx1 && cy0 <= cy1 {
                    self.gather_cells((cx0, cy0, cx1, cy1), generation);
                }
            }
        }
        self.gather_large(generation);
    }

    fn gather_cells(&mut self, range: CellRange, generation: u32) {
        let (cx0, cy0, cx1, cy1) = range;
        for cx in cx0..=cx1 {
            for cy in cy0..=cy1 {
                if let Some(bucket) = self.buckets.get_mut(&(cx, cy)) {
                    bucket
                        .retain(|&index| self.slots.get(index).is_some_and(|slot| slot.is_some()));
                    for &index in bucket.iter() {
                        note_candidate(
                            &self.slots,
                            &mut self.seen,
                            &mut self.candidates,
                            index,
                            generation,
                        );
                    }
                }
            }
        }
    }

    fn gather_large(&mut self, generation: u32) {
        self.large
            .retain(|&index| self.slots.get(index).is_some_and(|slot| slot.is_some()));
        let mut pos = 0;
        while pos < self.large.len() {
            let index = self.large[pos];
            note_candidate(
                &self.slots,
                &mut self.seen,
                &mut self.candidates,
                index,
                generation,
            );
            pos += 1;
        }
    }
}

fn note_candidate(
    slots: &[Option<Rect>],
    seen: &mut [u32],
    candidates: &mut Vec<usize>,
    index: usize,
    generation: u32,
) {
    if slots.get(index).is_some_and(|slot| slot.is_some())
        && seen.get(index).copied().unwrap_or(0) != generation
    {
        if let Some(seen_slot) = seen.get_mut(index) {
            *seen_slot = generation;
        }
        candidates.push(index);
    }
}

/// Dirty bounding regions tracked per frame to skip idle/unchanged pixels.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DirtyRegions {
    rects: Vec<Rect>,
    /// Reusable merge buffer, so coalescing never allocates during a frame.
    #[serde(skip)]
    scratch: Vec<Rect>,
    /// Reusable spatial-grid scratch for large coalesces.
    #[serde(skip)]
    grid: GridScratch,
}

impl PartialEq for DirtyRegions {
    fn eq(&self, other: &Self) -> bool {
        self.rects == other.rects
    }
}

impl DirtyRegions {
    #[must_use]
    pub fn new() -> Self {
        Self {
            rects: Vec::new(),
            scratch: Vec::new(),
            grid: GridScratch::default(),
        }
    }

    pub fn push(&mut self, rect: Rect) {
        if !rect.is_empty() {
            self.rects.push(rect);
        }
    }

    pub fn clear(&mut self) {
        self.rects.clear();
    }

    /// Capacity of the tracked rect buffer (a reallocation shows up here).
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.rects.capacity()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rects.is_empty()
    }

    /// Number of tracked dirty rects after coalescing.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rects.len()
    }

    /// Merges overlapping rects so a frame repaints as few regions as possible.
    ///
    /// Small sets use the insertion scan into a reusable buffer; large
    /// sets use the spatial-grid merge (see [`GridScratch`]), whose
    /// result is the same closure as a set of boxes. Either way a
    /// dirty frame allocates nothing once the buffers have grown to
    /// the frame's working set.
    pub fn coalesce(&mut self) {
        if self.rects.len() <= 1 {
            return;
        }
        if self.rects.len() > GRID_THRESHOLD {
            self.grid.merge(&self.rects, &mut self.scratch);
            std::mem::swap(&mut self.rects, &mut self.scratch);
            return;
        }
        let mut merged = std::mem::take(&mut self.scratch);
        merged.clear();
        for rect in self.rects.drain(..) {
            absorb_insertion(&mut merged, rect);
        }
        // Hand the merged regions back and keep the drained buffer as next
        // frame's scratch, so the two vectors alternate without allocating.
        self.scratch = std::mem::take(&mut self.rects);
        self.rects = merged;
    }

    #[must_use]
    pub fn as_slice(&self) -> &[Rect] {
        &self.rects
    }

    /// Writes the coalesced (disjoint) merge of the tracked rects into a
    /// caller-owned scratch buffer, for renderers that repaint region by
    /// region. `out` is cleared first; its capacity is retained, so a
    /// steady-state renderer allocates nothing here for small sets.
    /// Large sets (over [`GRID_THRESHOLD`] rects) merge through a
    /// one-shot spatial grid whose scratch is proportional to the rect
    /// count, instead of the quadratic insertion scan.
    pub fn merged_into(&self, out: &mut Vec<Rect>) {
        out.clear();
        if self.rects.len() > GRID_THRESHOLD {
            let mut grid = GridScratch::default();
            grid.merge(&self.rects, out);
            return;
        }
        for &rect in &self.rects {
            absorb_insertion(out, rect);
        }
    }

    #[must_use]
    pub fn bounding_rect(&self) -> Rect {
        self.rects.iter().copied().fold(Rect::ZERO, Rect::union)
    }
}

/// The original insertion merge for one rect: absorb every intersecting
/// box in `merged` (restarting the scan after each union), then push.
fn absorb_insertion(merged: &mut Vec<Rect>, rect: Rect) {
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
