# Zelo audit remediation — 2026-12-18

Base revision `b1646aa`. This report covers the working tree, including
the original remediation and the follow-up verification on macOS.
The table records functional coverage. Timing comparisons measure the
combined change and cannot isolate the effect of each optimization.

## 1. Original 34 IDs

| ID | Status | Where | Regression tests |
|---|---|---|---|
| P0-01 | FIXED AND VERIFIED | `zelo-gpu/src/shared_gpu.rs` (`PresentHandoff`, `take_present`, `mark_cpu_fallback`, `mark_unchanged`), `presenter.rs`, `render.rs`, `zelo-cpu/src/resources.rs` (`frame_unchanged`/`surface_stale`), `zelo/src/app/runtime/frame.rs` | `zelo-gpu` `tests_present_handoff::{direct_present_clean_redraw_preserves_last_texture, direct_present_100_clean_redraws_do_not_exit, direct_present_clean_redraw_never_stages_placeholder_mirror, direct_present_device_rebuild_discards_old_generation}` |
| P0-02 | FIXED AND VERIFIED | `zelo-platform/src/{lib.rs,input_map.rs}`, `zelo/src/app.rs`, `zelo/src/app/{platform.rs,interaction.rs,interaction/pointer.rs}`, `zelo/src/harness_runtime.rs`, `zelo-harness/src/driver.rs`, `driver/pointer.rs`, `zelo-web/src/listeners.rs`, `zelo/src/catalog/events.rs` | `zelo-harness --test pointer_cancel` (5), `zelo --test catalog_cancel_drag` |
| P1-01 | FIXED AND VERIFIED | `zelo-core/src/arena/reuse.rs` (`layout_differs`/`paint_differs`) | `zelo-core --test invalidation_contract` (4) |
| P1-02 | FIXED AND VERIFIED | `zelo-core/src/arena.rs` (`prev_shadow`/`prev_shadow_secondary`), `reuse.rs`, `detached.rs`, `geometry.rs` (`BoxShadow::reach`), `zelo-paint/src/emit/helpers.rs`, `emit.rs`, `emit/hidden.rs` | `shadow_damage_incremental` (4 pixel comparisons) |
| P1-03 | FIXED AND VERIFIED | `zelo/src/app/runtime/frame.rs` | `zelo --test render_frame_damage::{failed_render_after_overflow_removal_retries_cleanly, retry_after_detach_matches_fresh_scene}` |
| P1-04 | FIXED AND VERIFIED | `frame.rs` (`last_background`), `runtime.rs` | `zelo --test render_frame_damage::{background_only_change_repaints_transparent_root, background_change_with_small_dirty_child_repaints_full_surface, unchanged_background_keeps_incremental_damage, failed_background_change_retries_until_committed}` |
| P1-05 | FIXED AND VERIFIED | `zelo-core/src/layout/engine.rs` (`invalidate_text_layout`), `zelo/src/app/runtime/fonts.rs` | `late_fallback_registration_rebuilds_layout_and_repaints` |
| P1-06 | FIXED AND VERIFIED | `zelo/src/app/timers.rs` (`ClockMode`), `zelo/src/app/timer_clock_tests.rs`, `zelo-web/src/state/frame_loop.rs` | `zelo` unit `timer_clock_tests` (13 tests) |
| P1-07 | FIXED AND VERIFIED | `zelo-paint/src/lib.rs` (`physical_damage_dims`), `zelo-web/src/state.rs` | `zelo-web` unit `state::tests_damage` (4 damage tests + corrected `dirty_region_floors_origin_and_ceils_extent`) |
| P1-08 | FIXED AND VERIFIED | `zelo-web/src/state/upload.rs` (`CanvasUpload`), `state.rs`, `mount.rs` | `zelo-web` unit `state::tests_damage` (upload tests) |
| P1-09 | FIXED AND VERIFIED | `zelo/src/app/runtime/root.rs` (`teardown_root`), `runtime.rs` (`rebuild`) | `zelo --test root_identity` (5) |
| P1-10 | FIXED AND VERIFIED | `zelo-paint/src/access.rs` (inherited disabled), `zelo/src/app/platform.rs` | `zelo --test a11y_ancestor` (5) |
| P1-11 | FIXED AND VERIFIED | `zelo-core/src/layout/engine.rs` (publish after clean pass, test seams), `zelo/src/app/runtime/layout_retry.rs` | `zelo-core --test layout_errors` (5), `zelo` unit `layout_retry_tests` (6) |
| P1-12 | FIXED AND VERIFIED | `zelo-harness/src/diagnostic_log.rs`, `driver.rs`, `verify.rs` | `zelo-harness --test verify_capture` (10) |
| P1-13 | FIXED AND VERIFIED | `zelo-gpu/src/tests.rs`, `shared_gpu.rs` (`require_source`) | `tests_direct_source` |
| P2-01 | FIXED AND VERIFIED | `zelo-core/src/arena.rs` (`dirty_nodes`, `has_dirty`, `mark_dirty_local`), `detached.rs`, `remove.rs`, `zelo-paint/src/transitions.rs`, `layout_retry.rs` | `dirty_accounting`, `dirty_tracking_tests`, release scaling suites |
| P2-02 | FIXED AND VERIFIED | `zelo-platform/src/winit_backend/settings.rs` adaptive polling | `settings::idle_tests` |
| P2-03 | FIXED AND VERIFIED | `zelo/src/app/timers.rs` (`MAX_WALL_WAIT`) | `timer_clock_tests::{duration_max_never_causes_immediate_wake, short_timer_preempts_far_future_checkpoint}` |
| P2-04 | FIXED AND VERIFIED | `zelo-cpu/src/text/cache.rs` (`LayoutLookup`, `get_borrowed`), `text.rs` | `zelo-cpu` unit `text::cache::extra_tests` |
| P2-05 | FIXED AND VERIFIED | same (`Arc<Cached>`, `MAX_LAYOUT_ENTRY_KEY_BYTES`, shared `Arc<str>`) | `extra_tests` (`oversized_layout_bypasses_cache_without_evicting_working_set`, `layout_cache_resident_key_bytes_respect_budget`, `layout_cache_eviction_releases_shared_key_storage`, `duplicate_insert_does_not_double_count_memory`) |
| P2-06 | FIXED AND VERIFIED | `zelo-core/src/layout/engine.rs` (`write_back`) | `layout_wide_writeback` (256 exact positions and sizes) |
| P2-07 | FIXED AND VERIFIED | `zelo/src/app/runtime/anchors.rs` (`AnchorIndex`), `runtime.rs`, `reuse.rs` | `zelo --test overlay_anchors` (5) |
| P2-08 | FIXED AND VERIFIED | `zelo/src/app/wakeup.rs` (`closed`, `close`), `tasks.rs` | `wakeup::shutdown_tests` (late sends and late waker installation) |
| P2-09 | FIXED AND VERIFIED | `zelo-kit/src/widgets/stateful.rs` (`set_from_pointer`, `step_by`) | `zelo-kit` unit `widgets::stateful::slider_tests` (4) |
| P2-10 | FIXED AND VERIFIED | `zelo-core/src/arena.rs` (`selection_backward`), `zelo-kit/src/el/text_style.rs`, `text_edit/view.rs`, `zelo-paint/src/access.rs`, `zelo/src/app/platform.rs` | `zelo --test selection_direction` (6) |
| P2-11 | FIXED AND VERIFIED | `zelo/src/app/runtime/anchors.rs` | `zelo --test overlay_anchors` (5) |
| P2-12 | FIXED AND VERIFIED | `zelo-harness/src/verify.rs` (`verify.no_cells`) | `verify_capture::{empty_verification_matrix_fails, one_valid_cell_succeeds}` |
| P2-13 | FIXED AND VERIFIED | `verify.rs` (indexed stems, `strict_artifacts`, `verify.artifact_failed`) | `verify_capture::{sanitized_cell_names_remain_unique, close_dpr_values_do_not_overwrite, strict_artifact_mode_reports_write_failure}` |
| P2-14 | FIXED AND VERIFIED | `scripts/check_boundaries.py`, `scripts/check_boundaries_tests.py`, `.github/workflows/ci.yml` | 8 fixture tests pass |
| P2-15 | FIXED AND VERIFIED | `scripts/package_app.sh` (`xml_escape`), `scripts/test_package_app_plist.py` | 2 plist round-trip tests pass |
| B01 | FIXED AND VERIFIED | `zelo-web/src/font_loader.rs` (host `fetch_bytes` removed) | compiles + clippy clean |
| B02 | FIXED AND VERIFIED | `zelo/src/app/timers.rs` (`deliver_timer_messages`) | `timer_clock_tests`, `caret_parity_tests` |
| B03 | FIXED AND VERIFIED | `crates/zelo/tests/message_common/mod.rs` + three suites | suites pass unchanged |
| B04 | FIXED AND VERIFIED | `zelo-core/src/arena/reuse.rs` | `invalidation_contract` |

