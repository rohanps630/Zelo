# Zelo Roadmap

> Agents: update checkboxes when an exit gate is verified green.

## Phase 0 — Foundation & CI Gates
- [x] 10-crate workspace + strict `Cargo.toml` lints (`unsafe_code`, `unwrap_used`, `expect_used`, `panic` denied)
- [x] Cross-OS GitHub Actions CI + Agent-First docs (`AGENTS.md`, `docs/REPO_MAP.json`)
- [x] Local exit gate verified (`cargo fmt`, `cargo clippy`, `cargo test`)

## Phase 1 — Intrinsic Text, Alignment & `taffy` Layout
- [x] Modular `zelo-core`: generational `Arena`, 3-bit `DirtyFlags`, phase-locked `FramePhase`, incremental layout, `MotionRegistry` springs, `hit_test` + focus traversal, WCAG color contrast
- [x] `zelo-paint`: bump-allocated `PaintArena`/`PaintList`, `RoundedRect` + `TextRun`, paint-only pixel snapping, `emit_arena` dirty-rect diffing, clip stack for scrolling containers
- [x] `zelo-cpu`: dirty-rect clipped rounded-rect rasterizer, `parley` 0.9 / `skrifa` 0.49 / `zeno` 0.3 text engine with a parsed-font cache and bounded LRU glyph atlas
- [x] `zelo-kit`: chained pure-Rust `El` builder (`.p()`, `.gap()`, `.bg()`, `.fg()`, `.radius()`, `.border()`, `.w()`, `.h()`, `.min_w()`, `.max_w()`, `.flex_grow()`, `.absolute()`, `.overlay()`) mounting into `Arena`
- [x] `zelo-harness`: WCAG `LowContrast` + geometry invariants, `render_arena()`, 1x/1.5x/2x DPR end-to-end PNG tests
- [x] Full Flexbox + CSS Grid via `taffy` 0.16 (`justify_content`, `align_items`, `align_self`, `flex_wrap`, `overflow`, `min/max` sizes, grid templates + placement) with incremental dirty-subtree skipping
- [x] Intrinsic text measurement (`TextMeasure` + `parley`-backed `measure_text`) plus `TextAlign` (start/center/end) and vertical centering in layout, paint, and CPU text

## Phase 2 — Native Window, Input & Live Accessibility
- [x] `winit` + `softbuffer` + `accesskit_winit` + `arboard` + `rfd` wired inside `zelo-platform`
- [x] Pointer capture/hover/scroll, keyboard `KeyDown`/`KeyUp` + `Modifiers`, IME preedit/commit, cursor icons, live-resize tracking
- [x] Typed `ActionId`/`Keymap` focus-scoped dispatch in `zelo-core`; `AccessKit` tree built 1:1 from `NodeId` in `zelo-paint`
- [x] Exit gate: CI gate green (`.github/workflows/ci.yml` steps; `./run check` wraps them locally when present); keymap dispatch, focus traversal, and `AccessKit` sync unit-tested

## Phase 3 — `App` Runtime, Pacing & Dirty Rects
- [x] Ergonomic `pub trait App` + `zelo::run(options, app)` owning `Arena`, `Keymap`, `MotionRegistry`, `PaintArena`, and `CpuRenderer`
- [x] Adaptive pacing: `ControlFlow::Wait` (sleeps until the next deadline when idle; measured locally) with paced ~8 ms frames only while springs are active
- [x] True dirty-rect painting: coalesced `DirtyRegions` from `prev_bounds ∪ bounds`, committed per frame, flags cleared after render
- [x] Exit gate: idle frames emit 0 dirty rects and springs tick `TRANSFORM`-only without triggering layout

## Phase 4 — Virtualization & Rich Text Editing
- [x] 100k-row `VirtualList` with viewport-only `NodeId` recycling, clamped offsets, wheel scrolling, and anchor-pinned rows
- [x] `parley`-backed `TextEdit` (single-line and multiline): grapheme-safe caret movement, selection + highlight, copy/cut/paste, undo/redo, placeholder, IME preedit and caret rect
- [x] Exit gate: 100k-row list layout < 1 ms/frame and text editing survives multi-byte UTF-8 without panics

## Phase 5 — `zelo-kit` Widgets, Overlays & Gallery
- [x] Overlay/portal layer with click-outside dismissal, scrim absorption, and focus trapping (`Escape` closes)
- [x] 16-widget v0.1 suite: `Button`, `Toggle`, `Checkbox`, `Radio`, `Switch`, `Slider`, `Progress`, `Badge`, `Card`, `Tabs`, `TextInput`, `Textarea`, `Select`, `ScrollView`, `VirtualList`, `Dialog` & `Toast`
- [x] `crates/zelo/examples/hello.rs` uses the new `zelo::run` `App` API
- [x] Exit gate: catalog passes 100% invariants in light/dark at 1x/1.5x/2x DPR

