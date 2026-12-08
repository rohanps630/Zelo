# Zelo Architecture

Zelo is a lean, CPU-first reactive native Rust UI framework designed around three goals:
1. **Tiny native footprint** (dirty-rect CPU rendering, 0% idle CPU, low RAM, zero GPU driver quirks).
2. **GPU-ready boundary** (flat, bump-allocated `PaintIR` so a thin native GPU backend can drop in later with zero app changes).
3. **Agent-first headless verification** (virtual clock, deterministic JSON geometry-invariant checks, and PNG snapshots running on the exact same pixel pipeline as production).

## Strict Crate Dependency DAG

- `zelo-core` — Generational `NodeId` arena, `Entity<T>` + `Cx`, scoped reactive signals, 3-bit dirty flags (`TRANSFORM | PAINT | LAYOUT`), phase-locked frame pipeline, spring tracks, incremental layout (`taffy` + `parley`), typed `Action` keymaps, shared `hit_interactive`/`hit_label` hit-test helpers, and the `TextMeasure`/`TextHitTest` seams. Zero OS or rendering dependencies.
- `zelo-paint` — Bump-allocated `PaintIR`, paint-only physical-pixel snapping, analytic `BoxShadow` commands, rounded clip scopes, dirty-rect diffing, `Renderer` trait, and direct `NodeId` -> `AccessKit` tree sync.
- `zelo-cpu` — Dirty-rect clipped CPU rasterizer, weight-aware LRU glyph atlas (`skrifa` -> `zeno`), analytic SDF elevation shadows, rounded clip coverage, and `softbuffer` presenter.
- `zelo-platform` — Narrow `PlatformWindow` trait (`winit` default adapter; opt-in native macOS/Win32 adapters later without workspace forks) plus the `PlatformApp` callbacks, including the native IME anchor area.
- `zelo-harness` — Deterministic virtual-clock runner, `wait_until_quiescent()`, JSON geometry-invariant checker (`ClippedText`, `OccludedHitTarget`, `ZeroSizedVisible`, `OffscreenFocus`), and PNG export.
- `zelo-kit` — Pure-Rust chained styling API (`.p(16).gap(8)`), four-tier semantic themes with elevation tokens, `InteractionState` hover/press/focus/disabled resolution, overlay stack, virtualized lists, `ScrollState` + stateful scroll views, pointer-aware text editing, and the widget suite (16 widgets plus `Divider`, `Tooltip`, and `Menu`).
- `zelo` — Public facade plus the `App`/`Runtime` loop (`zelo::run`) that owns pointer interaction, so apps read `Cx::state_of`, `Cx::hit_label`, and `Cx::advance_focus` instead of hand-writing control state; also the gallery app and the prelude.
- `zelo-cli` — `zelo check` (theme x DPR matrix sweep with optional PNG export) and `zelo doctor`.

## Non-Negotiable Invariants

1. **Three-phase frame execution:** (1) Input/Mutation queues dirty flags -> (2) Topological reactive flush + incremental layout -> (3) Strictly read-only `PaintIR` emission.
2. **Scoped subscriptions:** Signal and entity observers are owned by a `NodeId` scope; unmounting a subtree unsubscribes all descendants in O(k).
3. **Zero-allocation steady state:** Per-frame `PaintIR` lives in a `bumpalo` arena reset in O(1); pixel buffers are pooled.
4. **Paint-only physical pixel snapping:** Layout computes in logical `f32`; only `zelo-paint` snaps stationary edges to physical pixels (`round(x * dpr) / dpr`).
5. **Single semantic source of truth:** Hit-testing, `AccessKit`, and `zelo-harness` all read the same post-layout `NodeId` arena.
6. **Zero `unsafe` by default:** `unsafe_code = "deny"` workspace-wide, lifted only for audited SIMD loops in `zelo-cpu` or OS FFI in `zelo-platform`.