## 2. Follow-up review IDs R01–R14

| ID | Status | Evidence |
|---|---|---|
| R01 | FIXED AND VERIFIED | `interaction/pointer.rs` `clear` is `pub(crate)`; compiles |
| R02 | FIXED AND VERIFIED | `timer_clock_tests.rs` imports `zelo_kit::El`; compiles + runs |
| R03 | FIXED AND VERIFIED | `timers.rs` 493 lines; tests in `timers/tests.rs`; LOC ratchet gate passes |
| R04 | FIXED AND VERIFIED | `SharedGpu::take_source` `#[cfg(test)]`; clippy clean |
| R05 | FIXED AND VERIFIED | `catalog_cancel_drag` and `catalog_drag_cancel_controls` cover slider, split pane, scrollbar and text selection |
| R06 | FIXED AND VERIFIED | `PresentScope`, `last_present()` (`runtime.rs`, `present_scope.rs`, `frame.rs`), web `upload_plan`; `zelo --test present_scope` (3), `web` unit plan tests |
| R07 | FIXED AND VERIFIED | `layout_retry.rs`, `frame.rs`, `anchors.rs`; `layout_retry_tests` (6) |
| R08 | FIXED AND VERIFIED | `timer_clock_tests` rewritten: exact virtual tests + wall bounds; no live flake |
| R09 | FIXED AND VERIFIED | `PresentRetry`, `CanvasUpload::failed`, `frame_loop` retry scheduling; web unit tests (4) |
| R10 | FIXED AND VERIFIED | `Runtime::last_present` field declared; compiles |
| R11 | FIXED AND VERIFIED | failed layout skips anchors/emit/render/commit; anchors join the bounded retry; `has_dirty_nodes` gated by `layout_stalled`; tests in `layout_retry_tests` |
| R12 | FIXED AND VERIFIED | `harness_runtime::frame` returns `last_present() != None \|\| layout_retry_pending()`; `zelo-harness --test present_scope` (4) |
| R13 | FIXED AND VERIFIED | `timer_clock_tests` mixed-clock assertion removed; wall assertions bounded, virtual exact |
| R14 | FIXED AND VERIFIED | `Runtime::surface_valid()`, `upload_plan`; `web` unit tests + `zelo --test present_scope` recovery test |

