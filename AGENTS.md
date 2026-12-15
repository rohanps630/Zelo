# Zelo — Agent Operating Guide

> **Canonical instructions for all AI coding agents** (Claude Code, Codex, Gemini, OpenCode, Cursor, Copilot). Keep this file concise and authoritative. Private per-machine overrides go in `CLAUDE.local.md` (git-ignored).

## What Zelo Is
Lean, CPU-first native Rust UI framework with a GPU-ready `PaintIR` and deterministic headless verification (`zelo-harness`). App-owned state, explicit runtime behavior, keyed retained nodes, explicit reconciliation, declarative element planning (`El` -> plan), incremental invalidation, clear frame phases. Clean-room implementation only — **never copy code** from CPUI, Rune, GPUI, iced, or Slint.

Agent index: `docs/llms.txt` (rules + which file to read); generated API surface: `docs/API_BRIEF.md` (`zelo api`).

## Crate Map (Strict Dependency DAG)
Never invert or bypass these boundaries (enforced by `scripts/check_boundaries.py` + `docs/REPO_MAP.json`):

- `crates/zelo-core` — Generational `Arena` (`NodeId`, `NodeKey`), 3-bit `DirtyFlags` (`TRANSFORM|PAINT|LAYOUT`), `FramePhase`, `SpringTrack`/motion, incremental layout (`taffy`, `TextMeasure` seams), hit testing, focus, semantic roles. **Zero OS or rendering deps.**
- `crates/zelo-paint` — Bump-allocated `PaintArena`/`PaintList` (`PaintCommand`), `snap_rect_to_physical`, `DirtyRegions`, the `Renderer` trait, AccessKit tree sync. **Zero backend deps.**
- `crates/zelo-cpu` — Dirty-rect clipped CPU rasterizer (the reference backend), `SurfaceBuffer`, LRU glyph atlas (`skrifa`->`zeno`), parley text engine. (The `softbuffer` presenter lives in `zelo-platform`, not here.)
- `crates/zelo-platform` — Narrow `PlatformWindow`/`PlatformApp`/`PlatformEvent`, isolated winit runner, softbuffer presenter, clipboard/dialogs, AccessKit adapter.
- `crates/zelo-harness` — `HeadlessSession`, `Agent`/`HarnessTarget` driver, `check_invariants`, viewport audits, the user-app `sweep()` helper, PNG export.
- `crates/zelo-kit` — The `El` builder (`.p().gap().radius().bg()` on elements), `Theme`, overlays, `VirtualList`, `TextEdit`, and the widget suite (state-free `*_auto` forms are the prelude surface; baked `InteractionState` forms stay kit-internal, ADR 0011).
- `crates/zelo` — Public facade: `App`/`Cx`/`Runtime`/`zelo::run` (CPU) / `zelo::run_gpu`, `zelo::prelude`, opt-in `catalog`, `harness`, `gpu`, `menu-bar` features (all off by default).
- `crates/zelo-cli` — `zelo check` (catalog sweep via the shared harness sweep) / `zelo doctor` / `zelo bench` / `zelo manifest` (generated component/contract JSON, schema v1) / `zelo inspect <topic>` (read-only tree/layout/paint/focus/a11y/theme/frame/cache/manifest JSON).
- `crates/zelo-web` — Opt-in `wasm32` Canvas 2D backend (experimental), never in desktop builds.
- `crates/zelo-gpu` — Opt-in `wgpu` backend behind the facade `gpu` feature. The backend is chosen **once at startup**; there is no automatic CPU/GPU switching, ever.

Machine-readable index: `docs/REPO_MAP.json`. Milestone & exit gates: `docs/ROADMAP.md`. Known limitations: `docs/LIMITATIONS.md`. Platform matrix & exact support levels: `docs/PLATFORMS.md` (macOS developed/tested; Windows/Linux build+headless CI only, native NOT VERIFIED; menu bar attaches on macOS only). Component/contract manifest (frozen surface): `docs/component-manifest.json` + `docs/MANIFEST.md` (regenerate with `zelo manifest`; drift test pins it). Structured errors: `docs/ERRORS.md` (`ZELO-001`…`013`). Decisions: `docs/adr/`. Publish decision (not published for 1.0): `docs/PUBLISH.md`. Readiness: `docs/1.0-READINESS.md` + `docs/RELEASE.md`.

