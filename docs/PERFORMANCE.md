# Performance — measured scaling curve and the rebuild decision (Phase 6)

> Status: ADR, accepted for Phase 6 (2026-12-11). Every number below names
> its command, profile, DPR, sample count and machine. No number here is
> carried over from an older run without saying so.

Machine for all Phase 6 measurements unless stated otherwise: Apple M4
(arm64), macOS Darwin 25.6.0, rustc 1.100.1 (pinned), release profile.
Headless harness path (`zelo_harness::Agent` over the real `Runtime` and
CPU renderer); no window presentation is included.

Commands:

```bash
cargo run --release -p zelo-cli -- bench --json          # 5 runs, median below
cargo test --release -p zelo --test perf_scale -- --nocapture
# grid rows: 1.0 DPR, 400x800 logical, median of 15 hover frames per run,
# median of 5 runs below
```

## Decision

**Keep the full rebuild (option a) and fix the quadratic that made it
slow.** No memoization layer, no `Cx` memo seam and no component-local
state system is added in Phase 6. Profiling showed the 10k rebuild cost
was not the rebuild model itself but one quadratic validation pass in
`zelo_core::Arena::reorder_children`: a linear `contains` duplicate scan
over every parent's child order, run on every rebuild before the
"order unchanged" early return. Making that scan hash-based for wide
orders (same errors, same no-op semantics) brings the 10k rebuild-path
hover frame from ~20 ms to ~6.7 ms — inside the 16.6 ms (60 fps) target —
with no public API change and no new state model.

The remaining rebuild cost at 10k splits (median of 5 runs, see below)
as: view construction ~0.7 ms, `into_plan` ~2.4 ms, reconcile + plan
drop ~2.8 ms, layout/paint/raster ~1 ms. `into_plan` and reconcile's
per-parent hash maps are the next candidates if larger interactive
trees ever need them; neither is optimised speculatively now.

## Measured scaling curve

Grid: a column of N `button` rows, 20 px each, 400x800 viewport at
1.0 DPR. Declarative = `hover_bg` styles, the view never reads
interaction state (hover repaints one row, no rebuild). Rebuild = the
view reads `cx.hovered_label()` (every hover rebuilds the whole tree).
Nodes = root + N rows.

| Nodes | Declarative hover | Rebuild hover (pre-fix) | Rebuild hover (Phase 6) |
|---:|---:|---:|---:|
| 1,001 | 0.098 ms | 0.62 ms | 0.50 ms |
| 2,001 | 0.180 ms | 1.49 ms | 0.96 ms |
| 5,001 | 0.430 ms | 6.71 ms | 3.63 ms |
| 10,001 | 0.921 ms | 20.0 ms | 6.74 ms |
| 20,001 | 1.928 ms | 64.7 ms | 12.06 ms |

Post-fix column: median of 5 runs of `perf_scale` (each run a median of
15 alternating hover frames). Pre-fix column: the same probe before the
`reorder_children` change (single run, 2026-12-11; the audit's release
probe measured 19.13 ms at 10k, consistent). `zelo bench` independently
reports the 1k/10k rows (median of 9 frames per run): 1k declarative
0.096 ms / rebuild 0.468 ms; 10k declarative 0.880 ms / rebuild
5.449 ms; 10,001 nodes. The two harnesses differ only in sample count.

Phase 6 targets (M4, release, 5-run median) against the post-fix curve:

| Target | Measured | Verdict |
|---|---|---|
| Declarative hover at 10k ≤ 1 ms | 0.92 ms (`perf_scale`), 0.88 ms (`bench`) | met |
| Rebuild hover at 5k ≤ 8 ms | 3.63 ms | met |
| Rebuild hover at 10k ≤ 16.6 ms | 6.74 ms | met |
| 4k rebuild ≤ 12 ms | covered by the 5k row and the standing `perf_budgets` 4k budget (12 ms, release) | met |
| 100k-row scroll ≤ 6 ms | 0.85 ms (`bench`, median of 5; 41 mounted nodes) | met |
| Idle ≤ 3 µs | 0.82 µs (`bench`, median of 5 runs of 100-frame means) | met |