## 3. Newly found issues in this session (fixed)

- 7 compile errors from the earlier source-only pass (BitOr on `DirtyFlags`
  in a test; `has_dirty_nodes` visibility; re-export visibility of upload
  types; a missing `dirty` binding; `zelo_paint` path in `zelo-web`;
  generic bound in `verify_capture`; `TextSpan` field types).
- Clippy: clone-on-copy (`RangeSliderState`, `TextSelection`), unit
  `let` binding, unused imports/dead code in the shared message helpers
  and the test harness include, a redundant slice clone.
- `verify_deduplicates_repeated_diagnostics`: sticky re-assertion message
  differed from the rebuild's (`NodeKey` vs `Some(NodeKey)`) — now identical.
- Missing-docs ratchet: `PointerCancel` variant field + `prev_shadow_secondary`
  documented; ratchet passes.
- Paint-only colour transitions (90 ms) mean pixel assertions must settle;
  tests updated to settle.

- The direct-source test originally requested RGBA and asserted BGRA.
  The test now creates a BGRA target and retains the format assertion.
- A failed native frame could still reach the presenter. The default
  `PlatformApp::render_with_status` preserves existing implementors.
  Runtime skips failed frames while permitting clean retained redraws.
- The queue checks closure under its enqueue lock. The waker is installed
  before checking for pending messages and cannot be installed after close.
