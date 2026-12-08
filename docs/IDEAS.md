# Zelo Harvested Architecture & DX Backlog

Clean-room architectural ideas synthesized from studying CPUI, Rune, Expo Exact, GPUI, Slint, and iced. Grouped by subsystem and prioritized into `v0.1.x` (high-ROI polish) and `v0.2` (structural upgrades).

## 1. `zelo-core` — State, Layout, Motion & Input
- [ ] **`SharedString` (`Cow<'static, str>`)** *(v0.1.x)* — Replace owned `String` on static labels/text to cut heap allocations.
- [ ] **4-domain runtime split** *(v0.1.x)* — Separate `CommitState`, `PointerState`, `KeyboardState`, and `TextInputState` to keep modules lean and under the 550-LOC ratchet.
- [ ] **Opaque hitboxes** *(v0.1.x)* — Block clicks and scrolls from leaking through dialogs and popovers to underlying widgets.
- [ ] **Context-predicate keymaps** *(v0.1.x)* — Match shortcuts against an ancestor context stack (`"Editor"`, `"Modal"`, `"List"`).
- [ ] **Typed `Operation` tree visitor** *(v0.1.x)* — Imperative focus/scroll/measure queries without exposing raw widget pointers.
- [ ] **Columnar (SoA) node arena** *(v0.2)* — Move cold optional fields (`text`, `paint_style`, `semantics`) into `SecondaryMap<NodeId, T>` so hit-testing and layout stay cache-hot.
- [ ] **Retained exit-animation ghosts** *(v0.2)* — Keep unmounted nodes paintable (non-interactive, hidden from hit-test/AccessKit) until their exit spring settles, then reap `NodeId` and subscriptions.
- [ ] **Hash-deduplicated `Subscription` recipes** *(v0.2)* — Declarative background streams (timers, watchers, sockets) managed automatically by the runtime.

## 2. `zelo-paint` & `zelo-cpu` — Rendering, Text & Memory
- [ ] **Two-tier `Parley` cache** *(v0.1.x)* — Cache shaped `Layout` separately from wrapped width so live window resize re-wraps without re-shaping.
- [ ] **Byte-budgeted `GlyphAtlas` & `ImageCache`** *(v0.1.x)* — Enforce hard MiB budgets (e.g., 4 MiB glyphs / 8 MiB images) with `Weak` ABA-safe identity and explicit `trim_idle()` / `trim_pressure()` hooks.
- [ ] **`.revision(u64)` + `.opaque()` on custom surfaces** *(v0.1.x)* — Skip unchanged custom paints and eliminate background overdraw underneath opaque surfaces.
- [ ] **Y-sorted scanline/band CPU compositing** *(v0.2)* — Composite stacked primitives once per scanline band in L1 cache to cut 4K/Retina memory bandwidth.
- [ ] **Tabular-digit fast path** *(v0.2)* — Swap pre-verified tabular-digit glyph IDs for high-frequency counters/timers without full `Parley` reshaping.
- [ ] **Native access hatch / `ExternalSurface`** *(v0.2)* — Composited `IOSurface`/`DXGI`/`DMABUF` slots and opt-in heavy feature crates (`zelo-gpu`, `zelo-markdown`).

## 3. `zelo-kit` — Ergonomics, Widgets & Accessibility
- [ ] **`.when(cond, f)` / `.when_some(opt, f)` + `.layout_priority(f32)`** *(v0.1.x)* — Ergonomic chained conditional builders and priority-aware row shrinking.
- [ ] **`.keys(&[Key])` + `.ime()` on custom areas** *(v0.1.x)* — Focus-scoped key capture and native IME support on custom canvases.
- [ ] **`HostPreferences`** *(v0.1.x)* — Support `dark`, `high_contrast`, `reduced_motion` (snap springs), and `font_scale` across `Theme`, `MotionRegistry`, and `HeadlessSession`.
- [ ] **Virtual-list mounted row key reuse** *(v0.1.x)* — Preserve mounted row keys and caches during streaming commits.

## 4. `zelo-harness`, CLI & Engineering Discipline
- [ ] **`#[track_caller]` source-mapped nodes** *(v0.1.x)* — Attach `file:line:col` in debug builds so JSON invariant violations point directly to the declaring line.
- [ ] **Token-bounded ranked JSON diagnostics** *(v0.1.x)* — Sort violations by severity, cap output at 20 items, and include `"omitted": N`.
- [ ] **One-command matrix sweep** *(v0.1.x)* — Sweep `320/800/1280px` × `light/dark` × `1.0/1.5/2.0x DPR` × `1.4x font_scale` in `zelo check`.
- [ ] **Seeded-defect self-tests** *(v0.1.x)* — Intentionally inject every invariant violation class to prove `zelo-harness` catches 100% of them.
- [ ] **Hard automated speed/RAM budgets** *(v0.1.x)* — Continuous checks for `< 100 ms` boot, `< 30 MB` idle RSS, and `0` steady-state paint allocations.
- [ ] **Binding `DEFERRED.md`, delete-don't-deprecate pre-1.0, and 3-round agent fix-loop stop rule** *(Process)* — Keep scope tight and prevent autonomous runs from thrashing.