At 10k the other rebuild triggers cost the same path: toggle (a text
event re-selecting a row) 6.62 ms median frame / 5.92 ms rebuild-only;
typing one character into a label above the grid 9.98 ms median frame
(the extra ~3 ms is text relayout, not rebuild). All medians of 5 runs
of `perf_scale`, same machine/DPR/viewport.

`sample` profile of a 10k rebuild+frame loop (`sample <pid> 8`, scratch
binary outside the workspace, pre-fix): `Arena::reorder_children`
~71% of samples, then `Node::reuse` copies. Post-fix the loop is
dominated by `into_plan` and reconcile's hash maps. Top hot functions
today: `El::into_plan`, `reconcile_children` (hash map/set per parent),
`Node::reuse`, `reorder_children` (now linear), and layout of the
dirtied text node on typing frames. Profiling recipe for reproducing:
build a release binary that loops `Runtime::rebuild()` + `frame()` on a
10k grid, then `sample <pid> 8 -file out.txt` (macOS) or record with
Instruments/`samply` where available (`samply` was not installed on the
measurement host; the recipe above is what was actually run).

## Options considered

(a) **Keep the full rebuild, document/budget the floor.** The model
stays exactly as designed: `view` builds an `El` tree, `into_plan`
plans it, keyed reconcile folds it into the arena. Cost is linear in
tree size once no pass is quadratic. Chosen, with the
`reorder_children` fix as the Phase 6 code change.

(b) **`Cx`-level "unchanged subtree" memo seam** (e.g.
`cx.memo(key, deps, build)` caching a subtree). Rejected for now:
`El`/`PlannedNode` have no cheap equality or clone-free reuse path —
caching and re-emitting a subtree still pays clone/plan costs close
to building it (view construction is only ~0.7 ms of the ~6 ms), and
reconcile would still walk the cached plan to prove identity, focus
and semantics survived. It adds a public API and an invalidation
contract (what counts as a dependency?) for a win the linear fix
already delivers.

(c) **View memoization layer** (cache the whole `view()` output).
Rejected: app state is an opaque `&mut self` struct; the runtime
cannot know which fields a view read, so auto-memoization would be
unsound without making `view` read-tracked — a hidden reactive store
by another name, which the vision rejects.

(d) **Component-local state that avoids a full view read.** Already
the framework's answer where it applies: declarative interaction
styles (`hover_bg` etc.) resolve at paint emission with no rebuild,
and per-control `state_of`/`state_of_key` reads register only that
control, so hover on an unread control never rebuilds. What remains
(open menu shape, drag, spring-driven views) genuinely needs a new
plan; those views pay the linear rebuild cost measured above.

Revisit trigger: if a measured 20k+ interactive (state-reading) tree
misses 16.6 ms after the `into_plan`/reconcile candidates above are
addressed, options (b)/(d) come back with that evidence.

## Budgets (regression nets, release)

- `perf_scale`: 10k rebuild-path hover median ≤ **16.6 ms** — the
  60 fps target itself, so the net survives CI-runner load (measured
  ~6.7 ms locally; restoring the quadratic scan measures ~18.5-20 ms
  and still fails it — planted-fault proven), 5k rebuild ≤ 8 ms,
  10k declarative ≤ 3 ms. `perf_scale` and `scale_large_scenes` run
  in CI's release perf step (serial, `--test-threads=1`). Debug
  builds run structural assertions only.
- Standing budgets unchanged: idle 5 µs (median of 100), catalog hover
  100 µs, 4k rebuild 12 ms, 100k scroll 5 ms, declarative scaling
  1/2/3 ms (`perf_budgets.rs`, `perf_scaling.rs`). No budget was
  weakened in Phase 6.
- README scaling rows are generated by the same rows `zelo bench`
  prints (`scale_*` JSON fields) and by `perf_scale`; the README cites
  both commands.

## Catalog bench rows (context)

`cargo run --release -p zelo-cli -- bench --json`, 1280x800 logical at
2.0 DPR, median of 5 runs on the measurement machine: cold catalog
frame 7.30 ms (range 7.22–9.03), hover 0.022 ms (0.26% dirty), 100k-row
virtual-list scroll 0.85 ms (41 mounted nodes), idle 0.82 µs. These
exclude window presentation; the cold row includes construction,
mount, layout, glyph atlas warmup and first paint.

## Phase 6b evidence: allocations, RSS, caches, gradient, dirty rects