- A catalog screenshot labeled as a palette showed the underlying page
  because resizing closed the overlay. The sweep now opens the palette
  after resizing, asserts it is open and then captures the frame.

## 4. Regression evidence

Temporary faults produced assertion failures for the macOS polling cap,
caret toggling, late sends and waker installation, fallback registration,
all four catalog cancellation paths, retained shadow removal, and dirty
queue bookkeeping. Restored versions passed. Two tests initially missed
their faults. Moving back inside selected text and removing the actual
shadow layers on a retained card made those checks discriminate.

The [candidate list](docs/AUDIT_MUTATION_CANDIDATES.md) records additional
cases for a separately approved overnight run. No mutation runner was used.
These targeted fault checks do not establish a mutation score or individual
before-and-after evidence for every historical finding.

## 5. Platform and visual checks

- Required-adapter tests passed on Metal (64 GPU tests and 10 release
  audit cases). The native `gpu_window_check` example exercised 100 clean
  redraws with a placeholder CPU mirror, a physical resize, minimize and
  restore requests, presenter recreation, full repaint and a clean replay.
  It does not verify the OS animation or simulate physical device loss.
- Chrome passed the seven host assertions at DPR 1, 1.5 and 2. Backing
  stores measured 800×600, 1200×900 and 1600×1200. Seven browser fixtures
  exercise exit propagation including marker text embedded in scripts.
- All five headless reference journeys passed and exported 17 PNGs.
  Inspected form errors, palette, task completion, compact records and
  the catalog palette at all three scales. The sample showed aligned
  inputs, readable results and intact compact controls. This was a
  sample review. Generated PNGs stay under `target/`.
- Both ignored catalog capture tests passed when explicitly selected.
  The page sweep used the Button page with the palette option. The
  interactive sweep exported 36 PNGs. Additional samples reviewed
  included a compact confirmation dialog and an expanded combobox.
  The ignored system-font shaping test also passed with the four macOS
  fonts installed on this machine.
- The settings probe backs off from 500 ms to 4 s while idle. Input
  restores the shorter cadence. This trades idle change-detection latency
  for fewer stat calls. No energy measurement was taken.
- Direct mutable arena access conservatively requests dirty reconciliation.
  Ordinary dirty commits and clears use retained IDs, including when the
  public work queue has already been drained.

## 6. Public API and docs changes

- New: `PresentScope`, `Runtime::last_present`, `Runtime::surface_valid`,
  `Runtime::fire_due_timers`, `Runtime::layout_retry_pending`,
  `Runtime::inject_layout_failure_for_test` (hidden, test seam),
  `Node::selection_backward`, `Node::prev_shadow`/`prev_shadow_secondary`,
  `El::selection_backward`, `BoxShadow::reach`, `Arena::has_dirty`,
  `Arena::mark_dirty_local`, `Arena::reuse_node`, `LayoutEngine::invalidate_text_layout`,
  `LayoutEngine::inject_*_for_test` (hidden),
  `zelo_paint::physical_damage_dims`, `PlatformEvent::PointerCancel`,
  `AppEvent::PointerCancel`, `Catalog::slider_value_for_test` (hidden),
  `Agent::begin_diagnostic_capture`, `Agent::captured_diagnostics`,
  `Agent::cancel_pointer`, `VerifyOptions::strict_artifacts`.