## Non-Negotiable Invariants
1. **Workspace lints are law:** `unsafe_code = "deny"`, `unwrap_used = "deny"`, `expect_used = "deny"`, `panic = "deny"`, `dbg_macro = "deny"` (including tests — use `Result` or `assert!`).
2. **Phase-locked frames:** Mutations only in `InputMutation`/`LayoutFlush`; `PaintReadOnly` is strictly immutable. `view()` must be pure (debug builds report arena mutation during `view`).
3. **Identity by key, never by label:** Reconciliation matches by `NodeKey` (explicit `.key(..)` scoped under the parent, or positional for unkeyed children — documented semantics: unkeyed inserts shift identity by slot; key dynamic lists). Duplicate sibling keys are reported and deterministically re-keyed. Arena removals clean up focus/motion/interaction state for the subtree.
4. **Zero-alloc steady state:** Emit `PaintCommand`s into `PaintArena` (`bumpalo`), never per-frame heap `Vec`s; pool pixel buffers.
5. **Paint-only pixel snapping:** Keep layout in logical `f32`; snap edges to physical pixels only in `zelo-paint`.
6. **Rust 1.88 MSRV (edition 2024):** Let chains allowed; avoid syntax stabilized after 1.88. A clean local (newer) build does not prove MSRV safety.
7. **Zero upstream forks:** Standard `crates.io` releases only — never add `[patch.crates-io]`.
8. **Per-file LOC ratchet:** no `.rs` file over 550 lines (CI enforces). Before adding code to a near-limit file, do a pure-move extraction first. New tests go in new files.

## Verification Gate
CI (`.github/workflows/ci.yml`) is the public gate; run its steps locally before finishing any change:

```bash
python3 scripts/check_boundaries.py
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings -D clippy::perf
cargo check --lib -p zelo --no-default-features
cargo test --workspace --no-fail-fast
cargo run -p zelo-cli -- check
cargo run -p zelo-cli -- doctor
cargo run -p zelo-cli -- manifest   # must equal docs/component-manifest.json (drift test pins)
python3 scripts/check_docs_ratchet.py   # missing_docs baselines must not grow
cargo test -p zelo-gpu gpu_cpu_parity   # macOS runners require an adapter; elsewhere GPU tests skip
cargo check -p zelo-web --target wasm32-unknown-unknown
```

The maintainer's `./run check` (git-ignored, local only) wraps these plus feature/wasm/doc checks when present. Use `ZELO_OFFLINE=1` variants in offline worktrees.

Testing discipline: every fix gets a regression test that *fails before* and *passes after*, proven with a planted fault (break the fix, watch the named test fail, restore by hand, watch it pass). Never weaken or delete an existing test to get green; never run mutation testing during development (write the mutants down for a separate, approved run).

## Driving the Runtime Headlessly
`zelo_harness::Agent` scripts the real `zelo::Runtime` through `HarnessTarget`:

```rust
let mut agent = Agent::new(Runtime::new(MyApp::default(), size), 2.0);
agent.click_label("Save")?;
agent.type_text("Zelo")?;
agent.press_key(Key::Escape)?;
assert!(agent.check_invariants().is_empty());
agent.write_png(Path::new("app.png"))?;
// Whole-app sweeps for user apps: zelo_harness::sweep(factory, specs, settle_frames)
```

## Headless Visual Verification
- `check_invariants(&arena, viewport)` first (clipping on every edge, overlaps, zero-sized nodes, offscreen focus, per-state contrast — all in <1 ms).
- Export PNGs at `1.0`, `1.5`, `2.0` DPR and look at them; goldens live in `crates/zelo/tests/golden/` (`ZELO_UPDATE_GOLDEN=1` regenerates, deliberately and in review).

