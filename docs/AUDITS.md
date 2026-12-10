# Brutal Audit Round — 2026-12-09

Five read-only panels (architecture, tests, API/DX, security, performance)
audited the tree after PRs #1–#6. This file is the consolidated record:
each finding, its severity, and its disposition. Fixes shipped in PRs
#7 (API/DX), #8 (tests), and the Batch-C PR (architecture/security/perf
quick wins). Deferred items carry reasons, not wishes.

## Verdicts in one line each

- **API/DX 5/10** — strong engine, presentation debt: prelude hid the
  autos, guide sample couldn't type. Fixed in #7.
- **Architecture 6/10 avg** — DAG is machine-clean; costs concentrate in
  the facade+catalog and triple widget APIs.
- **Tests 6/10 avg** — core interaction/perf coverage is strong; newest
  seams (caret gating, inheritance channels, wasm clipboard) were thin.
  Fixed in #8.
- **Security: no Critical/High.** Two Mediums (aggregate resource
  bounds, raster input validation), three Lows — all fixed in Batch C
  except where noted.
- **Performance**: hover/scroll/idle measured excellent (0.02 ms /
  0.9 ms / 0.7 µs release). Cold frame was the outlier — 233 ms first
  sample traced to a per-runtime system-font scan; process-shared
  FontContext + bundled-font scan skip took cold to **9.5 ms**.

## Fixed

### API/DX (PR #7)
- Prelude: all 22 `*_auto` + `menu`/`scrollbar`/`PhaseError` exported;
  pinned by `prelude_surface` test.
- `button_auto` gained `enabled: bool` (breaking, CHANGELOG-announced);
  disabled now paints the styled disabled palette.
- Guide §2 rewritten: `view_auto`, typed-text routing, styled-vs-auto
  table, activation recipe. README counts corrected (32 pages /
  1728 frames). `PhaseError` hint, versioning policy in CHANGELOG.

### Tests (PR #8)
- Caret-gating paint test; descendant-inheritance matrix (press/focus/
  border, 2-level, nested boundary); mono family through emit.
- Channel-split contract test (focus follower: hover paint-only, Tab
  rebuilds). Explicit-chord preservation under primary override.
- Composite slider painted-transition test (facade-level).
- Wasm clipboard core extracted to host-testable cache + reachability
  predicate (+1 MiB cap, lazy first read).
- De-flakes: debug allowances (virtual-list layout, idle budget),
  virtual-clock timer test.

### Security (Batch C)
- `reorder_children` rejects cycle-forming orders and dedupes;
  `mark_dirty` + hit-test ancestor walks bounded; `append_child`
  enforces `MAX_ARENA_DEPTH = 512` (recursive walks can't be
  stack-overflowed via raw arena surgery).
- Path rasterization refuses non-finite/absurd-extent geometry before
  `zeno` (mirrors the GPU check); mask cache byte/count bounded;
  font shaping clamped to 512pt logical.
- Viewport dimension casts clamp to 16k pre-saturation.
- `audit_viewports` sanitizes artifact path components.
- CI: weekly advisory sweep workflow (`.github/workflows/audit.yml`),
  per-job `timeout-minutes`.

### Architecture (Batch C)
- Zero-caller public API removed (changelogged): `Gallery` alias,
  deprecated `TextEdit::view`, `centered_row`, `invalidate_layout`,
  `Runtime::last_command_count` (+field), `Cx::hover_label`,
  `Cx::advance_focus`, `Agent::label_at`, `MotionRegistry::remap`,
  `Rect::inflate`, `WebHandle::is_alive`,
  `OverlayHost::close_all_restoring`. Natural setters
  (`can_redo`, `set_saturation`/`set_value`, `set_open`, `decrement`,
  `set_item_count`) exercised by tests instead.
- `PaintCommand::ExternalSurface` is `#[doc(hidden)]` until a presenter
  exists.

### Performance (Batch C)
- Font construction no longer scans system fonts under
  `bundled-font` (per-engine collection; sharing one collection was
  tried first and reverted — bundled registration leaked across
  engines and broke shaping isolation in tests): cold frame
  233 ms → 9.3 ms (release, 2.0 DPR), hover/idle unchanged. Native
  non-bundled cold start still pays the scan once per runtime.

## Deferred, with reasons

- **Catalog out of the facade crate (P1-2).** Extracting `zelo-catalog`
  needs the `App` trait below the facade (catalog depends on the
  facade; the facade feature would cycle). Real fix = an app-runtime
  crate extraction — a milestone-sized refactor of its own, not a
  cleanup commit. The catalog is feature-gated and tree-shaken out of
  non-catalog builds today.
