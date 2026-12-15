# Zelo Architecture

Zelo is a lean, CPU-first retained-tree (Elm-style) native Rust UI framework designed
around three goals:
1. **Tiny native footprint** (dirty-rect CPU rendering, 0% idle CPU, a bounded glyph
   atlas, zero GPU driver quirks).
2. **GPU-ready boundary** (flat, bump-allocated `PaintIR` so a thin native GPU backend
   can drop in later with zero app changes).
3. **Agent-first headless verification** (virtual clock, deterministic JSON geometry
   invariants, and PNG snapshots running on the exact same pixel pipeline as production).

## Strict Crate Dependency DAG

- `zelo-core` — generational `NodeId` arena, `NodeKey` identity,
  3-bit dirty flags (`TRANSFORM | PAINT | LAYOUT`), phase-locked frame
  pipeline, spring tracks, incremental `taffy` layout, semantic roles and accessibility
  state (`checked`, `numeric`, `expanded`, `disabled`), typed `Action` keymaps, focus
  traversal, and shared `hit_interactive`/`hit_label`/`hit_interactive_key` helpers. Zero
  OS or rendering dependencies.
- `zelo-paint` — bump-allocated `PaintIR`, paint-only physical-pixel snapping, analytic
  `BoxShadow` commands, rounded clip scopes, dirty-rect diffing, the `Renderer` trait, and
  direct `NodeId` → `AccessKit` tree sync with real roles and state.
- `zelo-cpu` — dirty-rect clipped CPU rasterizer, weight-aware LRU glyph atlas
  (`skrifa` → `zeno`), analytic SDF elevation shadows, and rounded clip coverage.
  (The `softbuffer` presenter lives in `zelo-platform`.)
- `zelo-platform` — narrow `PlatformWindow`/`PlatformApp` traits (the `winit` adapter,
  IME anchor area, clipboard, dialogs, and `accesskit_winit` live here only). The
  `softbuffer` presenter sits behind a narrow `Presenter` trait; the native menu
  bar (`muda`) is an opt-in `menu-bar` feature driven by a declarative
  `MenuBarSpec` on `WindowOptions`, and attaches on macOS only (Windows/Linux:
  built, not attached — the Windows attach would need a denied `unsafe` call;
  decision in `docs/PLATFORMS.md`). Resize/DPI mapping is pure and
  headless-pinned (`winit_backend/geometry.rs`): a pure scale-factor change
  preserves the logical size (tracked by the backend, since `inner_size()`
  is still the old physical size during that callback on
  Windows/X11/Wayland) and replaces the scale outright.
- `zelo-harness` — deterministic virtual-clock runner, `wait_until_quiescent()`, the
  scripted `Agent`, the JSON geometry-invariant checker (`ZeroSizedVisible`,
  `OffscreenFocus`, `OverlappingInteractiveTargets`, `ClippedByParent`, `LowContrast`),
  semantic JSON, and PNG export.
- `zelo-kit` — chained `El` styling (`.p(16).gap(8).disabled(true).checked(true)`),
  four-tier semantic `Theme` design tokens (colors, spacing, type, radius, control
  borders, elevation), `InteractionState`, overlay stack, virtualized lists,
  `ScrollState` + stateful scroll views, pointer-aware text editing, and the widget suite.
- `zelo` — public facade plus the `App`/`Runtime` loop (`zelo::run`) that owns pointer and
  keyboard interaction, so apps read `Cx::state_of`, `Cx::state_of_key`, `Cx::hit_key`,
  and `AppEvent::Activate` instead of hand-writing control state. The component catalog and
  the harness bridge are opt-in features (`catalog`, `harness`), never default.
- `zelo-web` — opt-in `wasm32-unknown-unknown` leaf crate: Canvas 2D
  `putImageData` dirty-rect presenter over `CpuRenderer::surface()`, bundled
  SIL-OFL font, DOM pointer/wheel/key bridge, and a `requestAnimationFrame`
  loop gated on `Runtime::wants_frame()`. Desktop deps are target-gated off
  WASM in `zelo-platform` (in-memory clipboard, unsupported dialogs/windows).
- `zelo-gpu` — opt-in `wgpu` backend behind the facade's `gpu` feature:
  WGSL instanced-SDF shaders (rounded rects, gradients, analytic shadows),
  CPU-rasterized cached masks for text/paths/icons, image textures, a
  mirrored CPU readback surface behind the `RenderBackend` seam, a
  `WgpuPresenter` surface presenter, and `zelo::run_gpu` with CPU fallback.
  Lifecycle (Phase 8, `docs/GPU.md`): suboptimal surfaces present the
  acquired frame before reconfiguring; device loss gets one
  rebuild+retry (`LossRecovery`), then a latched CPU fallback (renderer)
  or a clear present error (presenter) — never automatic switching.
- `zelo-cli` — `zelo check` (every catalog page at 320/800/1280 px × both themes ×
  1.0/1.5/2.0 DPR, plus 320px overlay probes, with optional PNG export), `zelo doctor`,
  and `zelo bench`.

## Interaction and keyboard model

1. A pointer move resolves the interactive control under it by `NodeKey`
   (`hit_interactive_key`), so identity never depends on a label string.