## Where Things Live
| Concern | File |
|---|---|
| Reconcile (keyed fold) | `crates/zelo/src/app/reconcile.rs` |
| Frame transaction | `crates/zelo/src/app/runtime/frame.rs` |
| Hit testing | `crates/zelo-core/src/hit_test.rs` |
| Focus scope / traversal / roving | `crates/zelo/src/app/keyboard.rs`, `keyboard/roving.rs` |
| Overlays | `crates/zelo-kit/src/overlay.rs` (bookkeeping) + catalog `state.rs` |
| Text edit model + keys | `crates/zelo-kit/src/text_edit.rs`, `text_edit/events.rs` |
| Timers | `crates/zelo/src/app/timers.rs` |
| Interaction (hover/press/clicks) | `crates/zelo/src/app/interaction.rs` |
| Paint emission | `crates/zelo-paint/src/emit.rs` |
| AccessKit sync | `crates/zelo-paint/src/access.rs` |
| CPU renderer / text | `crates/zelo-cpu/src/lib.rs`, `text.rs` (+ `text/measure.rs`, `text/caret.rs`) |
| GPU renderer | `crates/zelo-gpu/src/{render,encode,helpers,cache,presenter,present_policy,shared_gpu,device}.rs` (scope/lifecycle decisions: `docs/GPU.md`) |
| Harness checks/seams/sweep | `crates/zelo-harness/src/{lib,driver,contrast,sweep}.rs` |
| Component manifest (generation) | `crates/zelo/src/catalog/manifest.rs` (+ `manifest/components.rs` table) |
| Structured error codes | `crates/zelo/src/app/errors.rs` (`ErrorCode`, `ZELO-NNN`) |
| CLI manifest/inspect | `crates/zelo-cli/src/{manifest,inspect}.rs` |
| Missing-doc ratchet | `scripts/check_docs_ratchet.py` (baselines in-script; CI step) |

## Adding a Widget (checklist)
1. Implement one core per widget in `zelo-kit` with an internal paint mode (ADR 0011): the `*_auto` wrapper is the prelude form, the baked wrapper stays kit-internal for catalog specimens; hover ≠ focus rings.
2. Export through `zelo-kit` and the facade prelude (`prelude_surface`/`prelude_exports` tests enforce).
3. Semantics: role/state on the node (AccessKit actions follow the role table in `zelo-paint/src/access/tests.rs`).
4. Mount it on a catalog page (`catalog_coverage` enforces prelude constructors are exercised — no comment-only coverage).
5. Tests: kit unit tests + a harness journey if it has keyboard/pointer behavior.
6. Respect the 550-line ratchet; extract before growing a near-limit file.

## Recipes
- **Reference app:** `crates/zelo/examples/reference/` is the multi-screen pattern library (settings form, keyed 1k table, dialog focus return, palette, toast, task slot, theme, responsive) with `--headless <journey>` scripted PNG journeys; contracts in `docs/COMPONENT_CONTRACTS.md`, task ownership in `docs/APP_LIFECYCLE.md`.
- **Background work:** one `TaskSlot` per owner; `slot.begin()` → token → `cx.after_tagged` / `sender.send_tagged`; dropping the slot (unmount) or `cancel()` stales it and the runtime drops late results; `Runtime::shutdown()` is terminal for delivery.
- **Clicks focus:** a primary press focuses the pressed control (runtime); caret placement on press stays app-side (`TextEdit::pointer_down`).
- **Text field:** give the element `.key("name")`, route with `cx.focused_key()`, call `cx.edit_text(&mut self.name, &event)` for `Text`/`ImePreedit`/`KeyDown`/`KeyRepeat`. Never route by label string. Key every ancestor (incl. a `field_with` wrapper) or the `NodeKey::path` stops matching. (Catalog itself keeps label identification by construction — see `docs/LIMITATIONS.md`.)
- **Dialog:** content in the view plan with `SemanticRole::Dialog` (traps Tab, Escape delivers `AppEvent::Dismiss`); `OverlayHost` is stack/focus bookkeeping — `mount_into` overlays live outside reconcile and are removed by the next rebuild (re-mount or close explicitly).
- **List flow:** key every row by its data index (`VirtualList` does); never rely on positional identity for dynamic lists.