### Allocations per frame (counting allocator, outside the workspace)

Method: a scratch crate outside the workspace
(`…/zelo-p6-scratch`, never committed) installs a counting
`GlobalAlloc` (the workspace denies `unsafe`, so this cannot live in
the repo) and drives the same headless `Agent`/`Runtime` grids as
`perf_scale` (release, 1.0 DPR, 400x800, 30 frames per scenario after
settle+warmup, counters reset between scenarios). Command:
`cargo run --release --manifest-path /private/var/folders/r4/qdm1t4tx5t146kjn9g5qpg540000gn/T/opencode/zelo-p6-scratch/Cargo.toml -- alloc`
(the scratch crate is host-local scratch, not committed; its scenarios mirror `perf_scale`).

| Scenario (10k rows unless stated) | Allocs/frame | Bytes/frame |
|---|---:|---:|
| Idle frame | 0 | 0 |
| Declarative hover frame | 96.9 | 21,826 |
| Rebuild hover frame | 19,455 | 37,762,553 |
| Rebuild only (`Runtime::rebuild`) | 20,024 | 39,042,122 |
| Toggle frame (text event + rebuild + paint) | 20,028 | 39,042,874 |
| Rebuild hover (1k rows) | 2,120 | 2,844,438 |

Verdict on the steady-state claim, precisely: **idle frames allocate
nothing** (proven). The paint/present path is *near*-zero but not
zero — a declarative hover frame at 10k allocates ~97 small blocks
(21.8 KB) for the repainted row's shaping/emission work; that is a
fixed per-frame cost, not per-node. The rebuild path allocates
linearly and substantially (~2.0 allocs and ~3.8 KB per node per
rebuild at 10k, freed the same frame: deallocs match allocs). So
"zero-alloc steady state" holds only for idle frames; the README and
LIMITATIONS now say so with these numbers, and `ARCHITECTURE.md`
invariant 5 records the same measured counts. One residual: the
large-set path of `DirtyRegions::merged_into` allocates a one-shot
grid scratch per call (the runtime coalesces first, so a renderer's
`merged_into` is a defensive path; `coalesce` reuses retained
scratch and allocates nothing steady-state there).

### RSS over 60 s (flat)

Method: scratch binary `rss <kind> 62` (same counting-allocator
build) and the repo stress example `--hold`, each mounting its app
headlessly, settling, then idling (frame + 10 ms sleep) for 62 s
while `ps -o rss=` sampled every 10 s on the measurement machine.
No window is opened — these are runtime/renderer footprints, not
presenter/window footprints.

| App (headless) | RSS (sampled every 10 s, 60 s) |
|---|---:|
| Counter-shaped (420x220 @ 2.0 DPR, 2 nodes) | 15,760 KB, flat |
| Notes-shaped list (200 rows, 800x600 @ 2.0 DPR) | 25,600 KB, flat |
| 10k declarative grid (400x800 @ 1.0 DPR) | 85,632 KB, flat |

Cross-check: the repo stress example (`--count 10000 --hold 16`,
System allocator) sampled 84,384 KB once at 8 s — same ballpark.
No growth over 60 s in any app; retained capacities (arenas, bump
chunks, caches below) reach their working set at settle and stay.

### Cache bounds inventory