- Docs: `docs/API_BRIEF.md` + `crates/zelo-cli/src/api.rs` (drift test
  passes), `CHANGELOG.md` entry.

## 7. Verification on macOS

The final run passed all 31 recorded gates. With
`ZELO_REQUIRE_GPU_TESTS=1`, the workspace reported 1,191 passed, zero
failed and four ignored. The two catalog capture tests and the font
test passed separately. The remaining ignored item is the
`zelo-kit` example for `first_error` in `widgets/field.rs`.

- Workspace all-target checks, formatting and Clippy with warnings and
  performance lints denied passed. The minimal facade, menu-bar feature,
  GPU example, default web and catalog wasm targets also passed.
- The boundary checker and eight fixtures, two plist fixtures, seven
  host gate fixtures and per-file Rust line limit passed. The maximum
  Rust source length is 550 lines. The documentation ratchet and rustdoc
  with warnings denied passed. The generated manifest matches the
  checked-in JSON byte for byte.
- The CLI doctor passed. The CLI check covered 32 pages and 1,728 frames
  with zero diagnostics, frame errors or violations.
- The catalog initially exceeded the 1,572,864-byte gzip ceiling at
  1,582,934 bytes. The catalog build now defaults to Cargo optimization
  level `s` and produced 1,427,102 bytes with the original limit.
- The four release suites passed with one test thread each. Counts were
  7 for `perf_budgets`, 1 for `perf_scaling`, 5 for `perf_scale` and 4
  for `scale_large_scenes`.
- A regression preserving the previous pixels while blocking a pending
  upload after an anchor failure failed with the old `surface_valid()`
  accessor. The shared native and web check now rejects that surface
  until a successful transaction. The nine retry and native runtime
  presentation tests passed after the fix.

## 8. Release benchmark comparison

Seven alternating pairs of `zelo bench --json` runs on the same Mac,
with the starting binary alternated between pairs. Both release binaries
used the same installed toolchain. The baseline was a separate export of
`b1646aa`. Values below are medians of each reported statistic. Small
changes are descriptive, with no significance claim.

| Measurement | Base | Revised | Change |
|---|---:|---:|---:|
| Idle frame, µs | 1.160 | 0.607 | −47.7% |
| Cold catalog, ms | 38.449 | 38.538 | +0.2% |
| Catalog hover p95, ms | 0.2171 | 0.2139 | −1.5% |
| 1,000 declarative rows, ms | 0.1029 | 0.0996 | −3.2% |
| 1,000 rebuilt rows, ms | 0.4689 | 0.3952 | −15.7% |
| 10,000 declarative rows, ms | 0.9865 | 0.9577 | −2.9% |
| 10,000 rebuilt rows, ms | 5.9918 | 5.7713 | −3.7% |
| 100,000-item virtual scroll, ms | 0.6379 | 0.6441 | +1.0% |

The virtual list retained 41 nodes in both builds. The first comparison
showed a 10.6% regression for 10,000 rebuilt rows. An identical rebuild
also caused a false positive dirty check. The test
`unchanged_reconciliation_keeps_dirty_accounting_exact` failed before
introducing `Arena::reuse_node` and passed afterward. That change alone
did not resolve the timing regression. The final implementation also
validates matching wide sibling sequences before bypassing keyed map
construction and skips empty traversal frames for leaves. Tests cover
late reordering, descendant changes and duplicate fallback. Timings
include all changes and do not establish per-feature allocation counts.