## Phase 6 — Headless Agent Harness, CLI & Release
- [x] Scripted agent driver (`zelo-harness::Agent` + `HarnessTarget`): `click_label`, `click_at`, `type_text`, `press_key`, `scroll`, `resize`, `wait_until_quiescent`
- [x] `zelo check` matrix sweep (dark/light x 1x/1.5x/2x, optional `--png-dir`) and `zelo doctor`
- [x] Automated perf regression suite (`perf_budgets`), seeded layout/scroll/editor/raster fuzzing
- [ ] Opt-in native macOS/Win32 window adapters and `crates.io` publish

## Phase 7 — v0.2.0 Ergonomics & Real-App Readiness
- [x] Runtime-owned interaction: `Runtime` resolves `hovered_label`/`pressed_label`/click count, and `Cx::state_of`, `Cx::hit_label`, `Cx::bounds_of`, `Cx::focus_node`, `Cx::advance_focus` replace per-app `ControlStates`, `label_of`, and `hover_label` boilerplate
- [x] Desktop-grade `TextEdit`: `TextEngine::hit_test_index` click-to-place caret, drag-to-select, double-click word select, Option+Arrow word jumps, Option+Backspace word deletion, multiline ArrowUp/ArrowDown, and clipped (`overflow: hidden`) wells
- [x] Native IME anchoring: `PlatformApp::ime_cursor_area` re-applied whenever focus or layout changes
- [x] `ScrollState` + `scroll_view_stateful` with a proportional overlay scrollbar; the catalog Containers card really scrolls
- [x] `Divider`, `Tooltip`, and `Menu` primitives (shortcut hints, group dividers, destructive/disabled rows, `shadow_md`)
- [x] Exit gate: CI gate green and `zelo check --png-dir …` reports `status: ok` with `violations: 0` across dark/light x 1x/1.5x/2x

## Phase 8 — v0.2.0 Interaction Identity, Keyboard & Accessibility
- [x] `NodeKey`-based hover/press/focus dispatch (`Cx::state_of_key`, `is_hovered`, `is_pressed`, `is_focused`, `hit_key`), so identical `"+"`/`"-"` labels never collide
- [x] `Node::disabled` / `El::disabled(..)`: no hover, press, focus, pointer click, key activation, or `AccessClick`
- [x] Runtime `Tab`/`Shift+Tab` with dialog focus trapping, and `Enter`/`Space` through the same activation path as `AccessClick` (`AppEvent::Activate`)
- [x] `App::init`, `ActionId` in the prelude, and `KeyChord::primary`
- [x] AccessKit semantics (actions per role, modal dialogs; see LIMITATIONS): `checkbox`/`radio`/`switch`/`slider`/`tab`/`menu` roles plus `toggled`, `numeric_value`, `expanded`, and `disabled`
- [x] Design tokens in `Theme` (spacing, type, radius, control borders) replacing widget and page literals
- [x] 320 px responsive catalog: 0 geometry violations at 320/800/1280 px in both themes at 1.0/1.5/2.0 DPR
- [x] `zelo check` sweeps the real catalog (32 pages) and audits its `AccessKit` state
- [x] Crate hygiene: `catalog`/`harness` are opt-in features, `deny.toml` records the dependency policy, and the `skrifa` split is documented as upstream
- [x] `v0.2.0` release: workspace version bumped, `README.md`/`CHANGELOG.md`/`ARCHITECTURE.md`/`docs` synced to the code
- [x] Exit gate: `./run check` green, `cargo doc --workspace --no-deps` with `RUSTDOCFLAGS=-D warnings` clean, and `zelo bench --json` within every perf budget

## Phase 9 — v0.3.0 Component Catalog, CPU fast paths & pixel goldens
- [x] Replace the window-wide gallery with the opt-in `catalog` feature: 32 component pages, a filterable sidebar, a scrollable stage, and 320px overlay handling
- [x] `zelo check` sweeps every catalog page at 320/800/1280 px × dark/light × 1.0/1.5/2.0 DPR plus 320px Dialog/Menu/Select probes; `zelo doctor` and `zelo bench` probe the catalog
- [x] Checked-in pixel goldens for the catalog surface at 1.0/1.5/2.0 DPR
- [x] Fix opaque rounded-rect corner overwrite, inverted-span double shading, shadow right-edge clamp, `blend_run` alpha, and ghost pixels when a node is hidden
- [x] Split `zelo-cpu` and `zelo-paint` into focused modules so every source file stays under the 550-line ratchet; Clippy perf lint clean
- [x] `v0.3.0` release: workspace version bumped, `README.md`/`CHANGELOG.md`/`ARCHITECTURE.md`/`docs` synced to the code
- [x] Exit gate: `./run check` green, lean `--no-default-features` build clean, and `cargo doc --workspace --no-deps` with `RUSTDOCFLAGS=-D warnings` clean