All renderer caches were already byte- or entry-bounded before
Phase 6; no new cache was added except retained scratch buffers
(proportional to the largest frame's working set, listed last).
Phase 6 added no cache and changed no bound.

| Cache | Bound | Eviction |
|---|---|---|
| Glyph atlas (`zelo-cpu/text/atlas.rs`) | 4,096 glyphs / 64 MiB mask bytes; 16 fonts | LRU by bytes+count |
| Shaping/layout cache (`zelo-cpu/text/cache.rs`) | 4,096 entries / 8 MiB key bytes, FIFO | oldest-first; cleared on font (re)registration |
| Path masks (`zelo-cpu/path.rs`) | 256 entries / 64 MiB | clear-all on exceed; per-path evict on removal; keyed by scale |
| Icon masks (`zelo-cpu/shapes.rs`) | 64 entries (count only) | clear-all on exceed |
| GPU texture cache (`zelo-gpu/cache.rs`, documented only) | 64 MiB shared mask+image LRU byte budget; 4,096-entry cap in `lib.rs` | LRU by bytes |
| Image store (`zelo-cpu/image.rs`) | per image ≤ 16M px, ≤ 16384 px/dim | app-owned count (uploads are explicit app resources) |
| CPU surface | ≤ 512 MiB (`MAX_SURFACE_BYTES`) | clamped at construction |
| Paint bump arena | reset per frame; one chunk retained | — |
| DirtyRegions buffers (incl. grid scratch) | retained ∝ largest dirty set seen | cleared per coalesce |

Residuals, stated honestly: the icon-mask cache bounds *count*
(64) rather than bytes — each mask is one icon at widget size
(16-32 px in the kit), so aggregate bytes are count × icon area in
practice, but an app painting a huge icon could exceed a byte
budget; bounding it needs a `zelo-cpu` change outside the Phase 6
allow-list. Image/path *stores* bound per-item size, not item
count, because uploads are explicit app-owned resources the app
releases by id. Eviction/invalidation on font and size changes is
covered by existing tests (atlas LRU, shaping caps + registration
clear, path scale keying + removal eviction).

### Gradient end stops (V6-27, fixed)

`PaintList::push_linear_gradient` truncated to the first 32 stops,
losing the end colour of directly constructed >32-stop gradients.
Over-cap stops are now resampled uniformly to 32 evenly spaced
stops (integer-index selection, strictly increasing), preserving
the first and last stops verbatim; ≤32-stop behaviour is unchanged,
and because the cap is shared, CPU and GPU consume the identical
ramp (existing GPU parity tests cover ≤32-stop scenes unchanged).
Tests: `many_stops_resample_preserving_both_endpoints` (zelo-paint
emission) and `resampled_ramp_clamps_to_the_true_last_colour`
(zelo-cpu `sample_gradient` over the emitted stops), both proven
against a planted truncation fault.

### Dirty-rect coalescing at scale (fixed where measured)

The insertion-scan merge was O(n²) on disjoint sets: 10,000
disjoint rects took 38 ms (1,000 took 0.39 ms), paid by any frame
dirtying thousands of disjoint regions (e.g. a theme toggle at
10k rows). Sets over 64 rects now merge through a spatial grid
(survivor slots; only newly covered grid strips are inserted and
re-queried; oversized rects use an always-scanned large list with
amortized compaction). Measured (scratch `dirty` mode, release):
10k disjoint 38 ms → 0.55 ms; 10k chain-overlapping 2.9 ms;
100k disjoint 5.3 ms. The merge closure is order-independent as a
set of boxes (probed during development with a scratch binary
outside the workspace — its `uniq` mode, 2,000 random trials
forward vs reverse, 0 mismatches). Committed proof against a
reference insertion scan, on both `coalesce` and `merged_into`:
`grid_coalesce_matches_the_insertion_scan` (40 trials × 200 rects),
`grid_fuzz_matches_the_insertion_scan` (500 × 300, the review
repro that caught a survivor-transition bug: strips dropped once
a survivor went large — since fixed, with the crafted
`large_survivor_absorbs_bucketed_rect_in_grown_area` pinning that
exact shape). `perf_scale` budgets 10k disjoint coalescing at
5 ms (release). Small sets keep the exact insertion scan, so
hover-frame region order is unchanged there.

### Large scenes and the stress app

`cargo test --release -p zelo --test scale_large_scenes -- --nocapture`
(4 tests): 100k-row virtual list (39 mounted nodes, scroll median
0.52 ms), nested scrolling — outer 10k rows each hosting an inner
viewport, inner and outer wheel routing independent, ≤136+96
mounted nodes (outer scroll median 0.26 ms) — split panes (5k rows
per side, independent offsets, 0.17 ms), and a 20k-row × 4-cell
table (184 mounted nodes, 0.57 ms). All against a 6 ms release
scroll budget; mounted-node bounds are asserted every frame.

Stress app:
`cargo run --release -p zelo --example stress -- --count 10000`
prints one-line medians (15 samples, 1.0 DPR): declarative 0.919 ms,
rebuild 5.912 ms, toggle 5.605 ms, typing 8.687 ms on the
measurement machine (single run; `perf_scale` owns the 5-run
medians in the table above). `--hold N` mounts and idles for RSS
sampling.
