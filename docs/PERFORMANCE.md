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
0.094 ms / rebuild 0.455 ms; 10k declarative 0.874 ms / rebuild
5.741 ms; 10,001 nodes. The two harnesses differ only in sample count.

Phase 6 targets (M4, release, 5-run median) against the post-fix curve:

| Target | Measured | Verdict |
|---|---|---|
| Declarative hover at 10k ≤ 1 ms | 0.92 ms (`perf_scale`), 0.87 ms (`bench`) | met |
| Rebuild hover at 5k ≤ 8 ms | 3.63 ms | met |
| Rebuild hover at 10k ≤ 16.6 ms | 6.74 ms | met |
| 4k rebuild ≤ 12 ms | covered by the 5k row and the standing `perf_budgets` 4k budget (12 ms, release) | met |
| 100k-row scroll ≤ 6 ms | 0.82 ms (`bench`, median of 5; 41 mounted nodes) | met |
| Idle ≤ 3 µs | 0.81 µs (`bench`, median of 5 runs of 100-frame means) | met |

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

- `perf_scale`: 10k rebuild-path hover median ≤ **12 ms** (measured
  ~6.7 ms; restoring the quadratic scan measures ~18.5 ms and fails
  it — planted-fault proven), 5k rebuild ≤ 8 ms, 10k declarative
  ≤ 3 ms. Debug builds run structural assertions only.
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
frame 7.34 ms (range 7.18–8.85), hover 0.022 ms (0.26% dirty), 100k-row
virtual-list scroll 0.82 ms (41 mounted nodes), idle 0.81 µs. These
exclude window presentation; the cold row includes construction,
mount, layout, glyph atlas warmup and first paint.