## Phase 10 — v0.3.1 Ergonomics, Timers & Animation
- [x] `El::action(ActionId)` declarative typed routing to `App::on_action`
- [x] Overlay focus restoration to the trigger `NodeKey` on close (Dialog/Menu/Select)
- [x] `ScrollState::scroll_into_view` + `VirtualList::scroll_into_view`; `Cx::scroll_focused_into_view` follows Tab focus in the app's `view` (the catalog applies it; the runtime itself does not scroll on Tab)
- [x] Zero-idle-CPU timers: `Cx::after`, `PlatformApp::next_timer_deadline` → `WaitUntil`, deterministic `Runtime::advance_timers`
- [x] OS events: `ThemeChanged`, `FileDropped`, right-click `ContextMenu`
- [x] Single-line `TextEdit` horizontal scrolling keeps the caret visible
- [x] Transform-only `Node::offset`/`opacity` + `El::offset`/`El::opacity` (Batch 2)
- [x] Timed `Easing` + `TweenTrack` + reduced-motion registry (Batch 2)

## Phase 11 — v0.4.0 Rich Visual Primitives
- [x] `LinearGradient` + `PaintCommand::LinearGradient` + rounded-SDF CPU rasterizer
- [x] `PaintCommand::Path` (`PathSegment`/`PathStyle`/`PathId`/`PathData`/`PathStore`) via `zeno` cached masks
- [x] Expanded `IconKind`: Search, Plus, Minus, ChevronRight, ChevronUp, Info, Warning, Copy, Trash
- [x] Inline rich text `TextSpan` (color/weight/underline) via Parley ranged styles
- [x] Lean stateful widgets: Accordion/Collapsible, NumberInput, Drawer/Sheet, Popover, ContextMenu, Tree, Combobox, RangeSlider, ColorPicker
- [x] `RenderResources` extracted from `CpuRenderer`; `Runtime<A, R: RenderBackend = CpuRenderer>` generic with zero breaking changes
- [x] `Presenter` trait in `zelo-platform` with `SoftbufferPresenter` default

## Phase 12 — v0.5.0 Web Target
- [x] Opt-in `crates/zelo-web` for `wasm32-unknown-unknown` (zero desktop deps touched)
- [x] Canvas 2D `putImageData` dirty-rect presenter, bundled SIL-OFL Inter font, DOM pointer/wheel/key bridge
- [x] `requestAnimationFrame` only while the app wants frames; `www/index.html` catalog harness
- [x] `cargo check --target wasm32-unknown-unknown -p zelo-web` clean with `-D warnings`

## Phase 13 — v0.6.0 GPU Backend
- [x] Opt-in `crates/zelo-gpu` (`wgpu`/`bytemuck`) behind the `gpu` feature; `default = []` unchanged
- [x] `GpuRenderer` + `WgpuPresenter` with WGSL SDF shaders and cached-mask text/path/icon textures
- [x] `zelo::run_gpu` with automatic CPU fallback when no adapter is present
- [x] Headless offscreen readback parity test vs `CpuRenderer` within tolerance
- [x] Opt-in `muda` native menu bar (`menu-bar` feature) via `MenuBarSpec` on `WindowOptions`, clicks routed to `App::on_action`
- [x] `cargo deny check advisories bans licenses sources` green locally (cargo-deny 0.22.3); `deny.toml` allow-list updated for the GPU/menu stacks

## Phase 14 — Explicit ergonomics (React-ease, ADR 0006)

Delivered in code (full gate deferred to the follow-up build session):

- [x] Typed element messages (`.on_press` → `on_message`, guaranteed single
  rebuild, `ZELO-015`) and accessible-by-construction controls (D15)
- [x] Field binding by instance id (`cx.edit_field`), ambient theme
  (`App::theme`/`cx.theme()`), conditional builders, one-line windows
- [x] Composition pattern example (plain structs, instance-id messages)
- [x] Debug positional-identity warning (`ZELO-016`), source-located
  elements (`Node::source()`), located diagnostics (`ZELO-017`…`022`,
  `report_json`), one-call `verify_app`, user-app snapshots, any-app inspect
- [x] `zelo new` generator, eight production recipes, generated API brief
  (`zelo api`) + `docs/llms.txt` agent index
- [x] Docs: `docs/FROM_REACT.md`, `docs/MIGRATING.md`, README quick start