- **Styled↔auto palette dedup (P1-1, partial).** Buttons/checkbox share
  some helpers already via parity tests; full extraction touches every
  control pair. The parity tests make drift loud either way; schedule
  with the next widget change, not as a big-bang.
- **`Node`/`Theme` field privacy (P2-5).** Incremental pub→pub(crate)
  migration is a breaking-change program for 0.8; `Arena` methods are
  the intended seam today.
- **Ratchet-cliff splits (P2-3).** Files at 500–550 lines will split
  when the next feature lands on them (the ratchet forces it); pre-emptive
  splits are churn without a forcing change. `mount.rs` listener
  extraction is the first candidate.
- **Shaping cache + emit pruning + incremental layout backend
  (perf P1/P2-2..4).** Real scaling wins (measure/paint/hit-test shape
  the same string up to 3×; emit walks the whole tree; any structure
  change rebuilds all of taffy), but each is a subsystem change needing
  its own design + budget tests. Correct order: shaping-call counter
  budget first (measurement), then the cache.
- **Release bench gate in CI (perf P1-3).** Debug budgets are loose by
  design; structural assertions carry the gate. A release bench job
  (median-of-5 cold, hover ≤3 ms, scroll ≤6 ms, idle ≤400 µs) should
  land with the shaping-cache work so regressions localize.
- **Wasm bundle size gate (perf P2).** Needs a baseline decision
  (demo ≤ ~1.3 MB gz); add with the release profile (`lto="fat"` for
  the web crate) as one measured step.
- **cargo-fuzz for parsers (security guardrail 4).** Separate scheduled
  run, per repo policy not during development.
- **GPU→CPU fallback feature gate (P2-6a), web→platform direct dep
  (P2-6b).** Both need dependency restructuring; the DAG currently
  whitelists them knowingly.
- **`_auto` module scatter (P3-7), coalesce O(R²) (perf P3), atlas
  eviction scan (perf P3).** Accepted; documented here so the next
  toucher knows they're known, bounded, and measured-small.

## Scorecards (panel-assigned, withheld fixes above)

| Panel | Scores |
|---|---|
| Architecture | Modularity 7, Coupling 6, Data ownership 5, Change cost 5, Operability 8, Testability 7 |
| Tests | Risk coverage 6, Assertion strength 7, Reliability 6, Speed 5, Maintainability 7 |
| API/DX | Consistency 4→(fixed), Errors 7, Design 6, Evolution 5, Docs 4→(fixed) |
| Security | No Critical/High; Mediums fixed in Batch C |
| Performance | Startup 4→(9.5 ms cold), Rendering 7, Memory 6, Bundle 4, Lists 9 |


## 2026-12-10 audit round — oracle index (T31e)

Differential oracles now guard the properties the 2026-12-09 round
found untestable. Each compares two independent computations of the
same thing:

| Oracle | Test(s) |
|---|---|
| Incremental vs fresh layout | `crates/zelo-core/tests/layout_measure.rs::incremental_layout_equals_fresh_layout_after_mutations` |
| Dirty-rect vs full raster | `crates/zelo-cpu/tests/raster_fuzz.rs::dirty_render_over_previous_scene_equals_fresh_render` (+ sliced-vs-full inside-rect equality in `hostile_streams_render_without_panicking_or_repeating`), `crates/zelo/tests/frame_transaction.rs` |
| GPU frame N vs CPU | `crates/zelo-gpu/src/tests_multiframe.rs` (3-frame parity + post-eviction), `crates/zelo/tests/audit_gpu.rs` g1–g6 |
| Timers vs absolute deadlines | `crates/zelo/tests/audit_core_runtime.rs` e11/e12, `crates/zelo/tests/timers_tasks.rs` |
| TextEdit shadow model | `crates/zelo-kit/tests/text_edit_fuzz.rs::shadow_model_matches_text_edit_step_for_step` |

## Accepted transitive advisories (known, recorded 2026-12-10)

`cargo audit` exits 0 with six transitive warnings accepted as-is
(no direct dependency carries them; fixing requires upstream releases):

- RUSTSEC-2024-0370 (proc-macro-error, unmaintained)
- RUSTSEC-2024-0429 (glib)
- RUSTSEC-2026-0192 (ttf-parser)
- RUSTSEC-2026-0370 / 0371 / 0372 (zbus/zvariant family)