2. A press focuses that control; a release clears the pressed target.
3. `Tab`/`Shift+Tab` traverse focus inside the first visible `Dialog` (else the root),
   skipping invisible and disabled nodes.
4. Activation runs one reducer per activation of a visible, enabled node: an element
   message (`.on_press(..)`) goes to `App::on_message` and rebuilds exactly once
   (D2); otherwise a typed action (`.action(..)`) goes to `App::on_action`;
   otherwise `Enter`/`Space` or an `AccessKit` `Click` raises
   `AppEvent::Activate { node, key, label }`. A disabled or invisible node never activates.
5. An app reduces all of it through one function per control, next to its pointer path.

## Non-Negotiable Invariants

1. **Workspace lints are law:** `unsafe_code`, `unwrap_used`, `expect_used`, `panic`, and
   `dbg_macro` are denied, tests included, with no `#[allow]` suppressions; Clippy runs
   with `-D warnings -D clippy::perf`.
2. **Three-phase frames:** (1) input/mutation queues dirty flags → (2) incremental
   layout → (3) strictly read-only `PaintIR` emission.
3. **App-owned state (no reactive store):** all application state lives in the `App`
   struct; the framework holds no entity/signal store. `view` is a pure function of
   app state plus the interaction snapshot (`Cx::state_of`, hover/press/focus), and
   updates flow only through `App::on_event`/`on_action`/`on_message` replies
   (element-originated messages always rebuild once, D2; worker/timer messages
   keep explicit `Update` semantics).
4. **Keyed rebuilds:** a rebuild folds the new view into the live arena by `NodeKey`,
   keeping every surviving `NodeId` and dirtying only properties that changed.
5. **Steady-state shape:** per-frame `PaintIR` lives in a `bumpalo` arena reset in O(1),
   pixel buffers and presenter scratch are pooled, gradient stops sort inside the
   arena, and an idle frame emits 0 dirty regions and 0 commands (the emit walk
   itself is skipped). View-building and reconciliation still allocate (hash maps,
   label strings). Measured per-frame allocation counts (Phase 6, counting
   allocator in a scratch crate outside the workspace — the workspace denies
   `unsafe`; see `docs/PERFORMANCE.md`): idle frames allocate 0; a declarative
   hover frame allocates ~97 small blocks (21.8 KB at 10k rows); a rebuild frame
   allocates ~2 blocks and ~3.8 KB per node (19.5k allocs / 37.8 MB at 10k,
   freed the same frame). "Zero-alloc" therefore holds for idle frames only.
6. **Paint-only pixel snapping:** layout computes in logical `f32`; only `zelo-paint` snaps
   stationary edges to physical pixels (`round(x * dpr) / dpr`).
7. **Single semantic source of truth:** hit-testing, keyboard focus, `AccessKit`, and
   `zelo-harness` all read the same post-layout `NodeId` arena and the same semantic roles.
8. **Zero forks:** dependencies are ordinary `crates.io` releases, never `[patch.crates-io]`.
   Where two versions of one crate resolve (`skrifa` 0.42 for `parley`'s shaping and 0.49 for
   this rasterizer's outline API), the split is upstream and `deny.toml` records it.

## Diagnostics and source locations

The runtime keeps a per-frame diagnostics list (`Diagnostic`: code, message,
severity, node key/role/label, construction site, fix), deduplicated and capped at
64, cleared with `last_error`; `App::on_diagnostic` receives each new entry after
the frame. In debug builds every planned node carries its element's construction
site (`Node::source()`, `file:line:col`, stamped in `El::new()` and propagated by
`#[track_caller]` widget constructors); release builds carry no field. The harness
turns invariant findings into the same shape (`check_invariants_located` +
`report_json`, codes `ZELO-017`…`022`), `verify_app` aggregates invariants, names,
Tab reachability and runtime diagnostics per cell, and `zelo inspect` prints the
ranked report. Error-code guidance lives in `docs/ERRORS.md`.

## Stabilization surface (Phase 10)

The public surface is frozen for 1.0 and machine-checkable:

- **Manifest:** `docs/component-manifest.json` is generated from
  `PageId::ALL` + the curated family table in
  `zelo::catalog::manifest`, emitted by `zelo manifest`, and
  byte-pinned by the drift test (`docs/MANIFEST.md`).
- **Error codes:** `ZELO-001`…`022` (`zelo::app::ErrorCode`,
  `docs/ERRORS.md`) classify the common mistakes without changing
  existing error types or messages.
- **Doc ratchet:** `scripts/check_docs_ratchet.py` baselines the
  `missing_docs` counts for core/paint/kit/facade and fails CI on
  growth; the prelude export list is pinned at 207 names.
- **Decisions:** `docs/adr/` indexes the accepted ADRs (CPU-first,
  keyed identity, paint IR, LOC ratchet, catalog home) over the
  long-form phase docs.
- **Publish:** metadata is workspace-inherited; the recorded
  decision is **not published for 1.0** (`docs/PUBLISH.md`), with
  dry-run evidence per crate.
- **Readiness:** `docs/1.0-READINESS.md` keeps every unverified
  cell (human AT, native IME, real device loss, native
  Windows/Linux) explicitly NOT VERIFIED; the agent build-off
  **PASSED** (2026-12-12, fresh agent, zero source reads, app
  compiled + headless journey passed — `docs/BUILD-OFF.md`).
